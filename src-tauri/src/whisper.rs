use super::*;
use std::io::{Read, Write};

// ---------- Local speech recognition: model catalog, PC profile, model files ----------
//
// The models are ggml files (whisper.cpp format) fetched on demand from Hugging Face after the
// user agreed to it, stored in the per-user app folder and verified against a pinned SHA-256
// before they are ever used. Nothing in this file runs recognition; it decides which model
// fits the PC, and keeps the downloaded files honest.

// One pinned download: the file name it is stored under, where it comes from, its exact size
// and its SHA-256 (lower-case hex). The size is also the hard cap while streaming.
#[derive(Clone, Copy)]
pub(crate) struct WhisperAsset {
    pub(crate) file: &'static str,
    pub(crate) url: &'static str,
    pub(crate) bytes: u64,
    pub(crate) sha256: &'static str,
}

// One model the user can pick. `label_key` / `quality_key` are i18n keys the model manager
// resolves; the id is what every command takes.
#[derive(Clone, Copy)]
pub(crate) struct WhisperModel {
    pub(crate) id: &'static str,
    pub(crate) label_key: &'static str,
    pub(crate) quality_key: &'static str,
    pub(crate) asset: WhisperAsset,
    // The model's page on the host (the same pinned commit as the download), for the manager's link.
    pub(crate) page_url: &'static str,
    // Whole GB of memory the model needs to run: see `min_ram_gb`.
    pub(crate) min_ram_gb: u32,
    // Whether the model belongs to the large-v3 family (turbo and the full large ones), which
    // loops without the full window and so gets the tuned recognition settings.
    pub(crate) large_v3: bool,
}

impl WhisperModel {
    // A model file the user picked: it stays where it is and has no pin.
    pub(crate) fn is_custom(&self) -> bool {
        self.id.starts_with(crate::whisper_custom::ID_PREFIX)
    }
}

pub(crate) const WHISPER_BASE: &str = "base";
pub(crate) const WHISPER_SMALL: &str = "small";
pub(crate) const WHISPER_TURBO: &str = "turbo";
pub(crate) const WHISPER_TURBO_Q8: &str = "turbo-q8";
pub(crate) const WHISPER_TURBO_F16: &str = "turbo-f16";
pub(crate) const WHISPER_LARGE_Q5: &str = "large-q5";
pub(crate) const WHISPER_LARGE_F16: &str = "large-f16";

// Memory a model needs, in whole GB: its file size times 1.3 plus 1 GB for the working state,
// rounded up. Compared with the installed memory, which is counted in the same GB.
pub(crate) const fn min_ram_gb(bytes: u64) -> u32 {
    const GB: u64 = 1 << 30;
    ram_need_bytes(bytes).div_ceil(GB) as u32
}

// The same need in bytes, before the round-up: what the memory picture shows for a model.
pub(crate) const fn ram_need_bytes(bytes: u64) -> u64 {
    bytes * 13 / 10 + (1 << 30)
}

// Graphics memory the engine keeps free beside the model: scratch buffers and the display.
const GPU_MEMORY_RESERVE: u128 = 512 * 1024 * 1024;

// Dedicated graphics memory a model needs: its file size times 1.2 plus the reserve.
pub(crate) fn required_bytes(model_bytes: u64) -> u128 {
    (u128::from(model_bytes) * 6).div_ceil(5) + GPU_MEMORY_RESERVE
}

// Multilingual models, smallest first (quantised ones and the full-precision large ones). Hashes are the files' own SHA-256 as listed by
// the host. Each URL names a fixed commit of its repo, so a later upload there never changes
// what is fetched. The tiny model used by the tests is never offered here.
pub(crate) static WHISPER_MODELS: [WhisperModel; 7] = [
    WhisperModel {
        id: WHISPER_BASE,
        label_key: "whisperModelBase",
        quality_key: "whisperQualityBase",
        asset: WhisperAsset {
            file: "ggml-base-q5_1.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
            bytes: 59_707_625,
            sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
        min_ram_gb: min_ram_gb(59_707_625),
        large_v3: false,
    },
    WhisperModel {
        id: WHISPER_SMALL,
        label_key: "whisperModelSmall",
        quality_key: "whisperQualitySmall",
        asset: WhisperAsset {
            file: "ggml-small-q5_1.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
            bytes: 190_085_487,
            sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
        min_ram_gb: min_ram_gb(190_085_487),
        large_v3: false,
    },
    WhisperModel {
        id: WHISPER_TURBO,
        label_key: "whisperModelTurbo",
        quality_key: "whisperQualityTurbo",
        asset: WhisperAsset {
            file: "ggml-large-v3-turbo-q5_0.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
            bytes: 574_041_195,
            sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
        min_ram_gb: min_ram_gb(574_041_195),
        large_v3: true,
    },
    WhisperModel {
        id: WHISPER_TURBO_Q8,
        label_key: "whisperModelTurboQ8",
        quality_key: "whisperQualityTurboQ8",
        asset: WhisperAsset {
            file: "ggml-large-v3-turbo-q8_0.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q8_0.bin",
            bytes: 874_188_075,
            sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q8_0.bin",
        min_ram_gb: min_ram_gb(874_188_075),
        large_v3: true,
    },
    WhisperModel {
        id: WHISPER_TURBO_F16,
        label_key: "whisperModelTurboF16",
        quality_key: "whisperQualityTurboF16",
        asset: WhisperAsset {
            file: "ggml-large-v3-turbo.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo.bin",
            bytes: 1_624_555_275,
            sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo.bin",
        min_ram_gb: min_ram_gb(1_624_555_275),
        large_v3: true,
    },
    WhisperModel {
        id: WHISPER_LARGE_Q5,
        label_key: "whisperModelLargeQ5",
        quality_key: "whisperQualityLargeQ5",
        asset: WhisperAsset {
            file: "ggml-large-v3-q5_0.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-q5_0.bin",
            bytes: 1_081_140_203,
            sha256: "d75795ecff3f83b5faa89d1900604ad8c780abd5739fae406de19f23ecd98ad1",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-q5_0.bin",
        min_ram_gb: min_ram_gb(1_081_140_203),
        large_v3: true,
    },
    WhisperModel {
        id: WHISPER_LARGE_F16,
        label_key: "whisperModelLargeF16",
        quality_key: "whisperQualityLargeF16",
        asset: WhisperAsset {
            file: "ggml-large-v3.bin",
            url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3.bin",
            bytes: 3_095_033_483,
            sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2",
        },
        page_url: "https://huggingface.co/ggerganov/whisper.cpp/blob/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3.bin",
        min_ram_gb: min_ram_gb(3_095_033_483),
        large_v3: true,
    },
];

// The Silero voice-activity model that splits speech into phrases. It is tiny and downloads
// with the first model under the same consent.
pub(crate) const WHISPER_VAD: WhisperAsset = WhisperAsset {
    file: "ggml-silero-v5.1.2.bin",
    url: "https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v5.1.2.bin",
    bytes: 885_098,
    sha256: "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf",
};

// Refuses a model the installed memory cannot hold. An unknown amount (0 GB, the memory query
// failed) never refuses: the load itself then reports a real shortage. The error carries the
// needed GB after the code, so the message can name it.
pub(crate) fn check_ram(model: &WhisperModel, p: &SystemProfile) -> Result<(), String> {
    if p.ram_gb != 0 && p.ram_gb < model.min_ram_gb {
        Err(format!("{}:{}", VOICE_ERR_RAM, model.min_ram_gb))
    } else {
        Ok(())
    }
}

pub(crate) fn whisper_model(id: &str) -> Option<&'static WhisperModel> {
    WHISPER_MODELS.iter().find(|m| m.id == id).or_else(|| crate::whisper_custom::lookup(id))
}

// ---------- PC profile and recommendation ----------

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SystemProfile {
    pub(crate) physical_cores: u32,
    pub(crate) logical_cores: u32,
    pub(crate) ram_gb: u32,
    pub(crate) avx2: bool,
}

// Total memory in whole GB, rounded to the nearest: a 16 GB PC reports about 15.9 GB because
// part is reserved for hardware, and must still count as 16.
pub(crate) fn ram_gb_from_bytes(bytes: u64) -> u32 {
    (bytes.saturating_add(1 << 29) >> 30).min(u64::from(u32::MAX)) as u32
}

// Counts physical cores (one record each) and logical processors (set bits of each record's
// affinity masks) in a GetLogicalProcessorInformationEx(RelationProcessorCore) buffer: a run
// of variable-sized records, each starting with its relationship and byte size.
pub(crate) fn count_cores(buf: &[u8]) -> (u32, u32) {
    const RELATION_PROCESSOR_CORE: u32 = 0;
    // Record header (relationship, size) then Flags, EfficiencyClass and 20 reserved bytes
    // put the group count at 30 and the first affinity mask at 32.
    const GROUP_COUNT_AT: usize = 30;
    const MASKS_AT: usize = 32;
    let word = std::mem::size_of::<usize>();
    // One GROUP_AFFINITY: the mask, then the group number and three reserved 16-bit words.
    let stride = word + 8;
    let u32_at = |at: usize| u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
    let (mut physical, mut logical) = (0u32, 0u32);
    let mut off = 0usize;
    while off + 8 <= buf.len() {
        let size = u32_at(off + 4) as usize;
        if size < 8 || off + size > buf.len() {
            break;
        }
        if u32_at(off) == RELATION_PROCESSOR_CORE && size >= MASKS_AT {
            physical += 1;
            let groups = u16::from_le_bytes([buf[off + GROUP_COUNT_AT], buf[off + GROUP_COUNT_AT + 1]]) as usize;
            for g in 0..groups {
                let at = off + MASKS_AT + g * stride;
                if at + word > off + size {
                    break;
                }
                let mut mask = [0u8; 8];
                mask[..word].copy_from_slice(&buf[at..at + word]);
                logical += u64::from_le_bytes(mask).count_ones();
            }
        }
        off += size;
    }
    (physical, logical)
}

#[cfg(windows)]
fn read_core_records() -> Option<Vec<u8>> {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    let mut len = 0u32;
    // The first call only reports the size the records need.
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
    }
    if len == 0 {
        return None;
    }
    // u64 words keep the buffer aligned for the record structs the call writes into it.
    let mut words = vec![0u64; (len as usize).div_ceil(8)];
    let ptr = words.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, Some(ptr), &mut len) }.ok()?;
    let bytes = unsafe { std::slice::from_raw_parts(words.as_ptr() as *const u8, len as usize) };
    Some(bytes.to_vec())
}

#[cfg(windows)]
fn total_ram_bytes() -> Option<u64> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    Some(status.ullTotalPhys)
}

#[cfg(not(windows))]
fn read_core_records() -> Option<Vec<u8>> {
    None
}

#[cfg(not(windows))]
fn total_ram_bytes() -> Option<u64> {
    None
}

fn has_avx2() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    {
        std::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
    {
        false
    }
}

// What this PC offers. A failed memory query reads as 0 GB, so the recommendation then lands
// on the smallest model; a failed core query falls back to the logical processor count.
pub(crate) fn system_profile() -> SystemProfile {
    static PROFILE: std::sync::OnceLock<SystemProfile> = std::sync::OnceLock::new();
    *PROFILE.get_or_init(|| {
        let fallback = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(1);
        let (physical, logical) = read_core_records().map(|b| count_cores(&b)).unwrap_or((0, 0));
        SystemProfile {
            physical_cores: if physical == 0 { fallback } else { physical },
            logical_cores: if logical == 0 { fallback } else { logical },
            ram_gb: total_ram_bytes().map(ram_gb_from_bytes).unwrap_or(0),
            avx2: has_avx2(),
        }
    })
}

// ggml is built without native CPU tuning, which still needs AVX2; on a processor without it
// the first compute kernel would hit an illegal instruction and take the app down.
pub(crate) fn whisper_supported(p: &SystemProfile) -> bool {
    p.avx2
}

// Runs `load` (the first thing that touches ggml) only on a supported PC; otherwise it is never
// called and the start is refused with the CPU code.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn load_if_supported<T>(p: &SystemProfile, load: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    if whisper_supported(p) {
        load()
    } else {
        Err(VOICE_ERR_CPU.to_string())
    }
}

// What the recommendation needs to know about the best graphics card: its dedicated memory and
// whether it is a software renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GpuFit {
    pub(crate) dedicated_bytes: u64,
    pub(crate) software: bool,
    // The compact large model already failed to start on this card in this run.
    pub(crate) large_failed: bool,
}

impl GpuFit {
    fn has_room_for(&self, id: &str) -> bool {
        let bytes = whisper_model(id).map_or(u64::MAX, |m| m.asset.bytes);
        !self.software && u128::from(self.dedicated_bytes) >= required_bytes(bytes)
    }

    // A hardware adapter with room for the turbo model (the one a graphics card makes comfortable).
    fn runs_turbo(&self) -> bool {
        self.has_room_for(WHISPER_TURBO)
    }

    // A hardware adapter with room for the compact large model, which has not failed on it.
    fn runs_large(&self) -> bool {
        !self.large_failed && self.has_room_for(WHISPER_LARGE_Q5)
    }
}

// The model that suits a PC. On the processor, from measured speed (seconds of work per second
// of audio, host with 20 physical cores): base 0.07 at 10 threads and 0.10 at 4; small 0.20 at
// 10 and 0.32 to 0.37 at 4; large-v3-turbo about 1.0 at 10 and 1.6 to 2.0 at 4, so no PC
// reaches a comfortable speed with it there. Small is therefore the pick from 4 physical cores
// and 8 GB memory with AVX2; anything weaker gets base. With a usable graphics card (hardware,
// enough dedicated memory for the turbo model, not failed for it) the turbo model runs in real
// time, so it is the pick instead, and a card with room for the compact large model gets that one,
// the most accurate model that still keeps up. Without AVX2 the engine does not run at all, card
// or not.
pub(crate) fn recommend(p: &SystemProfile, gpu: Option<GpuFit>) -> &'static str {
    if !p.avx2 {
        WHISPER_BASE
    } else if gpu.is_some_and(|g| g.runs_large()) {
        WHISPER_LARGE_Q5
    } else if gpu.is_some_and(|g| g.runs_turbo()) {
        WHISPER_TURBO
    } else if p.physical_cores < 4 || p.ram_gb < 8 {
        WHISPER_BASE
    } else {
        WHISPER_SMALL
    }
}

// The graphics card the recommendation may count on: none when the setting is off or the build
// has no graphics support.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn gpu_fit_for_recommendation(ui_flags: &std::collections::HashMap<String, bool>) -> Option<GpuFit> {
    #[cfg(feature = "whisper")]
    {
        use crate::whisper_gpu::{enabled, recommendation_fit};
        enabled(ui_flags).then(|| whisper_model(WHISPER_TURBO).and_then(recommendation_fit)).flatten()
    }
    #[cfg(not(feature = "whisper"))]
    {
        let _ = ui_flags;
        None
    }
}

// The model a dictation session loads: the chosen one when it is downloaded, else the one that
// suits this PC when it is, else the first downloaded one in catalog order. None = nothing downloaded.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn pick_session_model(
    downloaded: &dyn Fn(&WhisperModel) -> bool,
    chosen: &str,
    recommended: &str,
) -> Option<&'static WhisperModel> {
    [chosen, recommended]
        .iter()
        .filter_map(|id| whisper_model(id))
        .find(|m| downloaded(m))
        .or_else(|| WHISPER_MODELS.iter().find(|m| downloaded(m)))
}

// A chosen custom file that is gone: reported as such, never swapped for another model.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn chosen_custom_missing(dir: &Path, chosen: &str) -> bool {
    whisper_model(chosen).is_some_and(|m| m.is_custom() && !model_downloaded(dir, m))
}

// The model a dictation start loads for these settings (see pick_session_model), the same pick the
// start command and the background check both use.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn session_model_for(
    dir: &Path,
    chosen: &str,
    ui_flags: &std::collections::HashMap<String, bool>,
) -> Option<&'static WhisperModel> {
    let gpu_fit = gpu_fit_for_recommendation(ui_flags);
    pick_session_model(&|m| model_downloaded(dir, m), chosen, recommend(&system_profile(), gpu_fit))
}

// ---------- Model files on disk ----------

// Where the models live: the per-user app folder unless the user moved them (see whisper_move),
// never the data folder (which can be shared) and never beside the exe. None while the files are
// on the move.
pub(crate) fn whisper_dir() -> Option<PathBuf> {
    crate::whisper_move::current_dir()
}

fn is_complete(dir: &Path, asset: &WhisperAsset) -> bool {
    fs::metadata(dir.join(asset.file)).map(|m| m.is_file() && m.len() == asset.bytes).unwrap_or(false)
}

// A model counts as downloaded when its file has exactly the pinned size; the hash was checked
// before the file got its final name.
pub(crate) fn model_downloaded(dir: &Path, model: &WhisperModel) -> bool {
    if model.is_custom() {
        // The user's own file: present is enough, its size may have changed since it was added.
        return fs::metadata(dir.join(model.asset.file)).is_ok_and(|m| m.is_file());
    }
    is_complete(dir, &model.asset)
}

pub(crate) fn vad_downloaded(dir: &Path) -> bool {
    is_complete(dir, &WHISPER_VAD)
}

pub(crate) fn any_model_downloaded(dir: &Path) -> bool {
    WHISPER_MODELS.iter().any(|m| model_downloaded(dir, m))
}

// The model a running dictation session holds open: it must not be deleted under it. Set and
// cleared by the session itself.
pub(crate) static WHISPER_ACTIVE_MODEL: Mutex<Option<String>> = Mutex::new(None);

// The model that sits in memory right now: the one a session holds, else the one an idle GPU
// worker keeps loaded for the next session.
pub(crate) fn loaded_model_now() -> Option<String> {
    let active = WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).clone();
    #[cfg(feature = "whisper")]
    let active = active.or_else(|| crate::whisper_gpu::pooled_model().map(str::to_owned));
    active
}

pub(crate) const WHISPER_ERR_BUSY: &str = "whisper-busy";
pub(crate) const WHISPER_ERR_CONSENT: &str = "whisper-consent-missing";
pub(crate) const WHISPER_ERR_UNKNOWN: &str = "whisper-unknown-model";
pub(crate) const WHISPER_ERR_IN_USE: &str = "whisper-model-in-use";
pub(crate) const WHISPER_ERR_TOO_LARGE: &str = "whisper-too-large";
pub(crate) const WHISPER_ERR_DAMAGED: &str = "whisper-damaged";
pub(crate) const WHISPER_ERR_INSECURE: &str = "whisper-insecure-url";
pub(crate) const WHISPER_ERR_CANCELLED: &str = "cancelled";
// The code a dictation start is refused with on a processor without AVX2.
pub(crate) const VOICE_ERR_CPU: &str = "voice-whisper-cpu";
// A downloaded model the engine could not load: intact (most often too little free memory), or
// damaged and removed.
pub(crate) const VOICE_ERR_LOAD: &str = "voice-whisper-load";
// A model that needs more memory than this PC has; sent as "voice-whisper-ram:<GB needed>".
pub(crate) const VOICE_ERR_RAM: &str = "voice-whisper-ram";
pub(crate) const VOICE_ERR_MODEL_DAMAGED: &str = "voice-whisper-damaged";

// Whether a file still has the asset's pinned size and SHA-256. Reads the whole file, so the way
// to a session goes through verified_against_pin, which does it once per file and process.
#[cfg(test)]
pub(crate) fn file_matches_pin(path: &Path, asset: &WhisperAsset) -> bool {
    file_matches_pin_reporting(path, asset, &mut |_| {})
}

// Bytes between two progress calls while hashing.
const HASH_REPORT_STEP: u64 = 16 << 20;

// Reads the file and compares its size and SHA-256 with the pin. `step` gets the bytes read so far
// after every block and says whether to go on; None when it said stop. A file that is there and
// could not be read is an error, not a mismatch: only a proven difference may cost the file.
fn hash_matches_pin(path: &Path, asset: &WhisperAsset, step: &mut dyn FnMut(u64) -> bool) -> std::io::Result<Option<bool>> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Some(false)),
        Err(e) => return Err(e),
    };
    let Some(want) = hex_decode(asset.sha256) else { return Ok(Some(false)) };
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                total += n as u64;
                hasher.update(&buf[..n]);
                if !step(total) {
                    return Ok(None);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(Some(total == asset.bytes && ct_eq(hasher.finish().as_ref(), &want)))
}

// As file_matches_pin; `progress` gets the bytes hashed so far about every HASH_REPORT_STEP.
#[cfg(test)]
pub(crate) fn file_matches_pin_reporting(path: &Path, asset: &WhisperAsset, progress: &mut dyn FnMut(u64)) -> bool {
    read_against_pin(path, asset, progress).unwrap_or(false)
}

// Hashes the file now, whatever was verified before; Err when it could not be read.
pub(crate) fn read_against_pin(path: &Path, asset: &WhisperAsset, progress: &mut dyn FnMut(u64)) -> std::io::Result<bool> {
    let mut reported = 0u64;
    hash_matches_pin(path, asset, &mut |total| {
        if total / HASH_REPORT_STEP != reported / HASH_REPORT_STEP {
            progress(total);
        }
        reported = total;
        true
    })
    .map(|matches| matches.unwrap_or(false))
}

// Whether a model file that just failed to load is damaged and may be removed. A file this run
// already verified and that has not changed since is not: `read`, the full hash, is not asked.
#[cfg_attr(not(feature = "whisper"), allow(dead_code))]
pub(crate) fn damaged_since_verified(path: &Path, asset: &WhisperAsset, read: &mut dyn FnMut() -> std::io::Result<bool>) -> bool {
    if pinned_key(path, asset).is_ok_and(|key| is_pinned(&key)) {
        return false;
    }
    matches!(read(), Ok(false))
}

// Files already hashed in this run: path, size, modified time and the pinned hash they matched.
// A file that is replaced or edited afterwards changes its size or modified time and is hashed
// again, so the full read happens once per process and file, not on every dictation start.
type PinnedFile = (PathBuf, u64, Option<std::time::SystemTime>, &'static str);
static PIN_VERIFIED: Mutex<Vec<PinnedFile>> = Mutex::new(Vec::new());

fn pinned_key(path: &Path, asset: &WhisperAsset) -> std::io::Result<PinnedFile> {
    let meta = fs::metadata(path)?;
    Ok((path.to_path_buf(), meta.len(), meta.modified().ok(), asset.sha256))
}

fn is_pinned(key: &PinnedFile) -> bool {
    PIN_VERIFIED.lock().unwrap_or_else(|e| e.into_inner()).contains(key)
}

fn remember_pinned(key: PinnedFile) {
    let mut seen = PIN_VERIFIED.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&key) {
        seen.push(key);
    }
}

// A download that just matched its hash and got its final name: it counts as verified in this run,
// so the first dictation start does not read the file again.
pub(crate) fn remember_verified(path: &Path, asset: &WhisperAsset) {
    if let Ok(key) = pinned_key(path, asset) {
        remember_pinned(key);
    }
}

// Whether the file matches its pinned size and SHA-256, hashing it only the first time this
// process asks (see PIN_VERIFIED). The download checks the hash before the file gets its final
// name; this is the check before the engine opens it, so a model swapped or damaged on disk
// since then is refused instead of being handed to the native parser.
pub(crate) fn verified_against_pin(path: &Path, asset: &WhisperAsset) -> bool {
    verified_against_pin_reporting(path, asset, &mut |_| {})
}

// As verified_against_pin; `progress` only gets calls when the file is really hashed now, or while
// a background pass that is hashing this very file is waited for.
pub(crate) fn verified_against_pin_reporting(path: &Path, asset: &WhisperAsset, progress: &mut dyn FnMut(u64)) -> bool {
    check_pin(path, asset, progress).unwrap_or(false)
}

// As verified_against_pin_reporting, with the two ways to fail kept apart: Ok(false) is a proven
// difference (a missing file included), Err a file that could not be looked at.
fn check_pin(path: &Path, asset: &WhisperAsset, progress: &mut dyn FnMut(u64)) -> std::io::Result<bool> {
    let key = match pinned_key(path, asset) {
        Ok(key) => key,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    if is_pinned(&key) {
        return Ok(true);
    }
    // Held until the hash is remembered: a background pass that comes to this file meanwhile waits.
    let _claim = crate::whisper_prehash::claim(path, progress, &|| false);
    if is_pinned(&key) {
        return Ok(true);
    }
    let matches = read_against_pin(path, asset, progress)?;
    if matches {
        remember_pinned(key);
    }
    Ok(matches)
}

// The background pass: as verified_against_pin, but `step` can stop the read (None then). A file
// that does not match is only reported, never removed: the check on the way to a session does that.
pub(crate) fn verify_in_background(path: &Path, asset: &WhisperAsset, step: &mut dyn FnMut(u64) -> bool) -> Option<bool> {
    let key = pinned_key(path, asset).ok()?;
    if is_pinned(&key) {
        return Some(true);
    }
    let matches = hash_matches_pin(path, asset, step).ok()??;
    if matches {
        remember_pinned(key);
    }
    Some(matches)
}

// A file's size and modified time: what a process that already verified the file hands to a
// child, so the child can skip hashing the same bytes again. Any change to the file changes it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FileStamp {
    pub(crate) size: u64,
    pub(crate) modified_ns: u128,
}

impl FileStamp {
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        let modified = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(Self { size: meta.len(), modified_ns: modified.as_nanos() })
    }

    // "<size>-<modified ns>", one command-line word.
    pub(crate) fn encode(&self) -> String {
        format!("{}-{}", self.size, self.modified_ns)
    }

    pub(crate) fn decode(text: &str) -> Option<Self> {
        let (size, modified) = text.split_once('-')?;
        Some(Self { size: size.parse().ok()?, modified_ns: modified.parse().ok()? })
    }
}

// Whether a file the parent verified may be loaded without hashing it again: only when its
// current stamp is the one the parent saw.
pub(crate) fn can_skip_hash(trusted: Option<FileStamp>, current: Option<FileStamp>) -> bool {
    trusted.is_some() && trusted == current
}

// The stamp of a model file that matches its pin (hashed here only if this run has not yet).
pub(crate) fn verified_stamp(dir: &Path, model: &WhisperModel) -> Option<FileStamp> {
    let path = dir.join(model.asset.file);
    (model.is_custom() || verified_against_pin(&path, &model.asset)).then(|| FileStamp::of(&path)).flatten()
}

// The checks before the engine opens a model and the voice-activity file. A model that no longer
// matches its pin is removed, so the models window offers the download again, and the load is
// refused with the damaged-model code, the same one a failed load of a bad file ends in. A damaged
// voice-activity file is only removed: the engine runs without its filter, and the next download
// run brings the file back. A file that cannot be read stays, and the load fails as any other.
#[cfg(test)]
pub(crate) fn verify_engine_files(dir: &Path, model: &WhisperModel) -> Result<(), String> {
    verify_engine_files_trusting(dir, model, None)
}

// As verify_engine_files, but a model file whose stamp is the one `trusted` names is not hashed
// again (a parent process already did); the voice-activity file is always checked.
pub(crate) fn verify_engine_files_trusting(dir: &Path, model: &WhisperModel, trusted: Option<FileStamp>) -> Result<(), String> {
    verify_engine_files_reporting(dir, model, trusted, None)
}

// As verify_engine_files_trusting; the hashing of the model file is reported to `progress`.
pub(crate) fn verify_engine_files_reporting(
    dir: &Path,
    model: &WhisperModel,
    trusted: Option<FileStamp>,
    progress: Option<&crate::whisper_progress::LoadReporter>,
) -> Result<(), String> {
    let model_path = dir.join(model.asset.file);
    if model.is_custom() {
        crate::whisper_custom::check_before_load(&model_path)?;
    } else if !can_skip_hash(trusted, FileStamp::of(&model_path)) {
        let matches = check_pin(&model_path, &model.asset, &mut |done| {
            if let Some(progress) = progress {
                progress.hashed(done, model.asset.bytes);
            }
        });
        if !matches.map_err(unreadable)? {
            let _ = fs::remove_file(&model_path);
            return Err(VOICE_ERR_MODEL_DAMAGED.to_string());
        }
    }
    let vad_path = dir.join(WHISPER_VAD.file);
    if vad_downloaded(dir) && !check_pin(&vad_path, &WHISPER_VAD, &mut |_| {}).map_err(unreadable)? {
        let _ = fs::remove_file(&vad_path);
    }
    Ok(())
}

fn unreadable(e: std::io::Error) -> String {
    append_crash_log(&format!("voice: a model file could not be read: {e}"));
    VOICE_ERR_LOAD.to_string()
}

// Removes a model's file (and a stale partial download of it) unless `active` names it.
#[cfg(test)]
pub(crate) fn delete_model_in(dir: &Path, model: &WhisperModel, active: &Mutex<Option<String>>) -> Result<(), String> {
    delete_model_releasing(dir, model, active, &|_| {})
}

// Like `delete_model_in`, but first lets `release_idle` free a worker that keeps the model loaded
// without a session (the file is mapped while it does), once the model is known to be deletable.
pub(crate) fn delete_model_releasing(
    dir: &Path,
    model: &WhisperModel,
    active: &Mutex<Option<String>>,
    release_idle: &dyn Fn(&str),
) -> Result<(), String> {
    // A custom file is the user's: it can be forgotten from the list, never deleted from here.
    if model.is_custom() {
        return Err(WHISPER_ERR_UNKNOWN.to_string());
    }
    if active.lock().unwrap_or_else(|e| e.into_inner()).as_deref() == Some(model.id) {
        return Err(WHISPER_ERR_IN_USE.to_string());
    }
    release_idle(model.id);
    let part = dir.join(format!("{}.part", model.asset.file));
    for path in [dir.join(model.asset.file), part] {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("delete: {e}")),
        }
    }
    Ok(())
}

// Removes what a cut-off download (`<file>.part`) or move (`<file>.moving`) left of the app's own
// files. The models folder is the user's choice, so any other file there is not the app's to
// delete. Only called while no download or move runs. Returns how many files went.
pub(crate) fn sweep_partial_downloads(dir: &Path) -> usize {
    WHISPER_MODELS
        .iter()
        .map(|m| m.asset.file)
        .chain([WHISPER_VAD.file])
        .flat_map(|file| [format!("{file}.part"), format!("{file}.moving")])
        .map(|name| dir.join(name))
        .filter(|path| path.is_file() && fs::remove_file(path).is_ok())
        .count()
}

// ---------- Consent ----------

// How long an accepted download dialog stays valid for the download that follows it.
const WHISPER_CONSENT_TTL_MS: u64 = 120_000;
// The models the dialog was accepted for and when (ms since the epoch).
pub(crate) static WHISPER_CONSENT: Mutex<Option<(Vec<String>, u64)>> = Mutex::new(None);

// Consumes the recorded consent: true only when every wanted model was among the ones it was
// given for, no longer than the validity window before `now_ms`. One-shot, so every download
// request needs its own accepted dialog.
pub(crate) fn take_whisper_consent(slot: &Mutex<Option<(Vec<String>, u64)>>, models: &[String], now_ms: u64) -> bool {
    match slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
        Some((granted, at)) => {
            !models.is_empty()
                && models.iter().all(|m| granted.contains(m))
                && at != 0
                && now_ms >= at
                && now_ms - at <= WHISPER_CONSENT_TTL_MS
        }
        None => false,
    }
}

// Held for the whole download: a second start is refused instead of sharing one cancel flag.
pub(crate) static WHISPER_DOWNLOAD_RUNNING: AtomicBool = AtomicBool::new(false);
// Set by cancel_whisper_download and polled between chunks.
pub(crate) static WHISPER_DOWNLOAD_CANCEL: AtomicBool = AtomicBool::new(false);

// ---------- Download ----------

// The HTTP client for the model files: https only, which the client also enforces on every
// redirect, a handful of redirects (the host forwards to its CDN), proxy variables ignored
// like the other large downloads, and bounded connect and per-read times so a stalled
// transfer ends while a slow one can still finish.
fn whisper_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .https_only(true)
        .tls_config(crate::ffmpeg::http_tls())
        .max_redirects(5)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into()
}

// What the transfer yields: the body and the announced length, if any.
pub(crate) type WhisperBody = (Box<dyn Read>, Option<u64>);

// Test hook (armed only through a command that refuses without the start-up variable): the next
// model download arrives with its first byte flipped, so the pinned hash must reject it.
pub(crate) static WHISPER_CORRUPT_NEXT: AtomicBool = AtomicBool::new(false);

struct FlipFirstByte<R: Read> {
    inner: R,
    flipped: bool,
}

impl<R: Read> Read for FlipFirstByte<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 && !self.flipped {
            buf[0] ^= 0xFF;
            self.flipped = true;
        }
        Ok(n)
    }
}

// Passes the body through, or damages it once when `armed` was set (and clears it).
pub(crate) fn maybe_corrupt(body: WhisperBody, armed: &AtomicBool) -> WhisperBody {
    if armed.swap(false, Ordering::SeqCst) {
        (Box::new(FlipFirstByte { inner: body.0, flipped: false }), body.1)
    } else {
        body
    }
}

pub(crate) fn open_https(url: &str) -> Result<WhisperBody, String> {
    if !url.starts_with("https://") {
        return Err(WHISPER_ERR_INSECURE.to_string());
    }
    let resp = whisper_agent()
        .get(url)
        .header("User-Agent", brand::USER_AGENT)
        .call()
        .map_err(|e| format!("download: {e}"))?;
    let total = resp
        .headers()
        .get("Content-Length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok());
    Ok((Box::new(resp.into_body().into_reader()), total))
}

// Removes the partial file on every way out that did not rename it, a panic included.
struct PartFile {
    path: PathBuf,
    keep: bool,
}
impl Drop for PartFile {
    fn drop(&mut self) {
        if !self.keep {
            let _ = fs::remove_file(&self.path);
        }
    }
}

// Streams one asset into `<file>.part` inside `dir`, hashing while it writes, and gives it its
// final name only after the size and the pinned SHA-256 (constant-time compare) match. A
// cancel, a body larger than the pinned size, a short body, a hash mismatch or any I/O error
// leaves no file behind. `open` is the transfer (a fake one in tests); `progress` gets
// (done, total) whenever the shown whole percent changes.
pub(crate) fn fetch_asset(
    asset: &WhisperAsset,
    dir: &Path,
    cancel: &AtomicBool,
    open: &dyn Fn(&str) -> Result<WhisperBody, String>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    if cancel.load(Ordering::SeqCst) {
        return Err(WHISPER_ERR_CANCELLED.to_string());
    }
    fs::create_dir_all(dir).map_err(|e| format!("target dir: {e}"))?;
    let final_path = dir.join(asset.file);
    let mut part = PartFile { path: dir.join(format!("{}.part", asset.file)), keep: false };
    let _ = fs::remove_file(&part.path);
    let (mut reader, announced) = open(asset.url)?;
    if announced.is_some_and(|n| n > asset.bytes) {
        return Err(WHISPER_ERR_TOO_LARGE.to_string());
    }
    let mut file = fs::File::create(&part.path).map_err(|e| format!("write: {e}"))?;
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    let mut last_pct: Option<u64> = None;
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(WHISPER_ERR_CANCELLED.to_string());
        }
        let n = reader.read(&mut buf).map_err(|e| format!("read: {e}"))?;
        if n == 0 {
            break;
        }
        done += n as u64;
        if done > asset.bytes {
            return Err(WHISPER_ERR_TOO_LARGE.to_string());
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("write: {e}"))?;
        let pct = done * 100 / asset.bytes.max(1);
        if last_pct != Some(pct) {
            last_pct = Some(pct);
            progress(done, asset.bytes);
        }
    }
    file.flush().map_err(|e| format!("write: {e}"))?;
    drop(file);
    if cancel.load(Ordering::SeqCst) {
        return Err(WHISPER_ERR_CANCELLED.to_string());
    }
    let want = hex_decode(asset.sha256).ok_or_else(|| "bad pinned hash".to_string())?;
    if done != asset.bytes || !ct_eq(hasher.finish().as_ref(), &want) {
        return Err(WHISPER_ERR_DAMAGED.to_string());
    }
    fs::rename(&part.path, &final_path).map_err(|e| format!("write: {e}"))?;
    part.keep = true;
    remember_verified(&final_path, asset);
    Ok(final_path)
}

// Installs one model: first the voice-activity file when it is missing (the same consent
// covers it), then the model itself. `progress` reports the model's bytes only; the voice file
// is under a megabyte.
pub(crate) fn install_model(
    dir: &Path,
    vad: &WhisperAsset,
    model: &WhisperAsset,
    cancel: &AtomicBool,
    open: &dyn Fn(&str) -> Result<WhisperBody, String>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    if !is_complete(dir, vad) {
        fetch_asset(vad, dir, cancel, open, &mut |_, _| {})?;
    }
    if !is_complete(dir, model) {
        fetch_asset(model, dir, cancel, open, progress)?;
    }
    Ok(())
}
