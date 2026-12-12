use crate::{lock, Db};
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

// ---------------------------------------------------------------------------
// Graphics memory snapshot for the speech models window: the card's name, its dedicated memory,
// how much of it is taken and by whom, and what each model would need. The window asks when it
// opens and every couple of seconds while it stays open; nothing here polls. Every query can
// fail (no card, the counters switched off, a locked-down PC); a failure leaves that field out
// of the answer and never becomes an error.
// ---------------------------------------------------------------------------

// How many programs are named in the list; the rest are summed.
pub(crate) const TOP_PROCESSES: usize = 5;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProcessUse {
    pub(crate) name: String,
    pub(crate) bytes: u64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub(crate) struct GpuSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) adapter: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) used_bytes: Option<u64>,
    // Graphics memory each model needs to run on the card, by model id.
    pub(crate) model_bytes: HashMap<String, u64>,
    // The biggest users, largest first, at most TOP_PROCESSES; absent when the counters failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) top: Option<Vec<ProcessUse>>,
    // Everything below the list, summed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) other_bytes: Option<u64>,
    // The model a dictation session holds open right now.
    pub(crate) loaded_model: Option<String>,
}

// An instance of the "GPU Process Memory" counter is named
// `pid_<pid>_luid_0x<high>_0x<low>_phys_<n>`: the owning process, the adapter's LUID (high and
// low halves, hex) and the physical adapter index. Anything else is not understood.
pub(crate) fn parse_instance(name: &str) -> Option<(u32, [u8; 8])> {
    let rest = name.strip_prefix("pid_")?;
    let (pid, rest) = rest.split_once("_luid_0x")?;
    Some((pid.parse().ok()?, parse_luid(rest)?))
}

// An instance of the "GPU Adapter Memory" counter is named `luid_0x<high>_0x<low>_phys_<n>`.
pub(crate) fn parse_adapter_instance(name: &str) -> Option<[u8; 8]> {
    parse_luid(name.strip_prefix("luid_0x")?)
}

// The part of an instance name after `luid_0x`: `<high>_0x<low>_phys_<n>`.
fn parse_luid(rest: &str) -> Option<[u8; 8]> {
    let (high, rest) = rest.split_once("_0x")?;
    let (low, phys) = rest.split_once("_phys_")?;
    phys.parse::<u32>().ok()?;
    let high = u32::from_str_radix(high, 16).ok()?;
    let low = u32::from_str_radix(low, 16).ok()?;
    let mut luid = [0u8; 8];
    luid[..4].copy_from_slice(&low.to_le_bytes());
    luid[4..].copy_from_slice(&high.to_le_bytes());
    Some(luid)
}

// What the adapter itself reports as taken: its counter instances summed over the physical
// parts of the chosen LUID.
pub(crate) fn adapter_used(samples: &[(String, u64)], luid: [u8; 8]) -> Option<u64> {
    let mut found = false;
    let mut sum = 0u64;
    for (name, bytes) in samples {
        if parse_adapter_instance(name) == Some(luid) {
            found = true;
            sum = sum.saturating_add(*bytes);
        }
    }
    found.then_some(sum)
}

// Makes the per-process figures believable. A driver can report a process an absurd amount
// (one program showed 265 GB on a 16 GB card: reserved address space, not memory), so a
// process above the card's total is dropped. The adapter's own figure is the truth for "used"
// (capped at the total); per-process figures that add up to more than it (shared allocations
// are counted in every process that maps them) are scaled down so the list never claims more
// than is taken. Without the adapter's figure the plausible per-process sum stands in.
// Returns the used bytes and the figures to name.
pub(crate) fn reconcile_usage(per_pid: Vec<(u32, u64)>, adapter_used: Option<u64>, total: u64) -> (u64, Vec<(u32, u64)>) {
    let plausible: Vec<(u32, u64)> = per_pid.into_iter().filter(|(_, b)| *b <= total).collect();
    let sum = plausible.iter().fold(0u64, |s, (_, b)| s.saturating_add(*b));
    let used = adapter_used.unwrap_or(sum).min(total);
    if sum <= used {
        return (used, plausible);
    }
    let scaled = plausible
        .into_iter()
        .map(|(pid, b)| (pid, (u128::from(b) * u128::from(used) / u128::from(sum)) as u64))
        .collect();
    (used, scaled)
}

// The (pid, bytes) pairs of one adapter out of all counter instances; a pid with several
// instances on that adapter is summed. Instances of other adapters or with a name that does not
// parse are left out.
pub(crate) fn usage_for_adapter(samples: &[(String, u64)], luid: [u8; 8]) -> Vec<(u32, u64)> {
    let mut by_pid: Vec<(u32, u64)> = Vec::new();
    for (name, bytes) in samples {
        let Some((pid, instance_luid)) = parse_instance(name) else { continue };
        if instance_luid != luid {
            continue;
        }
        match by_pid.iter_mut().find(|(p, _)| *p == pid) {
            Some((_, sum)) => *sum = sum.saturating_add(*bytes),
            None => by_pid.push((pid, *bytes)),
        }
    }
    by_pid
}

// Groups the usage by program name (a browser's many processes count as one), sorts the
// largest first and keeps `limit`; the rest, and every entry whose program is unknown (empty
// name), is summed as "other". Equal sizes sort by name so the list does not jump around.
pub(crate) fn top_with_other(entries: Vec<(String, u64)>, limit: usize) -> (Vec<ProcessUse>, u64) {
    let mut grouped: Vec<ProcessUse> = Vec::new();
    let mut other = 0u64;
    for (name, bytes) in entries {
        if name.is_empty() {
            other = other.saturating_add(bytes);
        } else if let Some(entry) = grouped.iter_mut().find(|e| e.name == name) {
            entry.bytes = entry.bytes.saturating_add(bytes);
        } else {
            grouped.push(ProcessUse { name, bytes });
        }
    }
    grouped.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    for rest in grouped.split_off(limit.min(grouped.len())) {
        other = other.saturating_add(rest.bytes);
    }
    (grouped, other)
}

#[cfg(windows)]
pub(crate) mod counters {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "pdh")]
    unsafe extern "system" {
        fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut isize) -> u32;
        fn PdhAddEnglishCounterW(query: isize, path: *const u16, user: usize, counter: *mut isize) -> u32;
        fn PdhCollectQueryData(query: isize) -> u32;
        fn PdhGetFormattedCounterArrayW(
            counter: isize,
            format: u32,
            size: *mut u32,
            count: *mut u32,
            buffer: *mut c_void,
        ) -> u32;
        fn PdhCloseQuery(query: isize) -> u32;
    }

    const PDH_FMT_LARGE: u32 = 0x400;
    const PDH_MORE_DATA: u32 = 0x8000_07D2;
    const PDH_OK: u32 = 0;

    // PDH_FMT_COUNTERVALUE_ITEM_W on 64-bit: the instance name, then the value's status, four
    // bytes of padding and the 64-bit value.
    #[repr(C)]
    struct Item {
        name: *const u16,
        status: u32,
        value: i64,
    }

    // PDH_CSTATUS_VALID_DATA and PDH_CSTATUS_NEW_DATA: both carry a usable value.
    fn item_status_ok(status: u32) -> bool {
        status == 0 || status == 1
    }

    // Whether `count` items fit into the `bytes` PDH reported it wrote, so the slice read below
    // can never run past the buffer.
    pub(crate) fn items_fit(count: u32, bytes: usize) -> bool {
        (count as usize).checked_mul(std::mem::size_of::<Item>()).is_some_and(|need| need <= bytes)
    }

    struct Query(isize);

    impl Drop for Query {
        fn drop(&mut self) {
            // SAFETY: the handle came from PdhOpenQueryW and is closed once.
            unsafe { PdhCloseQuery(self.0) };
        }
    }

    // Every instance of "GPU Process Memory\Dedicated Usage": (instance name, bytes). None when
    // the counter set does not exist (older Windows, the counters switched off) or a call fails.
    pub(super) fn dedicated_usage() -> Option<Vec<(String, u64)>> {
        instances("\\GPU Process Memory(*)\\Dedicated Usage")
    }

    // Every instance of "GPU Adapter Memory\Dedicated Usage": (adapter instance name, bytes).
    pub(super) fn adapter_dedicated_usage() -> Option<Vec<(String, u64)>> {
        instances("\\GPU Adapter Memory(*)\\Dedicated Usage")
    }

    // Every instance of a wildcard counter that reports a current value: (instance name, value).
    pub(crate) fn instances(counter_path: &str) -> Option<Vec<(String, u64)>> {
        let path: Vec<u16> = std::ffi::OsStr::new(counter_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut handle = 0isize;
        // SAFETY: a null source selects the live counters; the handle is written to the local.
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut handle) } != PDH_OK {
            return None;
        }
        let query = Query(handle);
        let mut counter = 0isize;
        // SAFETY: the path is nul-terminated and outlives the call.
        if unsafe { PdhAddEnglishCounterW(query.0, path.as_ptr(), 0, &mut counter) } != PDH_OK {
            return None;
        }
        // SAFETY: the query is open. The counter reports a current value, one collection is enough.
        if unsafe { PdhCollectQueryData(query.0) } != PDH_OK {
            return None;
        }
        let (mut size, mut count) = (0u32, 0u32);
        // SAFETY: a null buffer asks for the size the array needs.
        let first =
            unsafe { PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, std::ptr::null_mut()) };
        if first != PDH_MORE_DATA || size == 0 {
            return None;
        }
        // u64 words keep the buffer aligned for the item structs written into it.
        let mut words = vec![0u64; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is at least `size` bytes and aligned for Item.
        let second = unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, words.as_mut_ptr().cast())
        };
        if second != PDH_OK || !items_fit(count, (size as usize).min(words.len() * 8)) {
            return None;
        }
        let items = words.as_ptr().cast::<Item>();
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            // SAFETY: PDH wrote `count` items at the start of the buffer; each name points into
            // the same buffer and is nul-terminated.
            let item = unsafe { &*items.add(i) };
            if item.name.is_null() || !item_status_ok(item.status) || item.value < 0 {
                continue;
            }
            let mut len = 0;
            // SAFETY: the name is nul-terminated inside the buffer, which is still alive.
            while unsafe { *item.name.add(len) } != 0 {
                len += 1;
            }
            // SAFETY: `len` units were just read from the same allocation.
            let name = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(item.name, len) });
            out.push((name, item.value as u64));
        }
        Some(out)
    }

    // The program's name for a process id: the executable's file stem, or empty when the process
    // is gone or may not be opened. The app itself (and its graphics worker, which is the same
    // executable) carries the product name.
    pub(super) fn process_name(pid: u32, own_exe_stem: &str) -> String {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: the handle is closed below; the buffer is valid for `len` units.
        unsafe {
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return String::new();
            };
            let mut buf = vec![0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
            let _ = CloseHandle(process);
            if !ok {
                return String::new();
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            let stem = std::path::Path::new(&path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if stem.eq_ignore_ascii_case(own_exe_stem) {
                crate::brand::DISPLAY_NAME.to_string()
            } else {
                stem
            }
        }
    }
}

struct HostAdapter {
    name: String,
    dedicated_bytes: u64,
    luid: [u8; 8],
}

// The card a model would run on: hardware only, largest memory first. Asking with a model size
// of 0 still leaves out a card without room for the engine's fixed memory reserve.
#[cfg(feature = "whisper")]
fn host_adapter() -> Option<HostAdapter> {
    let all = crate::whisper_gpu::adapters().ok()?;
    let best = crate::whisper_gpu::rank_adapters(&all, 0).into_iter().next()?;
    Some(HostAdapter { name: best.name, dedicated_bytes: best.dedicated_bytes, luid: best.luid })
}

#[cfg(not(feature = "whisper"))]
fn host_adapter() -> Option<HostAdapter> {
    None
}

pub(crate) fn model_needs() -> HashMap<String, u64> {
    crate::whisper::WHISPER_MODELS
        .iter()
        .map(|m| (m.id.to_string(), crate::whisper::required_bytes(m.asset.bytes).min(u128::from(u64::MAX)) as u64))
        .collect()
}

// The built-in models' needs plus those of the custom models registered right now.
pub(crate) fn all_model_needs() -> HashMap<String, u64> {
    let mut needs = model_needs();
    for m in crate::whisper_custom::registered() {
        needs.insert(m.id.to_string(), crate::whisper::required_bytes(m.asset.bytes).min(u128::from(u64::MAX)) as u64);
    }
    needs
}

fn take_snapshot() -> GpuSnapshot {
    let mut snapshot = GpuSnapshot {
        model_bytes: all_model_needs(),
        loaded_model: crate::whisper::loaded_model_now(),
        ..GpuSnapshot::default()
    };
    let Some(adapter) = host_adapter() else { return snapshot };
    let adapter_total = adapter.dedicated_bytes;
    snapshot.total_bytes = Some(adapter_total);
    snapshot.adapter = Some(adapter.name.clone());
    #[cfg(windows)]
    if let Some(samples) = counters::dedicated_usage() {
        let per_pid = usage_for_adapter(&samples, adapter.luid);
        let own = std::env::current_exe()
            .ok()
            .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let reported = counters::adapter_dedicated_usage().and_then(|s| adapter_used(&s, adapter.luid));
        let (used, per_pid) = reconcile_usage(per_pid, reported, adapter_total);
        snapshot.used_bytes = Some(used);
        let named = per_pid
            .into_iter()
            .map(|(pid, bytes)| (counters::process_name(pid, &own), bytes))
            .collect();
        let (top, other) = top_with_other(named, TOP_PROCESSES);
        snapshot.top = Some(top);
        snapshot.other_bytes = Some(other);
    }
    snapshot
}

// The graphics card's memory picture for the models window. Never fails: a missing value is
// absent from the answer.
#[tauri::command(async)]
pub(crate) fn whisper_gpu_snapshot(state: State<'_, Db>) -> GpuSnapshot {
    crate::whisper_custom::sync_from_settings(&lock(&state).settings);
    take_snapshot()
}

// Used by the host check in the tests: the same read without the command wrapper.
#[cfg(test)]
pub(crate) fn snapshot_for_tests() -> GpuSnapshot {
    take_snapshot()
}
