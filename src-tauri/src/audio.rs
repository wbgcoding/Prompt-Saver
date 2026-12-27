// WASAPI capture only: no knowledge of the video encoder or the feeder thread. Each capture
// thread owns one endpoint (system loopback on the default render device, or the microphone on
// the default or a chosen capture device), converts every packet to the fixed target format and
// pushes it onto a shared queue. On the default device the thread follows Windows to whichever
// endpoint becomes the default. A device it cannot replace ends only that thread and marks the
// queue "lost"; the recording and the other audio source are unaffected.
use super::{AudioQueueShared, AudioResampler, REC_AUDIO_CHANNELS, REC_AUDIO_SAMPLE_RATE};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    eCapture, eConsole, EDataFlow, ERole, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceCollection,
    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, DEVICE_STATE_ACTIVE, WAVEFORMATEXTENSIBLE,
};

// WAVE_FORMAT_IEEE_FLOAT / WAVE_FORMAT_EXTENSIBLE (mmreg.h) and the
// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT GUID (ksmedia.h): not exposed by the windows crate's enabled
// features, so defined from their documented values.
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: windows::core::GUID =
    windows::core::GUID::from_u128(0x00000003_0000_0010_8000_00AA00389B71);
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::core::HRESULT;

// AUDCLNT_E_DEVICE_INVALIDATED, from mmreg/audioclient.h: not exposed as
// a named constant by the windows crate's Win32_Media_Audio feature.
const AUDCLNT_E_DEVICE_INVALIDATED: HRESULT = HRESULT(0x88890004u32 as i32);

// How often a capture on the default device asks Windows which one that is now.
const DEFAULT_CHECK: Duration = Duration::from_secs(1);
// Just after an unplug or a switch Windows can still name the old device or refuse the new one.
const REOPEN_WAIT: Duration = Duration::from_millis(200);
const REOPEN_TRIES: u32 = 10;

pub struct MicDevice {
    pub id: String,
    pub name: String,
}

// Enumerates active capture (microphone) endpoints for the settings dropdown. Best-effort: a
// failure yields an empty list, so a broken audio stack falls back to the default device.
pub fn list_mic_devices() -> Vec<MicDevice> {
    let mut out = Vec::new();
    // S_OK and S_FALSE both add a reference that this call must give back; a thread already in
    // another apartment mode (RPC_E_CHANGED_MODE) added none.
    let com_ref = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    list_mic_devices_into(&mut out);
    if com_ref {
        unsafe { CoUninitialize() };
    }
    out
}

// The device Windows speech recognition records from: the default capture endpoint. None when
// there is no microphone or the audio stack fails.
pub fn default_mic_name() -> Option<String> {
    default_mic_name_for(eConsole)
}

// The default capture endpoint of one role (console or communications): Windows keeps a separate
// default per role and the two can name different devices.
pub fn default_mic_name_for(role: ERole) -> Option<String> {
    let com_ref = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let name = default_mic_name_inner(role);
    if com_ref {
        unsafe { CoUninitialize() };
    }
    name
}

// The name of one endpoint by its id. Windows also answers for a device that is unplugged.
pub fn device_name(id: &str) -> Option<String> {
    let com_ref = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
    let name = open_endpoint(eCapture, id).ok().and_then(|d| unsafe { device_friendly_name(&d) });
    if com_ref {
        unsafe { CoUninitialize() };
    }
    name
}

// Kept apart so every COM object is dropped before the caller's CoUninitialize.
fn default_mic_name_inner(role: ERole) -> Option<String> {
    unsafe {
        let enumerator = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eCapture, role).ok()?;
        device_friendly_name(&device)
    }
}

// Kept apart so every COM object is dropped before the caller's CoUninitialize.
fn list_mic_devices_into(out: &mut Vec<MicDevice>) {
    unsafe {
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return;
        };
        let Ok(collection): windows::core::Result<IMMDeviceCollection> =
            enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
        else {
            return;
        };
        let Ok(count) = collection.GetCount() else { return };
        for i in 0..count {
            let Ok(device) = collection.Item(i) else { continue };
            let Some(id) = endpoint_id(&device) else { continue };
            let name = device_friendly_name(&device).unwrap_or_else(|| id.clone());
            out.push(MicDevice { id, name });
        }
    }
}

unsafe fn endpoint_id(device: &IMMDevice) -> Option<String> {
    let ptr = device.GetId().ok()?;
    let id = ptr.to_string().unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(ptr.0 as *const _));
    Some(id)
}

unsafe fn device_friendly_name(device: &IMMDevice) -> Option<String> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    let store = device.OpenPropertyStore(windows::Win32::System::Com::STGM_READ).ok()?;
    let value = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
    let s = windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc(&value).ok()?;
    let name = s.to_string().unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(s.0 as *const _));
    Some(name)
}

// Packed little-endian 24-bit samples, as some USB and studio devices deliver them.
pub(crate) fn int24_to_f32(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_607.0)
        .collect()
}

// Unsigned 8-bit samples, silence at 128.
pub(crate) fn uint8_to_f32(bytes: &[u8]) -> Vec<f32> {
    bytes.iter().map(|&b| (f32::from(b) - 128.0) / 127.0).collect()
}

// Whether a captured packet adds to the timeline. A packet flagged silent may come with no data
// pointer at all, and dropping it would cut that stretch of silence out of the track and shift
// everything after it.
pub(crate) fn packet_has_audio(has_data: bool, num_frames: u32, silent: bool) -> bool {
    num_frames > 0 && (silent || has_data)
}

fn open_endpoint(flow: EDataFlow, device_id: &str) -> windows::core::Result<IMMDevice> {
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        if device_id.is_empty() {
            enumerator.GetDefaultAudioEndpoint(flow, eConsole)
        } else {
            let id = windows::core::HSTRING::from(device_id);
            enumerator.GetDevice(&id)
        }
    }
}

// Whether the capture has to open its endpoint afresh. A picked device (`chosen`) is never
// swapped for another; on the default one the stream follows Windows, also when the endpoint in
// use (`opened`) is `gone`.
pub(crate) fn reopen_on_default(chosen: &str, opened: &str, current: Option<&str>, gone: bool) -> bool {
    chosen.is_empty() && (gone || current.is_some_and(|id| id != opened))
}

fn default_endpoint_id(flow: EDataFlow) -> Option<String> {
    let device = open_endpoint(flow, "").ok()?;
    unsafe { endpoint_id(&device) }
}

// One opened endpoint and what its packets need to become the target format.
struct Stream {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    id: String,
    channels: u32,
    bits: u16,
    is_float: bool,
    resampler: AudioResampler,
}

impl Drop for Stream {
    fn drop(&mut self) {
        // A device that is already gone refuses; there is nothing left to stop then.
        let _ = unsafe { self.client.Stop() };
    }
}

impl Stream {
    unsafe fn open(flow: EDataFlow, loopback: bool, device_id: &str) -> windows::core::Result<Self> {
        let device = open_endpoint(flow, device_id)?;
        let id = endpoint_id(&device).unwrap_or_default();
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let wave_format = client.GetMixFormat()?;
        let channels = (*wave_format).nChannels as u32;
        let rate = (*wave_format).nSamplesPerSec;
        let bits = (*wave_format).wBitsPerSample;
        // GetMixFormat's shared-mode result is WAVEFORMATEXTENSIBLE in practice, and a 32-bit stream
        // is not always IEEE float: some drivers report 32-bit integer PCM, which decoded as float
        // would be full-scale noise. With WAVE_FORMAT_EXTENSIBLE the real sample type is in
        // Format.SubFormat.
        let is_float = if (*wave_format).wFormatTag == WAVE_FORMAT_EXTENSIBLE {
            let ext = wave_format as *const WAVEFORMATEXTENSIBLE;
            std::ptr::addr_of!((*ext).SubFormat).read_unaligned() == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        } else {
            (*wave_format).wFormatTag == WAVE_FORMAT_IEEE_FLOAT
        };
        let stream_flags = if loopback { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
        // The mix format is a CoTaskMem block the caller owns; Initialize
        // copies what it needs, so free it right after, success or not.
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, stream_flags, 2_000_000, 0, wave_format, None);
        windows::Win32::System::Com::CoTaskMemFree(Some(wave_format as *const _));
        init?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        let resampler = AudioResampler::new(channels, rate, REC_AUDIO_CHANNELS, REC_AUDIO_SAMPLE_RATE);
        Ok(Self { client, capture, id, channels, bits, is_float, resampler })
    }

    // Moves every packet waiting on the endpoint into the queue.
    unsafe fn pump(&mut self, queue: &AudioQueueShared) -> windows::core::Result<()> {
        let mut packet_len = self.capture.GetNextPacketSize()?;
        while packet_len != 0 {
            let mut data_ptr = std::ptr::null_mut();
            let mut num_frames = 0u32;
            let mut flags = 0u32;
            self.capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)?;
            let is_silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            if packet_has_audio(!data_ptr.is_null(), num_frames, is_silent) {
                let n = (num_frames * self.channels) as usize;
                let floats: Vec<f32> = if is_silent {
                    vec![0.0; n]
                } else if self.bits == 32 && self.is_float {
                    std::slice::from_raw_parts(data_ptr as *const f32, n).to_vec()
                } else if self.bits == 32 {
                    std::slice::from_raw_parts(data_ptr as *const i32, n)
                        .iter()
                        .map(|&s| s as f32 / i32::MAX as f32)
                        .collect()
                } else if self.bits == 16 {
                    std::slice::from_raw_parts(data_ptr as *const i16, n)
                        .iter()
                        .map(|&s| s as f32 / i16::MAX as f32)
                        .collect()
                } else if self.bits == 24 {
                    int24_to_f32(std::slice::from_raw_parts(data_ptr, n * 3))
                } else if self.bits == 8 {
                    uint8_to_f32(std::slice::from_raw_parts(data_ptr, n))
                } else {
                    vec![0.0; n] // unsupported native format -- silence rather than garbage
                };
                queue.push(&self.resampler.convert(&floats));
            }
            self.capture.ReleaseBuffer(num_frames)?;
            packet_len = self.capture.GetNextPacketSize()?;
        }
        Ok(())
    }
}

// What became of the stream when the default endpoint was opened anew.
#[derive(Debug, PartialEq)]
pub(crate) enum Followed {
    Switched,
    Kept,
    Stopped,
}

// Puts a newly opened default endpoint in the place of `stream`. Until it runs, `stream` stays
// and `between` keeps draining it; one that is not `gone` also stays when nothing new opens.
pub(crate) fn follow_default<S>(
    stream: &mut S,
    gone: bool,
    stop: &AtomicBool,
    mut open: impl FnMut() -> windows::core::Result<S>,
    mut between: impl FnMut(&mut S),
) -> windows::core::Result<Followed> {
    const STEP: Duration = Duration::from_millis(10);
    let mut tries = 0;
    while !stop.load(Ordering::Relaxed) {
        match open() {
            Ok(next) => {
                *stream = next;
                return Ok(Followed::Switched);
            }
            Err(e) if tries == REOPEN_TRIES => return if gone { Err(e) } else { Ok(Followed::Kept) },
            Err(_) => tries += 1,
        }
        for _ in 0..REOPEN_WAIT.as_millis() / STEP.as_millis() {
            between(stream);
            thread::sleep(STEP);
        }
    }
    Ok(Followed::Stopped)
}

// One capture thread. `loopback` selects system-audio capture on a render
// endpoint vs. plain capture on a capture endpoint; `device_id` picks a
// specific microphone (empty = the system default, followed when it changes). Runs until `stop` is
// set or the device is lost. A refused thread spawn is the caller's start error, not a panic.
pub fn spawn_capture(
    label: &'static str,
    flow: EDataFlow,
    loopback: bool,
    device_id: String,
    queue: Arc<AudioQueueShared>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<thread::JoinHandle<()>> {
    thread::Builder::new()
        .name(format!("rec-audio-{label}"))
        .spawn(move || unsafe {
            let com_ref = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let result = (|| -> windows::core::Result<()> {
                let mut stream = Stream::open(flow, loopback, &device_id)?;
                let mut checked = Instant::now();
                // A default device that would not open is tried again only after the next change.
                let mut refused: Option<String> = None;
                while !stop.load(Ordering::Relaxed) {
                    let read = stream.pump(&queue);
                    let gone = read.as_ref().is_err_and(|e| e.code() == AUDCLNT_E_DEVICE_INVALIDATED);
                    let mut current = None;
                    if device_id.is_empty() && checked.elapsed() >= DEFAULT_CHECK {
                        current = default_endpoint_id(flow);
                        checked = Instant::now();
                    }
                    if current.as_deref() == Some(stream.id.as_str()) {
                        refused = None;
                    }
                    let changed = current.as_deref().filter(|id| refused.as_deref() != Some(*id));
                    if reopen_on_default(&device_id, &stream.id, changed, gone) {
                        let open = || Stream::open(flow, loopback, "");
                        // A stream that fails meanwhile is seen by the next round's pump.
                        let drain = |old: &mut Stream| drop(old.pump(&queue));
                        match follow_default(&mut stream, gone, &stop, open, drain)? {
                            Followed::Switched => refused = None,
                            Followed::Stopped => break,
                            Followed::Kept => {
                                super::append_crash_log(&format!("recording audio ({label}): the new default device did not open, the previous one stays"));
                                refused = current;
                                read?;
                            }
                        }
                    } else {
                        read?;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Ok(())
            })();
            if let Err(e) = result {
                if e.code() != AUDCLNT_E_DEVICE_INVALIDATED {
                    super::append_crash_log(&format!("recording audio ({label}): {e}"));
                }
                // Any failure ends this source's capture, not only an unplugged device (a missing device or
                // a refused start), and must reach the bar instead of leaving a silent track.
                queue.mark_lost();
            }
            if com_ref {
                CoUninitialize();
            }
        })
}
