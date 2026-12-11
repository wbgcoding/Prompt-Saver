
use super::*;
use crate::whisper::{
    file_matches_pin_reporting, remember_verified, verified_against_pin, verified_against_pin_reporting, verify_in_background, whisper_model,
    WhisperAsset, WHISPER_BASE, WHISPER_VAD,
};
use crate::whisper_prehash::{cancel_for, claim, files_for, setting_changes_pass, testing};
use testing::wait_for_pass;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static ABC: WhisperAsset = WhisperAsset {
    file: "abc.bin",
    url: "",
    bytes: 3,
    sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
};

// Same size and modified time, other bytes: a cached verdict is still handed out, so a true answer
// afterwards proves the file was not read again.
fn swap_bytes_keeping_stamp(path: &Path) {
    let stamp = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, b"abd").unwrap();
    fs::File::options().write(true).open(path).unwrap().set_modified(stamp).unwrap();
}

// A file of `len` zero bytes with a pin that describes it.
fn big_asset(dir: &Path, file: &'static str, len: usize) -> (PathBuf, &'static WhisperAsset) {
    let body = vec![0u8; len];
    let hash: &'static str = Box::leak(hex_lower(&sha256(&body)).into_boxed_str());
    let path = dir.join(file);
    fs::write(&path, &body).unwrap();
    (path, Box::leak(Box::new(WhisperAsset { file, url: "", bytes: len as u64, sha256: hash })))
}

#[test]
fn a_click_with_no_pass_running_does_not_wait() {
    let dir = scratch_dir("prehash", "no-pass");
    let calls = AtomicUsize::new(0);
    let started = Instant::now();
    wait_for_pass(&dir.join("none.bin"), &mut |_| {
        calls.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(started.elapsed() < Duration::from_secs(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_click_joins_a_running_pass_and_leaves_when_it_ends() {
    let dir = scratch_dir("prehash", "join");
    let path = dir.join("join.bin");
    let finish = testing::open_pass(&path);
    let returned = Arc::new(AtomicBool::new(false));
    let seen = Arc::new(AtomicUsize::new(0));
    let waiter = {
        let (path, returned, seen) = (path.clone(), returned.clone(), seen.clone());
        std::thread::spawn(move || {
            wait_for_pass(&path, &mut |done| seen.store(done as usize, Ordering::SeqCst));
            returned.store(true, Ordering::SeqCst);
        })
    };
    // The pass hears about the click, and the click stays while the pass runs.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !testing::is_urgent(&path) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(testing::is_urgent(&path), "the pass never learned about the click");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!returned.load(Ordering::SeqCst), "the click left before the pass ended");
    finish(4242);
    waiter.join().unwrap();
    assert!(returned.load(Ordering::SeqCst));
    assert_eq!(seen.load(Ordering::SeqCst), 4242, "the click saw the pass's progress");
    assert!(!testing::is_urgent(&path), "a finished pass is gone");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_click_that_joined_a_pass_takes_its_verdict_instead_of_hashing() {
    let dir = scratch_dir("prehash", "verdict");
    let path = dir.join(ABC.file);
    fs::write(&path, b"abc").unwrap();
    let finish = testing::open_pass(&path);
    let waiter = {
        let path = path.clone();
        std::thread::spawn(move || {
            let mut hashed = 0u64;
            let ok = verified_against_pin_reporting(&path, &ABC, &mut |done| hashed = hashed.max(done));
            (ok, hashed)
        })
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !testing::is_urgent(&path) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    // The pass finishes with the file verified; the bytes change afterwards without a new stamp, so
    // only a click that took the pass's verdict (and did not read the file) says true.
    remember_verified(&path, &ABC);
    swap_bytes_keeping_stamp(&path);
    finish(3);
    let (ok, hashed) = waiter.join().unwrap();
    assert!(ok, "the click hashed the file again");
    assert!(hashed <= 3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_finished_pass_leaves_its_files_verified_for_the_click() {
    let dir = scratch_dir("prehash", "seeds");
    let path = dir.join(ABC.file);
    fs::write(&path, b"abc").unwrap();
    testing::run_pass(&[(path.clone(), &ABC)], &|| false);
    swap_bytes_keeping_stamp(&path);
    assert!(verified_against_pin(&path, &ABC), "the click read the file again");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_pass_that_is_told_to_stop_reads_no_further_and_verifies_nothing() {
    let dir = scratch_dir("prehash", "stops");
    let (path, asset) = big_asset(&dir, "big.bin", 3 << 20);
    // The start and the first two blocks of the file look and go on; the third look stops.
    let looks = AtomicUsize::new(0);
    testing::run_pass(&[(path.clone(), asset)], &|| looks.fetch_add(1, Ordering::SeqCst) >= 3);
    assert_eq!(looks.load(Ordering::SeqCst), 4, "the pass kept reading after it was told to stop");
    // Nothing was cached: a fresh read has to happen, which the always-stop step then interrupts.
    let mut steps = 0;
    assert_eq!(
        verify_in_background(&path, asset, &mut |_| {
            steps += 1;
            false
        }),
        None
    );
    assert_eq!(steps, 1);
    // A pass that was stopped before it began does not touch the file at all.
    let (other, other_asset) = big_asset(&dir, "other.bin", 1 << 20);
    testing::run_pass(&[(other.clone(), other_asset)], &|| true);
    assert_eq!(verify_in_background(&other, other_asset, &mut |_| false), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_background_check_reports_a_mismatch_without_removing_the_file() {
    let dir = scratch_dir("prehash", "mismatch");
    let path = dir.join(ABC.file);
    fs::write(&path, b"abd").unwrap();
    assert_eq!(verify_in_background(&path, &ABC, &mut |_| true), Some(false));
    assert!(path.exists(), "the background check removed the file");
    // A mismatch is not remembered: the click still checks the file itself.
    assert!(!verified_against_pin(&path, &ABC));
    assert_eq!(verify_in_background(&dir.join("missing.bin"), &ABC, &mut |_| true), None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_cached_verdict_is_handed_out_without_reading() {
    let dir = scratch_dir("prehash", "cached");
    let path = dir.join(ABC.file);
    fs::write(&path, b"abc").unwrap();
    assert_eq!(verify_in_background(&path, &ABC, &mut |_| true), Some(true));
    let mut steps = 0;
    assert_eq!(
        verify_in_background(&path, &ABC, &mut |_| {
            steps += 1;
            true
        }),
        Some(true)
    );
    assert_eq!(steps, 0, "the second look read the file");
    // The reporting hash has the same answer for a file that is not cached.
    assert!(file_matches_pin_reporting(&path, &ABC, &mut |_| {}));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_wait_before_a_pass_ends_early_when_told_to_stop() {
    let started = Instant::now();
    assert!(!testing::pause_for(Duration::from_secs(30), &|| true));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(testing::pause_for(Duration::ZERO, &|| false));
    let calls = AtomicUsize::new(0);
    assert!(!testing::pause_for(Duration::from_secs(30), &|| calls.fetch_add(1, Ordering::SeqCst) >= 2));
}

#[test]
fn the_files_to_check_are_the_model_and_the_voice_file_when_present() {
    let dir = scratch_dir("prehash", "files");
    let model = whisper_model(WHISPER_BASE).unwrap();
    let names = |files: Vec<(PathBuf, &'static WhisperAsset)>| -> Vec<String> {
        files.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect()
    };
    assert_eq!(names(files_for(&dir, model)), vec![model.asset.file.to_string()]);
    let vad = fs::File::create(dir.join(WHISPER_VAD.file)).unwrap();
    vad.set_len(WHISPER_VAD.bytes).unwrap();
    drop(vad);
    assert_eq!(names(files_for(&dir, model)), vec![model.asset.file.to_string(), WHISPER_VAD.file.to_string()]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_the_model_and_the_engine_setting_move_the_check() {
    assert!(setting_changes_pass("whisperModel"));
    assert!(setting_changes_pass("voiceEngine"));
    assert!(!setting_changes_pass("voiceMic"));
    assert!(!setting_changes_pass("whisperGpu"));
}

#[test]
fn a_click_that_hashes_a_file_holds_the_background_pass_back() {
    let dir = scratch_dir("prehash", "claim-click");
    let path = dir.join(ABC.file);
    fs::write(&path, b"abc").unwrap();
    // The click path is reading the file: its claim is what the pass finds.
    let click = claim(&path, &mut |_| {}, &|| false).expect("nothing else is running");
    let started = Arc::new(AtomicBool::new(false));
    let over = Arc::new(AtomicBool::new(false));
    let pass = {
        let (path, started, over) = (path.clone(), started.clone(), over.clone());
        std::thread::spawn(move || {
            started.store(true, Ordering::SeqCst);
            testing::run_pass(&[(path, &ABC)], &|| false);
            over.store(true, Ordering::SeqCst);
        })
    };
    let deadline = Instant::now() + Duration::from_secs(10);
    while !testing::is_urgent(&path) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(started.load(Ordering::SeqCst) && testing::is_urgent(&path), "the pass never reached the file");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!over.load(Ordering::SeqCst), "the pass read the file while the click was reading it");
    // The click's verdict is in the cache when it lets go; the pass then has nothing to read.
    remember_verified(&path, &ABC);
    drop(click);
    pass.join().unwrap();
    assert!(over.load(Ordering::SeqCst));
    assert!(!testing::is_urgent(&path));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_second_reader_of_a_file_waits_and_a_waiter_can_give_up() {
    let dir = scratch_dir("prehash", "claim-two");
    let path = dir.join("two.bin");
    let first = claim(&path, &mut |_| {}, &|| false).expect("free");
    let give_up = AtomicBool::new(false);
    let waiting = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let second = scope.spawn(|| {
            waiting.store(true, Ordering::SeqCst);
            claim(&path, &mut |_| {}, &|| give_up.load(Ordering::SeqCst)).is_none()
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!second.is_finished(), "two readers on one file");
        give_up.store(true, Ordering::SeqCst);
        assert!(second.join().unwrap(), "a reader told to stop gets no claim");
    });
    assert!(waiting.load(Ordering::SeqCst));
    drop(first);
    assert!(claim(&path, &mut |_| {}, &|| false).is_some(), "the file is free again");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deleting_a_file_stops_the_pass_only_when_it_is_on_that_file() {
    let dir = scratch_dir("prehash", "cancel-for");
    let (reading, other) = (dir.join("reading.bin"), dir.join("other.bin"));
    assert!(!cancel_for(&reading), "no pass is running");
    let finish = testing::open_pass(&reading);
    assert!(!cancel_for(&other), "a pass on another file goes on");
    assert!(cancel_for(&reading), "a pass on the deleted file stops");
    finish(0);
    assert!(!cancel_for(&reading), "a finished pass is not stopped again");
    let _ = fs::remove_dir_all(&dir);
}
