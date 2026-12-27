use super::*;
use crate::whisper_custom::{id_for_path, CustomModel};
use crate::whisper_move::{
    check_target, custom_files_in, managed_entries, rebase_custom, resolve, stage, total_bytes, Entry, Finished, MoveError, Ops, Phase,
    ERR_CONFLICT, ERR_INSIDE_APP, ERR_NO_SPACE, ERR_TARGET_INVALID,
};
use std::cell::Cell;
use std::io;

const NOT_SAME_DEVICE: i32 = 17;

fn entry(name: &str, bytes: usize) -> Entry {
    Entry { name: name.to_string(), bytes: bytes as u64, sha256: "" }
}

fn put(dir: &Path, name: &str, len: usize) {
    fs::write(dir.join(name), vec![7u8; len]).unwrap();
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

// A rename that behaves like one between two drives.
fn across_drives(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::from_raw_os_error(NOT_SAME_DEVICE))
}

fn same_drive_rename(from: &Path, to: &Path) -> io::Result<()> {
    fs::rename(from, to)
}

fn quiet(_: Phase, _: u64, _: u64) {}

#[test]
fn a_chosen_folder_is_used_only_while_it_exists() {
    let dir = scratch_dir("whisper-move", "resolve");
    let default = Some(dir.join("default"));
    assert_eq!(resolve(default.clone(), ""), default);
    assert_eq!(resolve(default.clone(), "   "), default);
    assert_eq!(resolve(default.clone(), "relative\\folder"), default);
    assert_eq!(resolve(default.clone(), &dir.join("gone").to_string_lossy()), default);
    assert_eq!(resolve(default, &dir.to_string_lossy()), Some(dir.clone()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_the_apps_own_model_files_are_listed() {
    let dir = scratch_dir("whisper-move", "entries");
    let model = &WHISPER_MODELS[0].asset;
    put(&dir, model.file, 5);
    fs::write(dir.join(WHISPER_VAD.file), b"vad").unwrap();
    fs::write(dir.join(format!("{}.part", model.file)), b"partial").unwrap();
    fs::write(dir.join("notes.txt"), b"mine").unwrap();
    fs::write(dir.join("my-own.bin"), b"own").unwrap();
    fs::write(dir.join("other.bin"), b"not listed").unwrap();
    fs::create_dir_all(dir.join("sub")).unwrap();
    let list = managed_entries(&dir, &["my-own.bin".to_string(), "missing.bin".to_string()]);
    let mut names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
    names.sort();
    let mut want = vec![model.file, WHISPER_VAD.file, "my-own.bin"];
    want.sort();
    assert_eq!(names, want);
    assert!(list.iter().all(|e| e.sha256.is_empty()), "no file here has the pinned size");
    assert_eq!(total_bytes(&list), list.iter().map(|e| e.bytes).sum::<u64>());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_target_is_refused_where_it_cannot_work() {
    let old = Path::new("C:\\Data\\whisper");
    let free = |_: &Path| Ok(10_000_000_000u64);
    let ok = |new: &str, app: Option<&str>, need: u64, same: bool, f: &dyn Fn(&Path) -> io::Result<u64>| {
        check_target(old, Path::new(new), app.map(Path::new), need, same, f)
    };
    assert_eq!(ok("D:\\Models", None, 1_000_000, false, &free), Ok(()));
    assert_eq!(ok("models", None, 0, true, &free), Err(ERR_TARGET_INVALID));
    assert_eq!(ok("\\\\server\\share\\m", None, 0, true, &free), Err(ERR_TARGET_INVALID));
    assert_eq!(ok("C:\\Data\\whisper\\inner", None, 0, true, &free), Err(ERR_TARGET_INVALID));
    assert_eq!(ok("C:\\Apps\\Tool\\models", Some("C:\\Apps\\Tool"), 0, true, &free), Err(ERR_INSIDE_APP));
    assert_eq!(ok("C:\\Apps\\Other", Some("C:\\Apps\\Tool"), 0, true, &free), Ok(()));
    // Not enough room beyond the files; a read that fails counts as no room.
    assert_eq!(ok("D:\\Models", None, 9_999_000_000, false, &free), Err(ERR_NO_SPACE));
    assert_eq!(ok("D:\\Models", None, 1, false, &|_| Err(io::Error::other("no"))), Err(ERR_NO_SPACE));
    // One drive moves by rename: no space is needed.
    assert_eq!(ok("C:\\Models", None, u64::MAX / 2, true, &|_| Ok(0)), Ok(()));
}

#[test]
fn on_one_drive_the_files_are_renamed_and_the_old_folder_goes() {
    let root = scratch_dir("whisper-move", "same");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 100);
    put(&old, "b.bin", 50);
    let list = vec![entry("a.bin", 100), entry("b.bin", 50)];
    let mut last = (Phase::Copy, 0, 0);
    let ops = Ops { rename: &same_drive_rename, copy: &|_, _, _| panic!("no copy on one drive") };
    let staged = stage(&old, &new, &list, &ops, &mut |p, d, t| last = (p, d, t)).unwrap();
    assert_eq!(last, (Phase::Copy, 150, 150));
    assert_eq!(names_in(&new), ["a.bin", "b.bin"]);
    assert_eq!(fs::metadata(new.join("a.bin")).unwrap().len(), 100);
    assert_eq!(staged.commit(), Finished { moved: 2, left: 0 });
    assert!(!old.exists(), "an emptied old folder is removed");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_old_folder_stays_when_other_files_are_in_it() {
    let root = scratch_dir("whisper-move", "keeps");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 10);
    put(&old, "keep.txt", 3);
    let ops = Ops { rename: &same_drive_rename, copy: &|_, _, _| unreachable!() };
    stage(&old, &new, &[entry("a.bin", 10)], &ops, &mut quiet).unwrap().commit();
    assert_eq!(names_in(&old), ["keep.txt"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_rollback_puts_renamed_files_back_and_removes_the_new_folder() {
    let root = scratch_dir("whisper-move", "back");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 10);
    put(&old, "b.bin", 20);
    let list = vec![entry("a.bin", 10), entry("b.bin", 20)];
    let ops = Ops { rename: &same_drive_rename, copy: &|_, _, _| unreachable!() };
    stage(&old, &new, &list, &ops, &mut quiet).unwrap().rollback();
    assert_eq!(names_in(&old), ["a.bin", "b.bin"]);
    assert!(!new.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn across_drives_the_files_are_copied_checked_and_only_then_let_go() {
    let root = scratch_dir("whisper-move", "cross");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 3_000_000);
    put(&old, "b.bin", 10);
    let list = vec![entry("a.bin", 3_000_000), entry("b.bin", 10)];
    let steps = Cell::new(0u32);
    let ops = Ops { rename: &across_drives, copy: &crate::whisper_move::real_copy };
    let staged = stage(&old, &new, &list, &ops, &mut |p, done, total| {
        if p == Phase::Copy && done > 0 && done < total {
            steps.set(steps.get() + 1);
        }
    })
    .unwrap();
    assert!(steps.get() >= 2, "a big file reports progress while it is copied");
    // Until the choice is saved the old files are all still there.
    assert_eq!(names_in(&old), ["a.bin", "b.bin"]);
    assert_eq!(names_in(&new), ["a.bin", "b.bin"]);
    assert_eq!(fs::read(new.join("a.bin")).unwrap(), fs::read(old.join("a.bin")).unwrap());
    assert_eq!(staged.commit(), Finished { moved: 2, left: 0 });
    assert!(!old.exists());
    assert_eq!(names_in(&new), ["a.bin", "b.bin"], "no temporary copy is left behind");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_failing_copy_rolls_everything_back() {
    let root = scratch_dir("whisper-move", "fail");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 100);
    put(&old, "b.bin", 200);
    put(&old, "c.bin", 300);
    let list = vec![entry("a.bin", 100), entry("b.bin", 200), entry("c.bin", 300)];
    let calls = Cell::new(0);
    let copy = |from: &Path, to: &Path, step: &mut dyn FnMut(u64)| -> io::Result<u64> {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            // The disk gives out halfway through the second file.
            fs::write(to, vec![7u8; 80])?;
            return Err(io::Error::other("disk full"));
        }
        crate::whisper_move::real_copy(from, to, step)
    };
    let ops = Ops { rename: &across_drives, copy: &copy };
    let err = stage(&old, &new, &list, &ops, &mut quiet).unwrap_err();
    assert!(matches!(err, MoveError::Failed(_)));
    assert_eq!(names_in(&old), ["a.bin", "b.bin", "c.bin"], "the old folder is untouched");
    assert_eq!(fs::metadata(old.join("b.bin")).unwrap().len(), 200);
    assert!(!new.exists(), "nothing of the attempt stays in the new folder");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_rollback_keeps_a_new_folder_that_was_there_before() {
    let root = scratch_dir("whisper-move", "existing");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&new).unwrap();
    put(&new, "theirs.txt", 5);
    put(&old, "a.bin", 100);
    let ops = Ops { rename: &across_drives, copy: &|_, to, _| fs::write(to, b"short").map(|_| 5) };
    let err = stage(&old, &new, &[entry("a.bin", 100)], &ops, &mut quiet).unwrap_err();
    assert!(matches!(err, MoveError::Failed(_)), "a copy of the wrong size is refused");
    assert_eq!(names_in(&new), ["theirs.txt"]);
    assert_eq!(names_in(&old), ["a.bin"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_pinned_hash_decides_whether_a_copy_is_good() {
    let root = scratch_dir("whisper-move", "hash");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "m.bin", 1000);
    let good: &'static str = Box::leak(crate::ffmpeg::hex_lower(&crate::ffmpeg::sha256(&vec![7u8; 1000])).into_boxed_str());
    let pinned = |sha256| Entry { name: "m.bin".to_string(), bytes: 1000, sha256 };
    let ops = Ops { rename: &across_drives, copy: &crate::whisper_move::real_copy };
    let mut verified = 0u64;
    let staged = stage(&old, &new, &[pinned(good)], &ops, &mut |p, d, _| {
        if p == Phase::Verify {
            verified += d;
        }
    })
    .unwrap();
    assert_eq!(verified, 1000, "the copy was read back and hashed");
    staged.rollback();
    assert!(!new.exists());
    let bad = "0".repeat(64);
    let bad: &'static str = Box::leak(bad.into_boxed_str());
    let err = stage(&old, &new, &[pinned(bad)], &ops, &mut quiet).unwrap_err();
    assert_eq!(err, MoveError::Failed("verify: hash differs".to_string()));
    assert_eq!(names_in(&old), ["m.bin"]);
    assert!(!new.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_name_that_exists_in_the_new_folder_stops_the_move() {
    let root = scratch_dir("whisper-move", "conflict");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&new).unwrap();
    put(&old, "a.bin", 10);
    put(&old, "b.bin", 10);
    put(&new, "b.bin", 99);
    let ops = Ops { rename: &same_drive_rename, copy: &|_, _, _| unreachable!() };
    let err = stage(&old, &new, &[entry("a.bin", 10), entry("b.bin", 10)], &ops, &mut quiet).unwrap_err();
    assert_eq!(err, MoveError::Conflict);
    assert_eq!(err.code(), ERR_CONFLICT);
    assert_eq!(names_in(&old), ["a.bin", "b.bin"]);
    assert_eq!(fs::metadata(new.join("b.bin")).unwrap().len(), 99, "their file is untouched");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_rename_that_fails_for_another_reason_moves_nothing() {
    let root = scratch_dir("whisper-move", "locked");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 10);
    put(&old, "b.bin", 10);
    let calls = Cell::new(0);
    let rename = |from: &Path, to: &Path| -> io::Result<()> {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        fs::rename(from, to)
    };
    let ops = Ops { rename: &rename, copy: &|_, _, _| unreachable!("not a drive change") };
    let err = stage(&old, &new, &[entry("a.bin", 10), entry("b.bin", 10)], &ops, &mut quiet).unwrap_err();
    assert!(matches!(err, MoveError::Failed(_)));
    assert_eq!(names_in(&old), ["a.bin", "b.bin"], "the file that was already renamed is back");
    assert!(!new.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_target_that_cannot_be_written_is_reported_as_such() {
    let root = scratch_dir("whisper-move", "ro");
    let old = root.join("old");
    fs::create_dir_all(&old).unwrap();
    put(&old, "a.bin", 10);
    // A file where the folder should go.
    let blocker = root.join("blocker");
    fs::write(&blocker, b"x").unwrap();
    let ops = Ops { rename: &same_drive_rename, copy: &|_, _, _| unreachable!() };
    let err = stage(&old, &blocker.join("inner"), &[entry("a.bin", 10)], &ops, &mut quiet).unwrap_err();
    assert_eq!(err, MoveError::NotWritable);
    assert_eq!(names_in(&old), ["a.bin"]);
    let _ = fs::remove_dir_all(&root);
}

fn custom(path: &str) -> CustomModel {
    CustomModel { id: id_for_path(path), path: path.to_string(), name: "m".to_string(), bytes: 1 }
}

#[test]
fn own_models_inside_the_folder_follow_it_and_the_others_stay() {
    let old = Path::new("C:\\Models\\old");
    let new = Path::new("D:\\Models\\new");
    let inside = custom("C:\\Models\\old\\mine.bin");
    let outside = custom("E:\\Elsewhere\\theirs.bin");
    let list = vec![inside.clone(), outside.clone()];
    assert_eq!(custom_files_in(old, &list), ["mine.bin"]);
    let (next, changes) = rebase_custom(&list, old, new, &["mine.bin".to_string()]);
    assert_eq!(next[0].path, "D:\\Models\\new\\mine.bin");
    assert_eq!(next[0].id, id_for_path("D:\\Models\\new\\mine.bin"));
    assert_eq!(next[1], outside);
    assert_eq!(changes, vec![(inside.id, next[0].id.clone())]);
}

#[test]
fn the_read_back_reports_the_bytes_read_so_far() {
    const MIB: usize = 1024 * 1024;
    let root = scratch_dir("whisper-move", "verify-progress");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    let len = 2 * MIB + MIB / 2;
    put(&old, "m.bin", len);
    let sum: &'static str = Box::leak(crate::ffmpeg::hex_lower(&crate::ffmpeg::sha256(&vec![7u8; len])).into_boxed_str());
    let ops = Ops { rename: &across_drives, copy: &crate::whisper_move::real_copy };
    let mut seen = Vec::new();
    let pinned = Entry { name: "m.bin".to_string(), bytes: len as u64, sha256: sum };
    let staged = stage(&old, &new, &[pinned], &ops, &mut |p, d, t| {
        if p == Phase::Verify {
            seen.push((d, t));
        }
    })
    .unwrap();
    staged.rollback();
    let total = len as u64;
    assert_eq!(seen, [(MIB as u64, total), (2 * MIB as u64, total), (total, total)]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_model_added_or_removed_while_the_files_moved_stays_that_way() {
    use crate::whisper_custom::{list_to_json, parse_list, SETTING};
    let old = Path::new("C:\\Models\\old");
    let new = Path::new("D:\\Models\\new");
    let mine = custom("C:\\Models\\old\\mine.bin");
    // What the settings hold after the copy: `gone` was removed meanwhile, `late` was added, and
    // its file never went along.
    let late = custom("C:\\Models\\old\\late.bin");
    let mut texts = std::collections::HashMap::new();
    texts.insert(SETTING.to_string(), list_to_json(&[mine.clone(), late.clone()]));
    texts.insert("whisperModel".to_string(), mine.id.clone());
    let moved = ["mine.bin".to_string(), "gone.bin".to_string()];
    crate::whisper_move_cmds::apply_dir_choice(&mut texts, "D:\\Models\\new", old, new, &moved);
    let list = parse_list(&texts[SETTING]);
    let paths: Vec<&str> = list.iter().map(|m| m.path.as_str()).collect();
    assert_eq!(paths, ["D:\\Models\\new\\mine.bin", "C:\\Models\\old\\late.bin"]);
    assert_eq!(texts["whisperModel"], id_for_path("D:\\Models\\new\\mine.bin"));
    assert_eq!(texts[crate::whisper_move::DIR_KEY], "D:\\Models\\new");
}

#[test]
fn a_network_or_device_folder_is_never_resolved() {
    let default = Some(PathBuf::from("C:\\default\\whisper"));
    for text in [
        "\\\\host.example\\share\\models",
        "//host.example/share/models",
        "\\/host.example\\share",
        "\\\\?\\UNC\\host.example\\share\\models",
        "\\\\?\\C:\\models",
        "\\\\.\\pipe\\models",
        "\\??\\GLOBALROOT\\Device\\x",
    ] {
        assert_eq!(resolve(default.clone(), text), default, "{text} must fall back to the default folder");
    }
}

#[test]
fn the_model_folder_has_one_writer() {
    use crate::whisper_move::DIR_KEY;
    assert!(crate::PROTECTED_FOLDER_KEYS.contains(&DIR_KEY));
    assert!(crate::is_generic_text_write_denied(DIR_KEY), "the generic text setter must refuse it");
    assert!(crate::is_machine_text_key(DIR_KEY), "a settings or backup import must skip it");
    assert!(crate::is_protected_folder_key(DIR_KEY));
}

#[test]
fn the_moved_folder_reaches_the_graphics_worker_intact() {
    use crate::whisper_move::{decode_dir_arg, encode_dir_arg};
    let dir = scratch_dir("whisper-move", "worker-arg");
    let default = Some(dir.join("default"));
    let text = dir.to_string_lossy().into_owned();
    let arg = encode_dir_arg(&text).expect("a folder choice is passed on");
    assert!(arg.starts_with("d:") && arg.is_ascii());
    let back = decode_dir_arg(&arg).expect("the worker reads it back");
    assert_eq!(back, text);
    assert_eq!(resolve(default, &back), Some(dir.clone()), "the worker resolves the same folder");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_worker_folder_argument_is_strict() {
    use crate::whisper_move::{decode_dir_arg, encode_dir_arg};
    assert_eq!(encode_dir_arg(""), None, "no choice means the default, nothing to pass");
    assert_eq!(encode_dir_arg("   "), None);
    assert_eq!(encode_dir_arg(&"x".repeat(4096)), None);
    for bad in ["", "d:", "d:abc", "d:zz", "p:3a5c", "3a5c", "d:\u{e9}\u{e9}"] {
        assert_eq!(decode_dir_arg(bad), None, "{bad:?}");
    }
    // The other worker arguments never read as a folder, and a folder never reads as theirs.
    let arg = encode_dir_arg("C:\\models").unwrap();
    assert_eq!(crate::whisper_custom::decode_path_arg(&arg), None);
    assert_eq!(crate::whisper::FileStamp::decode(&arg), None);
    assert_eq!(decode_dir_arg(&crate::whisper_custom::encode_path_arg("m.bin")), None);
    // A crafted argument naming another machine is refused by the same check as a stored choice.
    let unc = decode_dir_arg(&encode_dir_arg("\\\\host.example\\share").unwrap()).unwrap();
    let default = Some(PathBuf::from("C:\\default\\whisper"));
    assert_eq!(resolve(default.clone(), &unc), default);
}

#[test]
fn the_worker_is_started_with_the_folder_and_reads_it() {
    let src = include_str!("../whisper_gpu.rs").replace("\r\n", "\n");
    assert!(src.contains("crate::whisper_move::dir_arg()"), "the parent must pass the folder on");
    assert!(src.contains("crate::whisper_move::decode_dir_arg(text)"), "the worker must read it");
    assert!(src.contains("crate::whisper_move::adopt_worker_choice(dir)"));
}

// SHA-256 of "abc".
const ABC_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn abc_entry() -> Entry {
    Entry { name: "m.bin".to_string(), bytes: 3, sha256: ABC_SHA }
}

#[test]
fn a_move_that_was_cut_short_can_be_repeated() {
    let root = scratch_dir("whisper-move", "resume");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&new).unwrap();
    fs::write(old.join("m.bin"), b"abc").unwrap();
    put(&old, "n.bin", 10);
    // What a killed copy leaves: one finished file and the half of the next.
    fs::write(new.join("m.bin"), b"abc").unwrap();
    put(&new, "n.bin.moving", 4);
    let entries = [abc_entry(), entry("n.bin", 10)];
    let ops = Ops { rename: &across_drives, copy: &crate::whisper_move::real_copy };
    stage(&old, &new, &entries, &ops, &mut quiet).unwrap().rollback();
    assert_eq!(names_in(&old), ["m.bin", "n.bin"]);
    assert_eq!(names_in(&new), ["m.bin"], "the copy that was there before stays");
    let done = stage(&old, &new, &entries, &ops, &mut quiet).unwrap().commit();
    assert_eq!(done, Finished { moved: 2, left: 0 });
    assert_eq!(names_in(&new), ["m.bin", "n.bin"]);
    assert!(!old.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn another_file_under_a_pinned_name_still_stops_the_move() {
    let root = scratch_dir("whisper-move", "resume-other");
    let (old, new) = (root.join("old"), root.join("new"));
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&new).unwrap();
    fs::write(old.join("m.bin"), b"abc").unwrap();
    fs::write(new.join("m.bin"), b"abd").unwrap();
    let ops = Ops { rename: &same_drive_rename, copy: &|_, _, _| unreachable!() };
    assert_eq!(stage(&old, &new, &[abc_entry()], &ops, &mut quiet).unwrap_err(), MoveError::Conflict);
    assert_eq!(fs::read(new.join("m.bin")).unwrap(), b"abd");
    // The folder itself under another spelling holds "identical copies" that are the only ones.
    let again = old.join("..").join("old");
    assert_eq!(stage(&old, &again, &[abc_entry()], &ops, &mut quiet).unwrap_err(), MoveError::Conflict);
    assert_eq!(names_in(&old), ["m.bin"]);
    let _ = fs::remove_dir_all(&root);
}
