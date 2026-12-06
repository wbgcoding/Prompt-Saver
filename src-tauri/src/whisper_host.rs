use crate::whisper_vram::{top_with_other, ProcessUse, TOP_PROCESSES};
use crate::{lock, Db};
use serde::Serialize;
use std::collections::HashMap;
use tauri::State;

// ---------------------------------------------------------------------------
// Processor and main memory snapshot for the speech models window, the counterpart of the
// graphics memory picture for people who run the models on the processor: the processor's name
// and current load, how much memory is taken and by which programs, and what each model needs
// there. The window asks when it opens and every couple of seconds while it stays open. Every
// query can fail; a failure leaves that field out of the answer and never becomes an error.
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
pub(crate) struct HostSnapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cpu_name: Option<String>,
    // Share of the processor's time that was not idle since the last reading, 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) cpu_load_pct: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ram_total_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ram_used_bytes: Option<u64>,
    // The programs holding the most memory (private working set, one entry per program name),
    // largest first, at most TOP_PROCESSES; absent when the counters failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ram_top: Option<Vec<ProcessUse>>,
    // Everything below the list, summed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) ram_other_bytes: Option<u64>,
    // Main memory each model needs while it runs on the processor, by model id.
    pub(crate) model_ram_bytes: HashMap<String, u64>,
    // The model a dictation session holds open right now.
    pub(crate) loaded_model: Option<String>,
}

// The processor's brand string out of the twelve words CPUID leaves 0x8000_0002..4 return, in
// register order: little-endian bytes, ended by the first nul, padding spaces trimmed (some
// vendors right-align the text).
pub(crate) fn brand_from_words(words: &[u32; 12]) -> Option<String> {
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).take_while(|b| *b != 0).collect();
    let text = String::from_utf8_lossy(&bytes);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn cpu_name() -> Option<String> {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::__cpuid;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::__cpuid;
    // CPUID exists on every x86 processor this app runs on (Windows 10 and later).
    if __cpuid(0x8000_0000).eax < 0x8000_0004 {
        return None;
    }
    let mut words = [0u32; 12];
    for (i, leaf) in (0x8000_0002u32..=0x8000_0004).enumerate() {
        let r = __cpuid(leaf);
        words[i * 4..i * 4 + 4].copy_from_slice(&[r.eax, r.ebx, r.ecx, r.edx]);
    }
    brand_from_words(&words)
}

#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn cpu_name() -> Option<String> {
    None
}

// Cumulative processor times in 100 ns units: idle, kernel (which includes idle) and user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CpuTimes {
    pub(crate) idle: u64,
    pub(crate) kernel: u64,
    pub(crate) user: u64,
}

// Load between two readings: the busy share of the time that passed, rounded, at most 100. None
// when no time passed or the counters went backwards.
pub(crate) fn cpu_load_pct(before: CpuTimes, after: CpuTimes) -> Option<u32> {
    let total = (after.kernel.checked_sub(before.kernel)?).checked_add(after.user.checked_sub(before.user)?)?;
    let idle = after.idle.checked_sub(before.idle)?;
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    Some(((u128::from(busy) * 100 + u128::from(total) / 2) / u128::from(total)).min(100) as u32)
}

// A "Process" counter instance is the program's file stem, with `#n` appended for the second and
// later process of the same name. The totals and the idle pseudo process are not programs.
pub(crate) fn program_of_instance(instance: &str) -> Option<&str> {
    let base = match instance.rsplit_once('#') {
        Some((head, tail)) if !head.is_empty() && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) => head,
        _ => instance,
    };
    if base.is_empty() || base.eq_ignore_ascii_case("_Total") || base.eq_ignore_ascii_case("Idle") {
        None
    } else {
        Some(base)
    }
}

// The counter instances as (program name, bytes); this app's own executable carries the product
// name, the same as in the graphics memory list.
pub(crate) fn programs_from_instances(samples: &[(String, u64)], own_exe_stem: &str) -> Vec<(String, u64)> {
    samples
        .iter()
        .filter_map(|(instance, bytes)| {
            let name = program_of_instance(instance)?;
            let name = if name.eq_ignore_ascii_case(own_exe_stem) { crate::brand::DISPLAY_NAME } else { name };
            Some((name.to_string(), *bytes))
        })
        .collect()
}

fn all_model_ram() -> HashMap<String, u64> {
    let mut needs: HashMap<String, u64> = crate::whisper::WHISPER_MODELS
        .iter()
        .map(|m| (m.id.to_string(), crate::whisper::ram_need_bytes(m.asset.bytes)))
        .collect();
    for m in crate::whisper_custom::registered() {
        needs.insert(m.id.to_string(), crate::whisper::ram_need_bytes(m.asset.bytes));
    }
    needs
}

#[cfg(windows)]
mod sys {
    use super::CpuTimes;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetSystemTimes;

    // (total, used) physical memory in bytes.
    pub(super) fn memory() -> Option<(u64, u64)> {
        let mut status = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: the struct is sized and lives for the call.
        unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
        Some((status.ullTotalPhys, status.ullTotalPhys.saturating_sub(status.ullAvailPhys)))
    }

    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    pub(super) fn times() -> Option<CpuTimes> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: three valid out pointers that live for the call.
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        Some(CpuTimes { idle: ticks(idle), kernel: ticks(kernel), user: ticks(user) })
    }
}

#[cfg(windows)]
fn load_now() -> Option<u32> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    // The reading the last call ended with: the next call measures against it, so a window that
    // polls every couple of seconds never waits. An old reading (the window was closed for a
    // while) would average over the whole gap, so then a short measurement is taken instead.
    static LAST: Mutex<Option<(Instant, CpuTimes)>> = Mutex::new(None);
    const FRESH: Duration = Duration::from_secs(10);
    let first = sys::times()?;
    let previous = LAST.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|(at, _)| at.elapsed() < FRESH);
    let (before, after) = match previous {
        Some((_, before)) => (before, first),
        None => {
            std::thread::sleep(Duration::from_millis(200));
            (first, sys::times()?)
        }
    };
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), after));
    cpu_load_pct(before, after)
}

fn take_snapshot() -> HostSnapshot {
    let mut snapshot = HostSnapshot {
        cpu_name: cpu_name(),
        model_ram_bytes: all_model_ram(),
        loaded_model: crate::whisper::WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        ..HostSnapshot::default()
    };
    #[cfg(windows)]
    {
        snapshot.cpu_load_pct = load_now();
        if let Some((total, used)) = sys::memory() {
            snapshot.ram_total_bytes = Some(total);
            snapshot.ram_used_bytes = Some(used);
        }
        if let Some(samples) = crate::whisper_vram::counters::instances("\\Process(*)\\Working Set - Private") {
            let own = std::env::current_exe()
                .ok()
                .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                .unwrap_or_default();
            let (top, other) = top_with_other(programs_from_instances(&samples, &own), TOP_PROCESSES);
            snapshot.ram_top = Some(top);
            snapshot.ram_other_bytes = Some(other);
        }
    }
    snapshot
}

// The processor and memory picture for the models window. Never fails: a missing value is
// absent from the answer.
#[tauri::command(async)]
pub(crate) fn whisper_host_snapshot(state: State<'_, Db>) -> HostSnapshot {
    crate::whisper_custom::sync_from_settings(&lock(&state).settings);
    take_snapshot()
}

// Used by the host check in the tests: the same read without the command wrapper.
#[cfg(test)]
pub(crate) fn snapshot_for_tests() -> HostSnapshot {
    take_snapshot()
}
