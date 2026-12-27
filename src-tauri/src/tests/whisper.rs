use super::*;
use crate::whisper_cmds::*;
use crate::whisper_queue::{grant_whisper_download_consent, nothing_to_fetch};
use std::cell::Cell;
use std::io::{Cursor, Read};

// ---- helpers: no network anywhere in this file ----

fn data(len: usize, seed: u8) -> Vec<u8> {
    (0..len).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

// An asset whose pinned size and hash describe `body`, so a fake transfer of `body` verifies.
fn asset_for(file: &'static str, body: &[u8]) -> WhisperAsset {
    let hash: &'static str = Box::leak(hex_lower(&sha256(body)).into_boxed_str());
    WhisperAsset { file, url: "https://example.invalid/model.bin", bytes: body.len() as u64, sha256: hash }
}

fn serve(body: Vec<u8>) -> impl Fn(&str) -> Result<WhisperBody, String> {
    move |_| Ok((Box::new(Cursor::new(body.clone())) as Box<dyn Read>, Some(body.len() as u64)))
}

fn parts_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    names.sort();
    names
}

fn profile(physical: u32, ram_gb: u32, avx2: bool) -> SystemProfile {
    SystemProfile { physical_cores: physical, logical_cores: physical * 2, ram_gb, avx2 }
}

// ---- recommendation ----

#[test]
fn recommendation_table_covers_every_boundary() {
    let cases = [
        // (physical cores, GB, avx2, expected)
        (16, 64, true, WHISPER_SMALL),
        (8, 16, true, WHISPER_SMALL),
        (8, 15, true, WHISPER_SMALL),
        (7, 16, true, WHISPER_SMALL),
        (7, 64, true, WHISPER_SMALL),
        (8, 8, true, WHISPER_SMALL),
        (6, 16, true, WHISPER_SMALL),
        (4, 8, true, WHISPER_SMALL),
        (4, 7, true, WHISPER_BASE),
        (3, 16, true, WHISPER_BASE),
        (3, 64, true, WHISPER_BASE),
        (2, 4, true, WHISPER_BASE),
        (1, 2, true, WHISPER_BASE),
        (16, 64, false, WHISPER_BASE),
        (4, 8, false, WHISPER_BASE),
        (0, 0, true, WHISPER_BASE),
    ];
    for (cores, ram, avx2, want) in cases {
        assert_eq!(recommend(&profile(cores, ram, avx2), None), want, "{cores} cores, {ram} GB, avx2 {avx2}");
    }
}

fn card(gb: f64, software: bool) -> Option<GpuFit> {
    Some(GpuFit { dedicated_bytes: (gb * 1024.0 * 1024.0 * 1024.0) as u64, software, large_failed: false })
}

fn fit(dedicated_bytes: u64) -> GpuFit {
    GpuFit { dedicated_bytes, software: false, large_failed: false }
}

fn need_of(id: &str) -> u64 {
    required_bytes(whisper_model(id).unwrap().asset.bytes) as u64
}

#[test]
fn a_strong_graphics_card_recommends_the_compact_large_model() {
    // Even a weak processor: the card does the work.
    for (cores, ram) in [(2, 4), (4, 8), (16, 64)] {
        assert_eq!(recommend(&profile(cores, ram, true), card(16.0, false)), WHISPER_LARGE_Q5, "{cores} cores, {ram} GB");
    }
}

#[test]
fn a_card_with_room_for_turbo_only_keeps_the_turbo_pick() {
    // Between the two needs: the pick of before this change stays.
    let p = profile(8, 16, true);
    assert!(need_of(WHISPER_TURBO) < need_of(WHISPER_LARGE_Q5));
    assert_eq!(recommend(&p, Some(fit(need_of(WHISPER_LARGE_Q5) - 1))), WHISPER_TURBO);
    assert_eq!(recommend(&p, Some(fit(need_of(WHISPER_TURBO)))), WHISPER_TURBO);
}

#[test]
fn the_card_must_hold_the_large_model_plus_its_reserve() {
    let need = need_of(WHISPER_LARGE_Q5);
    let p = profile(8, 16, true);
    assert_eq!(recommend(&p, Some(fit(need))), WHISPER_LARGE_Q5);
    assert_eq!(recommend(&p, Some(fit(need - 1))), WHISPER_TURBO);
}

#[test]
fn a_large_model_that_failed_on_the_card_falls_back_to_turbo() {
    let failed = GpuFit { large_failed: true, ..fit(16 << 30) };
    assert_eq!(recommend(&profile(8, 16, true), Some(failed)), WHISPER_TURBO);
}

#[test]
fn a_software_card_is_never_counted_for_the_large_model() {
    let software = GpuFit { software: true, ..fit(16 << 30) };
    assert_eq!(recommend(&profile(8, 16, true), Some(software)), WHISPER_SMALL);
}

#[test]
fn a_small_or_software_card_leaves_the_processor_rule() {
    for gpu in [card(1.0, false), card(0.0, false), card(16.0, true), None] {
        assert_eq!(recommend(&profile(8, 16, true), gpu), WHISPER_SMALL, "{gpu:?}");
        assert_eq!(recommend(&profile(2, 4, true), gpu), WHISPER_BASE, "{gpu:?}");
    }
}

#[test]
fn the_card_must_hold_the_turbo_model_plus_its_reserve() {
    let need = need_of(WHISPER_TURBO);
    let p = profile(8, 16, true);
    assert_eq!(recommend(&p, Some(fit(need))), WHISPER_TURBO);
    assert_eq!(recommend(&p, Some(fit(need - 1))), WHISPER_SMALL);
}

#[test]
fn a_card_does_not_make_a_processor_without_avx2_run() {
    assert_eq!(recommend(&profile(16, 64, false), card(16.0, false)), WHISPER_BASE);
}

#[test]
fn the_catalog_recommends_with_the_card() {
    let with = build_catalog(None, profile(4, 8, true), card(16.0, false), &[]);
    assert_eq!(with.recommended, WHISPER_LARGE_Q5);
    let without = build_catalog(None, profile(4, 8, true), None, &[]);
    assert_eq!(without.recommended, WHISPER_SMALL);
}

#[cfg(feature = "whisper")]
#[test]
fn the_card_is_not_counted_when_the_setting_is_off() {
    let off = std::collections::HashMap::from([("whisperGpu".to_string(), false)]);
    assert_eq!(gpu_fit_for_recommendation(&off), None);
}

#[test]
fn the_slowest_model_is_never_recommended_on_the_processor() {
    for cores in [0, 4, 8, 20, 64] {
        for ram in [0, 8, 16, 128] {
            for avx2 in [false, true] {
                assert_ne!(recommend(&profile(cores, ram, avx2), None), WHISPER_TURBO);
            }
        }
    }
}

#[test]
fn every_recommendation_is_a_catalog_model() {
    for cores in [0, 1, 4, 8, 32] {
        for ram in [0, 8, 16, 128] {
            for avx2 in [false, true] {
                assert!(whisper_model(recommend(&profile(cores, ram, avx2), None)).is_some());
            }
        }
    }
}

#[test]
fn memory_rounds_to_the_nearest_whole_gb() {
    let gb = 1u64 << 30;
    assert_eq!(ram_gb_from_bytes(0), 0);
    assert_eq!(ram_gb_from_bytes(8 * gb), 8);
    // A 16 GB PC reports a little less than 16 GB; a 7.4 GB one stays below the 8 GB line.
    assert_eq!(ram_gb_from_bytes(16 * gb - 300 * 1024 * 1024), 16);
    assert_eq!(ram_gb_from_bytes(8 * gb - 200 * 1024 * 1024), 8);
    assert_eq!(ram_gb_from_bytes(7 * gb + gb / 4), 7);
    assert_eq!(ram_gb_from_bytes(u64::MAX), u32::MAX);
}

// One RelationProcessorCore record: header, flags, efficiency class, reserved bytes, group
// count and the affinity masks (mask, group, three reserved words each).
fn core_record(relation: u32, masks: &[u64]) -> Vec<u8> {
    let word = std::mem::size_of::<usize>();
    let mut rec = Vec::new();
    rec.extend_from_slice(&relation.to_le_bytes());
    rec.extend_from_slice(&[0u8; 4]);
    rec.extend_from_slice(&[0u8; 22]);
    rec.extend_from_slice(&(masks.len() as u16).to_le_bytes());
    // Pad up to the first mask (offset 32).
    rec.resize(32, 0);
    for m in masks {
        rec.extend_from_slice(&m.to_le_bytes()[..word]);
        rec.extend_from_slice(&[0u8; 8]);
    }
    let size = rec.len() as u32;
    rec[4..8].copy_from_slice(&size.to_le_bytes());
    rec
}

#[test]
fn core_records_count_physical_cores_and_logical_processors() {
    let mut buf = Vec::new();
    buf.extend(core_record(0, &[0b11]));
    buf.extend(core_record(0, &[0b1100]));
    // A cache record in the middle is skipped.
    buf.extend(core_record(2, &[0xFF]));
    buf.extend(core_record(0, &[0b1_0000]));
    assert_eq!(count_cores(&buf), (3, 5));
}

#[test]
fn core_records_with_no_smt_or_garbage_never_panic() {
    assert_eq!(count_cores(&[]), (0, 0));
    assert_eq!(count_cores(&[1, 2, 3]), (0, 0));
    let one = core_record(0, &[1]);
    assert_eq!(count_cores(&one), (1, 1));
    // A truncated record, and one whose size field lies, stop the walk.
    assert_eq!(count_cores(&one[..20]), (0, 0));
    let mut bad = one.clone();
    bad[4..8].copy_from_slice(&9999u32.to_le_bytes());
    assert_eq!(count_cores(&bad), (0, 0));
    let mut zero = one.clone();
    zero[4..8].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(count_cores(&zero), (0, 0));
}

#[test]
fn this_pc_reports_a_sane_profile() {
    let p = system_profile();
    assert!(p.physical_cores >= 1);
    assert!(p.logical_cores >= p.physical_cores);
    #[cfg(windows)]
    assert!(p.ram_gb >= 1);
}

// ---- catalog ----

#[test]
fn catalog_entries_are_pinned_and_distinct() {
    let mut ids = std::collections::HashSet::new();
    let mut files = std::collections::HashSet::new();
    for m in WHISPER_MODELS.iter() {
        assert!(ids.insert(m.id), "duplicate id {}", m.id);
        assert!(files.insert(m.asset.file), "duplicate file {}", m.asset.file);
        assert!(m.asset.url.starts_with("https://huggingface.co/"), "{}", m.asset.url);
        assert!(m.asset.url.ends_with(m.asset.file));
        assert_eq!(m.asset.sha256.len(), 64);
        assert!(hex_decode(m.asset.sha256).is_some());
        assert!(m.asset.bytes > 1_000_000);
        assert!(m.label_key.starts_with("whisperModel") && m.quality_key.starts_with("whisperQuality"));
        // Nothing may name a path: a file name is one plain component.
        assert!(!m.asset.file.contains(['/', '\\', ':']));
    }
    assert_eq!(WHISPER_VAD.sha256.len(), 64);
    assert!(WHISPER_VAD.url.starts_with("https://huggingface.co/"));
    assert!(!files.contains(WHISPER_VAD.file));
    assert!(whisper_model("tiny").is_none());
    assert!(whisper_model("../base").is_none());
    assert!(whisper_model("").is_none());
    assert_eq!(whisper_model("small").map(|m| m.asset.file), Some("ggml-small-q5_1.bin"));
}

#[test]
fn model_dir_is_the_whisper_folder_in_the_app_folder() {
    let dir = whisper_dir().expect("a local app folder in the test sandbox");
    assert_eq!(dir.file_name().and_then(|n| n.to_str()), Some("whisper"));
    assert_eq!(dir.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()), Some(brand::DATA_FOLDER));
}

#[test]
fn catalog_marks_only_complete_files_as_downloaded() {
    let dir = scratch_dir("whisper", "catalog");
    let base = whisper_model(WHISPER_BASE).unwrap();
    let small = whisper_model(WHISPER_SMALL).unwrap();
    // A file of the wrong size is not a model; a part file never counts.
    fs::write(dir.join(small.asset.file), b"short").unwrap();
    fs::write(dir.join(format!("{}.part", base.asset.file)), b"x").unwrap();
    let cat = build_catalog(Some(&dir), profile(8, 16, true), None, &[]);
    assert!(cat.models.iter().all(|m| !m.downloaded));
    assert_eq!(cat.recommended, WHISPER_SMALL);
    assert_eq!(cat.profile, profile(8, 16, true));
    assert!(!cat.vad_downloaded);
    assert!(!any_model_downloaded(&dir));
    // A sparse file of exactly the pinned size does.
    let f = fs::File::create(dir.join(base.asset.file)).unwrap();
    f.set_len(base.asset.bytes).unwrap();
    drop(f);
    let cat = build_catalog(Some(&dir), profile(2, 4, true), None, &[]);
    let flags: Vec<(&str, bool)> = cat.models.iter().map(|m| (m.id, m.downloaded)).collect();
    assert_eq!(flags.iter().filter(|f| f.1).collect::<Vec<_>>(), vec![&(WHISPER_BASE, true)]);
    assert_eq!(flags.len(), WHISPER_MODELS.len());
    assert!(any_model_downloaded(&dir));
    let none = build_catalog(None, profile(2, 4, true), None, &[]);
    assert!(none.models.iter().all(|m| !m.downloaded) && !none.vad_downloaded);
    let _ = fs::remove_dir_all(&dir);
}

// ---- consent ----

#[test]
fn download_needs_a_fresh_consent_for_that_model() {
    let slot: Mutex<Option<(Vec<String>, u64)>> = Mutex::new(None);
    let ids = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let grant = |names: &[&str], at: u64| *slot.lock().unwrap() = Some((ids(names), at));
    // No dialog accepted: refused.
    assert!(!take_whisper_consent(&slot, &ids(&["small"]), 1_000));
    // Accepted, used once.
    grant(&["small"], 1_000);
    assert!(take_whisper_consent(&slot, &ids(&["small"]), 1_500));
    assert!(!take_whisper_consent(&slot, &ids(&["small"]), 1_501));
    // Accepted for another model: refused, and the consent is spent.
    grant(&["base"], 1_000);
    assert!(!take_whisper_consent(&slot, &ids(&["small"]), 1_100));
    assert!(!take_whisper_consent(&slot, &ids(&["base"]), 1_100));
    // Too old, and from the future (clock moved back).
    grant(&["small"], 1_000);
    assert!(!take_whisper_consent(&slot, &ids(&["small"]), 1_000 + 120_001));
    grant(&["small"], 1_000);
    assert!(take_whisper_consent(&slot, &ids(&["small"]), 1_000 + 120_000));
    grant(&["small"], 5_000);
    assert!(!take_whisper_consent(&slot, &ids(&["small"]), 4_000));
}

#[test]
fn one_consent_covers_a_whole_list_but_nothing_outside_it() {
    let slot: Mutex<Option<(Vec<String>, u64)>> = Mutex::new(None);
    let ids = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    // A part of the granted list is fine.
    *slot.lock().unwrap() = Some((ids(&["base", "small", "turbo"]), 1_000));
    assert!(take_whisper_consent(&slot, &ids(&["base", "turbo"]), 1_001));
    // One model beyond it refuses the whole request.
    *slot.lock().unwrap() = Some((ids(&["base", "small"]), 1_000));
    assert!(!take_whisper_consent(&slot, &ids(&["base", "turbo"]), 1_001));
    // An empty request never counts as consented.
    *slot.lock().unwrap() = Some((ids(&["base"]), 1_000));
    assert!(!take_whisper_consent(&slot, &[], 1_001));
}

#[test]
fn granting_consent_for_an_unknown_model_is_refused() {
    let one = |id: &str| grant_whisper_download_consent(None, Some(id.to_string()));
    assert_eq!(one("tiny"), Err(WHISPER_ERR_UNKNOWN.to_string()));
    assert_eq!(one("../../x"), Err(WHISPER_ERR_UNKNOWN.to_string()));
    // One bad id in a list refuses the list and records nothing; so does an empty one.
    assert_eq!(
        grant_whisper_download_consent(Some(vec!["base".into(), "tiny".into()]), None),
        Err(WHISPER_ERR_UNKNOWN.to_string())
    );
    assert_eq!(grant_whisper_download_consent(Some(Vec::new()), None), Err(WHISPER_ERR_UNKNOWN.to_string()));
    assert_eq!(grant_whisper_download_consent(None, None), Err(WHISPER_ERR_UNKNOWN.to_string()));
}

// ---- download core ----

#[test]
fn a_matching_download_is_installed_and_reports_progress() {
    let dir = scratch_dir("whisper", "ok");
    let body = data(1_000_000, 7);
    let asset = asset_for("ok.bin", &body);
    let cancel = AtomicBool::new(false);
    let mut seen: Vec<(u64, u64)> = Vec::new();
    let path = fetch_asset(&asset, &dir, &cancel, &serve(body.clone()), &mut |d, t| seen.push((d, t))).unwrap();
    assert_eq!(fs::read(&path).unwrap(), body);
    assert_eq!(parts_in(&dir), vec!["ok.bin".to_string()]);
    assert_eq!(seen.last().copied(), Some((body.len() as u64, body.len() as u64)));
    assert!(seen.windows(2).all(|w| w[0].0 < w[1].0), "progress only moves forward");
    assert!(seen.iter().all(|&(d, t)| d <= t));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_hash_mismatch_discards_everything() {
    let dir = scratch_dir("whisper", "hash");
    let body = data(300_000, 1);
    let asset = asset_for("bad.bin", &body);
    let mut tampered = body.clone();
    tampered[1234] ^= 0x01;
    let cancel = AtomicBool::new(false);
    let r = fetch_asset(&asset, &dir, &cancel, &serve(tampered), &mut |_, _| {});
    assert_eq!(r, Err(WHISPER_ERR_DAMAGED.to_string()));
    assert!(parts_in(&dir).is_empty(), "no part and no final file: {:?}", parts_in(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_short_body_is_damaged_not_installed() {
    let dir = scratch_dir("whisper", "short");
    let body = data(300_000, 2);
    let asset = asset_for("short.bin", &body);
    let cancel = AtomicBool::new(false);
    let r = fetch_asset(&asset, &dir, &cancel, &serve(body[..299_000].to_vec()), &mut |_, _| {});
    assert_eq!(r, Err(WHISPER_ERR_DAMAGED.to_string()));
    assert!(parts_in(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_body_past_the_pinned_size_aborts_and_leaves_nothing() {
    let dir = scratch_dir("whisper", "over");
    let body = data(300_000, 3);
    let asset = asset_for("over.bin", &body);
    let cancel = AtomicBool::new(false);
    // A server that keeps sending after the pinned size, with no (or a lying) length header.
    let mut longer = body.clone();
    longer.extend(data(500_000, 9));
    let silent = move |_: &str| -> Result<WhisperBody, String> { Ok((Box::new(Cursor::new(longer.clone())), None)) };
    assert_eq!(fetch_asset(&asset, &dir, &cancel, &silent, &mut |_, _| {}), Err(WHISPER_ERR_TOO_LARGE.to_string()));
    assert!(parts_in(&dir).is_empty());
    // An announced length above the pinned size is refused before anything is written.
    let huge = move |_: &str| -> Result<WhisperBody, String> { Ok((Box::new(Cursor::new(Vec::new())), Some(u64::MAX))) };
    assert_eq!(fetch_asset(&asset, &dir, &cancel, &huge, &mut |_, _| {}), Err(WHISPER_ERR_TOO_LARGE.to_string()));
    assert!(parts_in(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

// A body that asks for the download to be cancelled once it has handed out some bytes.
struct CancelsAfter {
    inner: Cursor<Vec<u8>>,
    flag: Arc<AtomicBool>,
    after: usize,
    served: usize,
}
impl Read for CancelsAfter {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.served += n;
        if self.served >= self.after {
            self.flag.store(true, Ordering::SeqCst);
        }
        Ok(n)
    }
}

#[test]
fn a_cancel_in_the_middle_removes_the_part_file() {
    let dir = scratch_dir("whisper", "cancel");
    let body = data(2_000_000, 4);
    let asset = asset_for("cancel.bin", &body);
    let flag = Arc::new(AtomicBool::new(false));
    let f2 = flag.clone();
    let open = move |_: &str| -> Result<WhisperBody, String> {
        Ok((
            Box::new(CancelsAfter { inner: Cursor::new(body.clone()), flag: f2.clone(), after: 600_000, served: 0 }),
            Some(2_000_000),
        ))
    };
    let r = fetch_asset(&asset, &dir, &flag, &open, &mut |_, _| {});
    assert_eq!(r, Err(WHISPER_ERR_CANCELLED.to_string()));
    assert!(parts_in(&dir).is_empty(), "left behind: {:?}", parts_in(&dir));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cancel_requested_before_the_start_never_opens_a_connection() {
    let dir = scratch_dir("whisper", "precancel");
    let asset = asset_for("pre.bin", b"abc");
    let cancel = AtomicBool::new(true);
    let opened = Cell::new(0);
    let open = |_: &str| -> Result<WhisperBody, String> {
        opened.set(opened.get() + 1);
        Err("must not be called".to_string())
    };
    assert_eq!(fetch_asset(&asset, &dir, &cancel, &open, &mut |_, _| {}), Err(WHISPER_ERR_CANCELLED.to_string()));
    assert_eq!(opened.get(), 0);
    assert!(parts_in(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failing_transfer_and_a_stale_part_file_leave_a_clean_folder() {
    let dir = scratch_dir("whisper", "fail");
    let body = data(50_000, 5);
    let asset = asset_for("fail.bin", &body);
    let cancel = AtomicBool::new(false);
    // A leftover from a crashed earlier run is replaced, not appended to.
    fs::write(dir.join("fail.bin.part"), b"stale bytes").unwrap();
    let down = |_: &str| -> Result<WhisperBody, String> { Err("download: connection refused".to_string()) };
    assert_eq!(
        fetch_asset(&asset, &dir, &cancel, &down, &mut |_, _| {}),
        Err("download: connection refused".to_string())
    );
    assert!(parts_in(&dir).is_empty());
    fs::write(dir.join("fail.bin.part"), b"stale bytes").unwrap();
    fetch_asset(&asset, &dir, &cancel, &serve(body.clone()), &mut |_, _| {}).unwrap();
    assert_eq!(fs::read(dir.join("fail.bin")).unwrap(), body);
    assert_eq!(parts_in(&dir), vec!["fail.bin".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_read_error_halfway_discards_the_part_file() {
    struct Breaks(usize);
    impl Read for Breaks {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0 == 0 {
                return Err(std::io::Error::other("connection reset"));
            }
            self.0 -= 1;
            buf[..10].fill(1);
            Ok(10)
        }
    }
    let dir = scratch_dir("whisper", "reset");
    let asset = asset_for("reset.bin", &data(10_000, 6));
    let cancel = AtomicBool::new(false);
    let open = |_: &str| -> Result<WhisperBody, String> { Ok((Box::new(Breaks(3)), None)) };
    let r = fetch_asset(&asset, &dir, &cancel, &open, &mut |_, _| {});
    assert!(r.unwrap_err().starts_with("read:"));
    assert!(parts_in(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plain_http_is_refused_before_any_request() {
    for url in ["http://huggingface.co/x.bin", "ftp://host/x.bin", "file:///C:/x.bin", ""] {
        assert!(matches!(open_https(url), Err(e) if e == WHISPER_ERR_INSECURE), "{url}");
    }
}

#[test]
fn the_voice_file_comes_first_and_only_when_missing() {
    let dir = scratch_dir("whisper", "install");
    let vad_body = data(20_000, 11);
    let model_body = data(400_000, 12);
    let vad = asset_for("vad.bin", &vad_body);
    let model = asset_for("model.bin", &model_body);
    let cancel = AtomicBool::new(false);
    let order: std::cell::RefCell<Vec<usize>> = std::cell::RefCell::new(Vec::new());
    let (vb, mb) = (vad_body.clone(), model_body.clone());
    let open = |_: &str| -> Result<WhisperBody, String> {
        // The two assets share a url here; tell them apart by call order.
        let n = order.borrow().len();
        order.borrow_mut().push(n);
        let body = if n == 0 { vb.clone() } else { mb.clone() };
        Ok((Box::new(Cursor::new(body)), None))
    };
    install_model(&dir, &vad, &model, &cancel, &open, &mut |_, _| {}).unwrap();
    assert_eq!(parts_in(&dir), vec!["model.bin".to_string(), "vad.bin".to_string()]);
    // Both present: nothing is fetched again.
    install_model(&dir, &vad, &model, &cancel, &open, &mut |_, _| {}).unwrap();
    assert_eq!(order.borrow().len(), 2);
    // Only the model gone: only the model is fetched.
    fs::remove_file(dir.join("model.bin")).unwrap();
    let again = |_: &str| -> Result<WhisperBody, String> { Ok((Box::new(Cursor::new(model_body.clone())), None)) };
    install_model(&dir, &vad, &model, &cancel, &again, &mut |_, _| {}).unwrap();
    assert_eq!(parts_in(&dir), vec!["model.bin".to_string(), "vad.bin".to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_voice_file_stops_the_install_before_the_model() {
    let dir = scratch_dir("whisper", "vadbad");
    let vad = asset_for("vad.bin", &data(20_000, 1));
    let model = asset_for("model.bin", &data(40_000, 2));
    let cancel = AtomicBool::new(false);
    let calls = Cell::new(0);
    let open = |_: &str| -> Result<WhisperBody, String> {
        calls.set(calls.get() + 1);
        Ok((Box::new(Cursor::new(data(20_000, 99))), None))
    };
    assert_eq!(
        install_model(&dir, &vad, &model, &cancel, &open, &mut |_, _| {}),
        Err(WHISPER_ERR_DAMAGED.to_string())
    );
    assert_eq!(calls.get(), 1);
    assert!(parts_in(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_one_download_runs_at_a_time() {
    // The claim is process-wide; this is the only test that takes it.
    let first = FlagClaim::take(&WHISPER_DOWNLOAD_RUNNING).expect("free");
    assert!(FlagClaim::take(&WHISPER_DOWNLOAD_RUNNING).is_none());
    assert!(build_catalog(None, profile(4, 8, true), None, &[]).downloading);
    drop(first);
    assert!(FlagClaim::take(&WHISPER_DOWNLOAD_RUNNING).is_some());
}

// ---- delete ----

#[test]
fn a_model_in_use_cannot_be_deleted() {
    let dir = scratch_dir("whisper", "inuse");
    let m = whisper_model(WHISPER_SMALL).unwrap();
    fs::write(dir.join(m.asset.file), b"model bytes").unwrap();
    let active: Mutex<Option<String>> = Mutex::new(Some(WHISPER_SMALL.to_string()));
    assert_eq!(delete_model_in(&dir, m, &active), Err(WHISPER_ERR_IN_USE.to_string()));
    assert!(dir.join(m.asset.file).exists());
    // A session on another model does not block this one.
    *active.lock().unwrap() = Some(WHISPER_BASE.to_string());
    assert_eq!(delete_model_in(&dir, m, &active), Ok(()));
    assert!(!dir.join(m.asset.file).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deleting_removes_the_file_and_a_stale_part_and_tolerates_absence() {
    let dir = scratch_dir("whisper", "delete");
    let m = whisper_model(WHISPER_BASE).unwrap();
    let other = whisper_model(WHISPER_SMALL).unwrap();
    fs::write(dir.join(m.asset.file), b"a").unwrap();
    fs::write(dir.join(format!("{}.part", m.asset.file)), b"b").unwrap();
    fs::write(dir.join(other.asset.file), b"c").unwrap();
    fs::write(dir.join(WHISPER_VAD.file), b"v").unwrap();
    let idle: Mutex<Option<String>> = Mutex::new(None);
    assert_eq!(delete_model_in(&dir, m, &idle), Ok(()));
    assert_eq!(delete_model_in(&dir, m, &idle), Ok(()));
    // The other model and the shared voice file stay.
    let mut left = vec![other.asset.file.to_string(), WHISPER_VAD.file.to_string()];
    left.sort();
    assert_eq!(parts_in(&dir), left);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_model_file_matches_its_pin_only_with_the_right_bytes() {
    let dir = scratch_dir("whisper", "pin");
    // SHA-256 of "abc".
    let asset = WhisperAsset { file: "t.bin", url: "", bytes: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" };
    let path = dir.join(asset.file);
    assert!(!file_matches_pin(&path, &asset), "a missing file matches");
    fs::write(&path, b"abc").unwrap();
    assert!(file_matches_pin(&path, &asset));
    fs::write(&path, b"abd").unwrap();
    assert!(!file_matches_pin(&path, &asset), "same size, other bytes");
    fs::write(&path, b"abcd").unwrap();
    assert!(!file_matches_pin(&path, &asset), "other size");
    let _ = fs::remove_dir_all(&dir);
}

const ABC_PIN: WhisperAsset = WhisperAsset { file: "t.bin", url: "", bytes: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" };

#[test]
fn a_verified_file_is_hashed_once_and_again_after_a_change() {
    let dir = scratch_dir("whisper", "pin-once");
    let path = dir.join(ABC_PIN.file);
    assert!(!verified_against_pin(&path, &ABC_PIN), "a missing file passes");
    fs::write(&path, b"abc").unwrap();
    assert!(verified_against_pin(&path, &ABC_PIN));
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    // Same size and modified time with other bytes: the cached verdict is reused, proof that the
    // second call did not read the file again.
    fs::write(&path, b"abd").unwrap();
    fs::File::options().write(true).open(&path).unwrap().set_modified(stamp).unwrap();
    assert!(verified_against_pin(&path, &ABC_PIN), "the hash was computed again");
    // A new modified time or size is hashed again and the wrong bytes are refused.
    fs::File::options().write(true).open(&path).unwrap().set_modified(stamp + std::time::Duration::from_secs(5)).unwrap();
    assert!(!verified_against_pin(&path, &ABC_PIN), "an edited file passed");
    fs::write(&path, b"abcd").unwrap();
    assert!(!verified_against_pin(&path, &ABC_PIN), "a longer file passed");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_finished_download_counts_as_verified_and_is_not_hashed_again() {
    let dir = scratch_dir("whisper", "download-seeds-pin");
    let body = data(300_000, 11);
    let asset = asset_for("seeded.bin", &body);
    let cancel = AtomicBool::new(false);
    let path = fetch_asset(&asset, &dir, &cancel, &serve(body.clone()), &mut |_, _| {}).unwrap();
    // Other bytes under the same size and modified time are still answered from the cache, proof
    // that the check after the download did not read the file.
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    let mut other = body.clone();
    other[0] ^= 1;
    fs::write(&path, &other).unwrap();
    fs::File::options().write(true).open(&path).unwrap().set_modified(stamp).unwrap();
    assert!(verified_against_pin(&path, &asset), "the download was hashed a second time");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_engine_files_are_refused_and_removed_when_they_miss_their_pin() {
    let dir = scratch_dir("whisper", "engine-files");
    let m = whisper_model(WHISPER_BASE).unwrap();
    // No model file at all.
    assert_eq!(verify_engine_files(&dir, m), Err(VOICE_ERR_MODEL_DAMAGED.to_string()));
    // A model of the wrong content is refused and removed so it can be downloaded again.
    fs::write(dir.join(m.asset.file), b"not the model").unwrap();
    assert_eq!(verify_engine_files(&dir, m), Err(VOICE_ERR_MODEL_DAMAGED.to_string()));
    assert!(!dir.join(m.asset.file).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_voice_file_is_removed_without_refusing_the_model() {
    let dir = scratch_dir("whisper", "engine-vad");
    let m = whisper_model(WHISPER_BASE).unwrap();
    let model = dir.join(m.asset.file);
    let vad = dir.join(WHISPER_VAD.file);
    fs::write(&model, b"trusted by its stamp").unwrap();
    // The pinned size with other bytes.
    fs::write(&vad, vec![0u8; WHISPER_VAD.bytes as usize]).unwrap();
    assert_eq!(verify_engine_files_trusting(&dir, m, FileStamp::of(&model)), Ok(()));
    assert!(!vad.exists(), "the damaged file stays in use");
    assert!(model.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_present_model_is_fetched_for_again_only_while_the_voice_file_is_missing() {
    let dir = scratch_dir("whisper", "nothing-to-fetch");
    let m = whisper_model(WHISPER_BASE).unwrap();
    let sized = |file: &str, bytes: u64| fs::File::create(dir.join(file)).unwrap().set_len(bytes).unwrap();
    assert!(!nothing_to_fetch(&dir, m));
    sized(m.asset.file, m.asset.bytes);
    assert!(!nothing_to_fetch(&dir, m), "the voice file is missing");
    sized(WHISPER_VAD.file, WHISPER_VAD.bytes);
    assert!(nothing_to_fetch(&dir, m));
    fs::remove_file(dir.join(m.asset.file)).unwrap();
    assert!(!nothing_to_fetch(&dir, m));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_engine_opens_a_model_only_after_the_pin_check() {
    let src = include_str!("../whisper_engine.rs").replace("\r\n", "\n");
    let at = src.find("fn build_engine_tuned").expect("build_engine_tuned");
    let body = &src[at..];
    let verify = body.find("verify_engine_files_reporting(").expect("no pin check in build_engine");
    let load = body.find("CACHE.acquire(").expect("no CPU load in build_engine_tuned");
    assert!(verify < load, "the model is loaded before its pin is checked");
    // The dictation start and the background load share one loader: pin check first, then the engine.
    let shared = src.split_once("fn load_engine").expect("shared loader").1;
    let verify = shared.find("verify_engine_files_reporting(").expect("no pin check in the shared loader");
    let load = shared.find("whisper_gpu::build_engine(").expect("no load in the shared loader");
    assert!(verify < load, "the shared loader loads the model before its pin is checked");
    let session = src.split_once("fn session_body").expect("session body").1;
    assert!(session.contains("load_engine("), "the session does not load through the shared loader");
    assert!(!session.contains("whisper_gpu::build_engine("), "the session loads a model around the pin check");
}

#[test]
fn the_sweep_removes_only_partial_downloads() {
    let dir = scratch_dir("whisper", "sweep");
    let m = whisper_model(WHISPER_BASE).unwrap();
    fs::write(dir.join(m.asset.file), b"a").unwrap();
    fs::write(dir.join(format!("{}.part", m.asset.file)), b"b").unwrap();
    fs::write(dir.join(format!("{}.moving", WHISPER_VAD.file)), b"c").unwrap();
    // Another program's files in a shared folder.
    fs::write(dir.join("film.mkv.part"), b"f").unwrap();
    fs::write(dir.join("notes.moving"), b"n").unwrap();
    fs::write(dir.join(WHISPER_VAD.file), b"v").unwrap();
    assert_eq!(sweep_partial_downloads(&dir), 2);
    let mut left = vec![m.asset.file.to_string(), WHISPER_VAD.file.to_string(), "film.mkv.part".to_string(), "notes.moving".to_string()];
    left.sort();
    assert_eq!(parts_in(&dir), left);
    assert_eq!(sweep_partial_downloads(&dir), 0);
    assert_eq!(sweep_partial_downloads(&dir.join("missing")), 0);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_active_model_slot_starts_empty_and_survives_a_poisoned_lock() {
    assert!(WHISPER_ACTIVE_MODEL.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    let slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(Some(WHISPER_BASE.to_string())));
    let s2 = slot.clone();
    let _ = std::thread::spawn(move || {
        let _g = s2.lock().unwrap();
        panic!("poison");
    })
    .join();
    let dir = scratch_dir("whisper", "poison");
    let m = whisper_model(WHISPER_BASE).unwrap();
    assert_eq!(delete_model_in(&dir, m, &slot), Err(WHISPER_ERR_IN_USE.to_string()));
    let _ = fs::remove_dir_all(&dir);
}

// ---- engine setting ----

#[test]
fn only_the_first_download_switches_the_engine() {
    assert_eq!(engine_after_download(true, None), Some("whisper"));
    assert_eq!(engine_after_download(true, Some("windows")), Some("whisper"));
    assert_eq!(engine_after_download(true, Some("whisper")), None);
    assert_eq!(engine_after_download(false, None), None);
    assert_eq!(engine_after_download(false, Some("windows")), None);
    assert_eq!(VOICE_ENGINE_KEY, "voiceEngine");
}

// ---- processor guard ----

#[test]
fn a_pc_without_avx2_is_refused_and_no_engine_is_constructed() {
    let loads = Cell::new(0u32);
    let fake_engine = || {
        loads.set(loads.get() + 1);
        Ok("engine")
    };
    let refused = load_if_supported(&profile(16, 32, false), fake_engine);
    assert_eq!(refused, Err("voice-whisper-cpu".to_string()));
    assert_eq!(loads.get(), 0, "ggml must not be touched on a processor without AVX2");
    assert_eq!(load_if_supported(&profile(16, 32, true), fake_engine), Ok("engine"));
    assert_eq!(loads.get(), 1);
}

#[test]
fn the_catalog_reports_whether_the_engine_can_run_here() {
    assert!(!build_catalog(None, profile(16, 32, false), None, &[]).supported);
    assert!(build_catalog(None, profile(16, 32, true), None, &[]).supported);
    assert_eq!(VOICE_ERR_CPU, "voice-whisper-cpu");
}

#[test]
fn an_idle_worker_is_freed_before_its_model_file_goes_and_never_for_a_model_in_use() {
    let dir = scratch_dir("whisper", "release-idle");
    let m = whisper_model(WHISPER_SMALL).unwrap();
    fs::write(dir.join(m.asset.file), b"model bytes").unwrap();
    let released: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
    let file = dir.join(m.asset.file);
    let release = |id: &str| released.lock().unwrap().push((id.to_string(), file.exists()));
    let busy: Mutex<Option<String>> = Mutex::new(Some(WHISPER_SMALL.to_string()));
    assert_eq!(delete_model_releasing(&dir, m, &busy, &release), Err(WHISPER_ERR_IN_USE.to_string()));
    assert!(released.lock().unwrap().is_empty(), "a session's model keeps its worker and its file");
    let idle: Mutex<Option<String>> = Mutex::new(None);
    assert_eq!(delete_model_releasing(&dir, m, &idle, &release), Ok(()));
    assert_eq!(*released.lock().unwrap(), vec![(WHISPER_SMALL.to_string(), true)], "released while the file still exists");
    assert!(!file.exists());
    let _ = fs::remove_dir_all(&dir);
}

// Holds the file so it cannot be read while removing it would still go through.
#[cfg(windows)]
fn locked_against_reading(path: &std::path::Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_DELETE: u32 = 4;
    fs::File::options().read(true).share_mode(FILE_SHARE_DELETE).open(path).unwrap()
}

#[cfg(windows)]
#[test]
fn a_model_that_cannot_be_read_is_reported_and_kept() {
    let dir = scratch_dir("whisper", "engine-locked");
    let m = whisper_model(WHISPER_BASE).unwrap();
    let model = dir.join(m.asset.file);
    fs::write(&model, b"the model").unwrap();
    let held = locked_against_reading(&model);
    assert_eq!(verify_engine_files(&dir, m), Err(VOICE_ERR_LOAD.to_string()));
    assert!(model.exists(), "a failed read cost the file");
    drop(held);
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_voice_file_that_cannot_be_read_is_reported_and_kept() {
    let dir = scratch_dir("whisper", "engine-vad-locked");
    let m = whisper_model(WHISPER_BASE).unwrap();
    let model = dir.join(m.asset.file);
    let vad = dir.join(WHISPER_VAD.file);
    fs::write(&model, b"trusted by its stamp").unwrap();
    fs::write(&vad, vec![0u8; WHISPER_VAD.bytes as usize]).unwrap();
    let held = locked_against_reading(&vad);
    assert_eq!(verify_engine_files_trusting(&dir, m, FileStamp::of(&model)), Err(VOICE_ERR_LOAD.to_string()));
    assert!(vad.exists(), "a failed read cost the file");
    drop(held);
    let _ = fs::remove_dir_all(&dir);
}

#[cfg(all(windows, feature = "whisper"))]
#[test]
fn a_failed_load_never_removes_a_model_it_cannot_read() {
    let dir = scratch_dir("whisper", "load-failure-locked");
    let path = dir.join(ABC_PIN.file);
    fs::write(&path, b"abc").unwrap();
    let held = locked_against_reading(&path);
    assert_eq!(crate::whisper_engine::real::load_failure_key("load: broken", &path, &ABC_PIN), VOICE_ERR_LOAD);
    assert!(path.exists(), "a failed read cost the file");
    drop(held);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_failed_load_does_not_hash_an_unchanged_verified_model_again() {
    let dir = scratch_dir("whisper", "load-failure-hash");
    let path = dir.join(ABC_PIN.file);
    fs::write(&path, b"abc").unwrap();
    let hashes = Cell::new(0);
    let mut read = || {
        hashes.set(hashes.get() + 1);
        read_against_pin(&path, &ABC_PIN, &mut |_| {})
    };
    assert!(verified_against_pin(&path, &ABC_PIN));
    assert!(!damaged_since_verified(&path, &ABC_PIN, &mut read));
    assert_eq!(hashes.get(), 0, "the file was read a second time");
    // Changed since: read again, and found damaged.
    fs::write(&path, b"other").unwrap();
    assert!(damaged_since_verified(&path, &ABC_PIN, &mut read));
    assert_eq!(hashes.get(), 1);
    let _ = fs::remove_dir_all(&dir);
}
