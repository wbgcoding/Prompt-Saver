// Where the speech model files live and how they change folders. The folder is the per-user
// default or one the user picked (the `whisperDir` setting, mirrored here so the many places that
// need the path never take the store lock). A move stages every file in the new folder first
// (a rename on one volume, a verified copy across volumes) and only lets go of the old files once
// the choice is saved, so any failure leaves the old folder as it was.
use crate::whisper::{WhisperAsset, WHISPER_MODELS, WHISPER_VAD};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

pub(crate) const DIR_KEY: &str = "whisperDir";

// The windows file error for a rename that would have to cross a volume.
const NOT_SAME_DEVICE: i32 = 17;

pub(crate) const ERR_TARGET_INVALID: &str = "whisper-move-target-invalid";
pub(crate) const ERR_INSIDE_APP: &str = "whisper-move-inside-app";
pub(crate) const ERR_NO_SPACE: &str = "whisper-move-no-space";
pub(crate) const ERR_CONFLICT: &str = "whisper-move-conflict";
pub(crate) const ERR_NOT_WRITABLE: &str = "whisper-move-not-writable";
pub(crate) const ERR_FAILED: &str = "whisper-move-failed";

// The folder the user chose; empty for the default.
static CHOICE: Mutex<String> = Mutex::new(String::new());
// Held while files are on the move: the folder reads as missing so nothing starts on them.
pub(crate) static MOVING: AtomicBool = AtomicBool::new(false);

pub(crate) fn remember(settings: &crate::Settings) {
    let text = settings.ui_texts.get(DIR_KEY).cloned().unwrap_or_default();
    *CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = text;
}

pub(crate) fn choice() -> String {
    CHOICE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// The per-user folder the models live in until the user picks another one.
pub(crate) fn default_dir() -> Option<PathBuf> {
    crate::media_files::local_app_dir().map(|d| d.join("whisper"))
}

// The chosen folder while it is an existing absolute local folder, otherwise the default. A
// choice that vanished (an unplugged drive) or names another machine or a device falls back
// instead of failing, so a stored value can never make the app contact a foreign host.
pub(crate) fn resolve(default: Option<PathBuf>, chosen: &str) -> Option<PathBuf> {
    let text = chosen.trim();
    if !text.is_empty() && !crate::paths::is_network_path(text) && !crate::whisper_cmds::is_network_or_device_path(text) {
        let path = Path::new(text);
        if path.is_absolute() && path.is_dir() {
            return Some(path.to_path_buf());
        }
    }
    default
}

// The folder the models are in, whether or not a move is under way.
pub(crate) fn effective_dir() -> Option<PathBuf> {
    resolve(default_dir(), &choice())
}

// ---------- The folder as the graphics worker gets it ----------

// The worker process starts before the settings load, so it cannot read the choice itself: the
// parent passes it as one hex-encoded argument (`d:<hex of the folder text>`), the same shape as
// a custom model's path argument.
const DIR_ARG_PREFIX: &str = "d:";
const MAX_DIR_ARG_BYTES: usize = 2048;

// The argument for the folder in force; None while the default is in use.
pub(crate) fn dir_arg() -> Option<String> {
    encode_dir_arg(&choice())
}

pub(crate) fn encode_dir_arg(choice: &str) -> Option<String> {
    let text = choice.trim();
    (!text.is_empty() && text.len() <= MAX_DIR_ARG_BYTES).then(|| format!("{DIR_ARG_PREFIX}{}", crate::ffmpeg::hex_lower(text.as_bytes())))
}

pub(crate) fn decode_dir_arg(word: &str) -> Option<String> {
    let hex = word.strip_prefix(DIR_ARG_PREFIX)?;
    if hex.is_empty() || hex.len() % 2 != 0 || hex.len() > MAX_DIR_ARG_BYTES * 2 || !hex.is_ascii() {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect();
    String::from_utf8(bytes?).ok()
}

// The worker takes the parent's choice as its own. It is checked like any stored choice (an
// existing local folder, else the default), so a crafted argument cannot name another machine.
pub(crate) fn adopt_worker_choice(text: String) {
    *CHOICE.lock().unwrap_or_else(|e| e.into_inner()) = text;
}

// The folder in force, None while a move is under way.
pub(crate) fn current_dir() -> Option<PathBuf> {
    if MOVING.load(std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    effective_dir()
}

// ---------- What moves ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) bytes: u64,
    // The pinned SHA-256 when the file is the size the catalog pins; empty for a file of the
    // user's own or a size that is not the pinned one.
    pub(crate) sha256: &'static str,
}

fn entry_for(dir: &Path, name: &str, pinned: Option<&WhisperAsset>) -> Option<Entry> {
    let meta = fs::metadata(dir.join(name)).ok().filter(|m| m.is_file())?;
    let sha256 = pinned.filter(|a| a.bytes == meta.len()).map_or("", |a| a.sha256);
    Some(Entry { name: name.to_string(), bytes: meta.len(), sha256 })
}

// The files of the models folder that belong to the app: every catalog model, the voice-activity
// model, and the own model files (`custom_files`, plain file names) that sit in this folder. A
// partial download or any other file stays where it is.
pub(crate) fn managed_entries(dir: &Path, custom_files: &[String]) -> Vec<Entry> {
    let assets = WHISPER_MODELS.iter().map(|m| &m.asset).chain(std::iter::once(&WHISPER_VAD));
    let mut list: Vec<Entry> = assets.filter_map(|a| entry_for(dir, a.file, Some(a))).collect();
    for name in custom_files {
        if !list.iter().any(|e| &e.name == name) {
            list.extend(entry_for(dir, name, None));
        }
    }
    list
}

pub(crate) fn total_bytes(entries: &[Entry]) -> u64 {
    entries.iter().map(|e| e.bytes).sum()
}

// ---------- The target ----------

// The checks that need no write: where the new folder may be and whether the files fit. `free`
// is the space left on the target's drive; a move inside one drive needs none.
pub(crate) fn check_target(
    old: &Path,
    new: &Path,
    app_dir: Option<&Path>,
    needed: u64,
    same_drive: bool,
    free: &dyn Fn(&Path) -> io::Result<u64>,
) -> Result<(), &'static str> {
    let text = new.to_string_lossy();
    if !new.is_absolute() || crate::paths::is_network_path(&text) || text.starts_with("\\\\?\\") {
        return Err(ERR_TARGET_INVALID);
    }
    if crate::path_is_inside_dir(new, old) {
        return Err(ERR_TARGET_INVALID);
    }
    if app_dir.is_some_and(|app| crate::path_is_inside_dir(new, app)) {
        return Err(ERR_INSIDE_APP);
    }
    if !same_drive {
        // A little room beyond the files themselves for the temporary copy and the file system.
        let want = needed.saturating_add(needed / 50).saturating_add(16 * 1024 * 1024);
        match free(new) {
            Ok(have) if have >= want => {}
            _ => return Err(ERR_NO_SPACE),
        }
    }
    Ok(())
}

// ---------- The move ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Copy,
    Verify,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum MoveError {
    // A managed file name already exists in the new folder.
    Conflict,
    NotWritable,
    Failed(String),
}

impl MoveError {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            MoveError::Conflict => ERR_CONFLICT,
            MoveError::NotWritable => ERR_NOT_WRITABLE,
            MoveError::Failed(_) => ERR_FAILED,
        }
    }
}

// The two file operations a move leans on, replaceable so a test can play a second volume and a
// disk that fails halfway.
pub(crate) type CopyFn<'a> = dyn Fn(&Path, &Path, &mut dyn FnMut(u64)) -> io::Result<u64> + 'a;

pub(crate) struct Ops<'a> {
    pub(crate) rename: &'a dyn Fn(&Path, &Path) -> io::Result<()>,
    pub(crate) copy: &'a CopyFn<'a>,
}

fn real_rename(from: &Path, to: &Path) -> io::Result<()> {
    // A file the background check was still reading lets go within moments.
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.raw_os_error() != Some(NOT_SAME_DEVICE) && tries < 3 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            other => return other,
        }
    }
}

// Copies in chunks, reporting each, and flushes to disk before it returns.
pub(crate) fn real_copy(from: &Path, to: &Path, step: &mut dyn FnMut(u64)) -> io::Result<u64> {
    let mut src = fs::File::open(from)?;
    let mut dst = fs::File::create(to)?;
    let mut buf = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
        total += n as u64;
        step(n as u64);
    }
    dst.sync_all()?;
    Ok(total)
}

impl Ops<'static> {
    pub(crate) fn real() -> Self {
        Ops { rename: &real_rename, copy: &real_copy }
    }
}

fn sha256_of(path: &Path, step: &mut dyn FnMut(u64)) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        step(n as u64);
    }
    Ok(crate::ffmpeg::hex_lower(hasher.finish().as_ref()))
}

// Whether `to` already holds this very file, as a move that was cut short leaves it. Only a pinned
// hash can prove that; anything else under the name is somebody's file.
fn same_copy(to: &Path, entry: &Entry, progress: &mut dyn FnMut(Phase, u64, u64)) -> bool {
    if entry.sha256.is_empty() || !fs::metadata(to).is_ok_and(|m| m.is_file() && m.len() == entry.bytes) {
        return false;
    }
    let mut read = 0u64;
    let sum = sha256_of(to, &mut |n| {
        read += n;
        progress(Phase::Verify, read, entry.bytes)
    });
    sum.is_ok_and(|sum| sum == entry.sha256)
}

// Files that arrived in the new folder and the old ones still waiting to be let go.
#[derive(Debug)]
pub(crate) struct Staged {
    old: PathBuf,
    new: PathBuf,
    created_dir: bool,
    renamed: Vec<String>,
    copied: Vec<String>,
    // Identical copies the new folder held before this move: kept by a rollback.
    present: Vec<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Finished {
    pub(crate) moved: usize,
    // Old files that could not be removed after a copy (something holds them open).
    pub(crate) left: usize,
}

impl Staged {
    // Puts everything back as it was: renamed files return, copies in the new folder go away.
    pub(crate) fn rollback(self) {
        for name in self.renamed.iter().rev() {
            if fs::rename(self.new.join(name), self.old.join(name)).is_err() {
                crate::append_crash_log(&format!("model file could not be put back: {name}"));
            }
        }
        for name in &self.copied {
            let _ = fs::remove_file(self.new.join(name));
        }
        if self.created_dir {
            let _ = fs::remove_dir(&self.new);
        }
    }

    // The choice is saved: the old copies of the files that were copied are removed, and the old
    // folder goes too once nothing is left in it.
    pub(crate) fn commit(self) -> Finished {
        let mut left = 0;
        for name in self.copied.iter().chain(&self.present) {
            if fs::remove_file(self.old.join(name)).is_err() {
                left += 1;
            }
        }
        let _ = fs::remove_dir(&self.old);
        Finished { moved: self.renamed.len() + self.copied.len() + self.present.len(), left }
    }
}

fn is_cross_volume(e: &io::Error) -> bool {
    e.raw_os_error() == Some(NOT_SAME_DEVICE)
}

// Brings `entries` from `old` into `new`. Progress is reported as (phase, done, total): the bytes
// that have arrived over all files, then the bytes read back while a copy is checked.
pub(crate) fn stage(
    old: &Path,
    new: &Path,
    entries: &[Entry],
    ops: &Ops,
    progress: &mut dyn FnMut(Phase, u64, u64),
) -> Result<Staged, MoveError> {
    let created_dir = !new.exists();
    let (old, new) = (old.to_path_buf(), new.to_path_buf());
    let mut staged = Staged { old, new, created_dir, renamed: Vec::new(), copied: Vec::new(), present: Vec::new() };
    match stage_files(&mut staged, entries, ops, progress) {
        Ok(()) => Ok(staged),
        Err(e) => {
            staged.rollback();
            Err(e)
        }
    }
}

fn stage_files(staged: &mut Staged, entries: &[Entry], ops: &Ops, progress: &mut dyn FnMut(Phase, u64, u64)) -> Result<(), MoveError> {
    let fail = |what: &str, e: &dyn std::fmt::Display| MoveError::Failed(format!("{what}: {e}"));
    fs::create_dir_all(&staged.new).map_err(|_| MoveError::NotWritable)?;
    let probe = staged.new.join(".write-check");
    fs::write(&probe, b"x").map_err(|_| MoveError::NotWritable)?;
    // The old folder under another name: its files would pass for copies and then be removed.
    let same_folder = staged.old.join(".write-check").exists();
    fs::remove_file(&probe).map_err(|_| MoveError::NotWritable)?;
    if same_folder {
        return Err(MoveError::Conflict);
    }
    for entry in entries {
        // Half a copy from a move that was cut short.
        let _ = fs::remove_file(staged.new.join(format!("{}.moving", entry.name)));
        let to = staged.new.join(&entry.name);
        if !to.exists() {
            continue;
        }
        if !same_copy(&to, entry, progress) {
            return Err(MoveError::Conflict);
        }
        staged.present.push(entry.name.clone());
    }
    let total = total_bytes(entries);
    let mut done = 0u64;
    progress(Phase::Copy, 0, total);
    for entry in entries {
        let from = staged.old.join(&entry.name);
        let to = staged.new.join(&entry.name);
        if staged.present.contains(&entry.name) {
            done += entry.bytes;
            progress(Phase::Copy, done, total);
            continue;
        }
        match (ops.rename)(&from, &to) {
            Ok(()) => {
                staged.renamed.push(entry.name.clone());
                done += entry.bytes;
                progress(Phase::Copy, done, total);
                continue;
            }
            Err(e) if !is_cross_volume(&e) => return Err(fail("rename", &e)),
            Err(_) => {}
        }
        let temp = staged.new.join(format!("{}.moving", entry.name));
        let copied = (ops.copy)(&from, &temp, &mut |n| {
            done += n;
            progress(Phase::Copy, done, total);
        });
        let verified = match copied {
            Ok(len) if len == entry.bytes && fs::metadata(&temp).is_ok_and(|m| m.len() == entry.bytes) => {
                if entry.sha256.is_empty() {
                    Ok(())
                } else {
                    let mut read = 0u64;
                    sha256_of(&temp, &mut |n| {
                        read += n;
                        progress(Phase::Verify, read, entry.bytes)
                    })
                        .map_err(|e| fail("verify", &e))
                        .and_then(|sum| if sum == entry.sha256 { Ok(()) } else { Err(MoveError::Failed("verify: hash differs".to_string())) })
                }
            }
            Ok(_) => Err(MoveError::Failed("copy: size differs".to_string())),
            Err(e) => Err(fail("copy", &e)),
        };
        if let Err(e) = verified.and_then(|_| fs::rename(&temp, &to).map_err(|e| fail("finish", &e))) {
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
        staged.copied.push(entry.name.clone());
    }
    Ok(())
}

// ---------- Own model files that sit in the folder ----------

// The own models whose file is directly in `dir`, as plain file names.
pub(crate) fn custom_files_in(dir: &Path, list: &[crate::whisper_custom::CustomModel]) -> Vec<String> {
    list.iter().filter_map(|m| file_in(dir, m)).collect()
}

fn file_in(dir: &Path, model: &crate::whisper_custom::CustomModel) -> Option<String> {
    let path = Path::new(&model.path);
    let parent = path.parent()?;
    crate::media_files::path_matches_configured_dir(parent, dir).then_some(())?;
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

// The list after the files named in `moved` went to `new`: the entries keep their name, the path
// (and with it the id) follows the file. Returns the id changes so the chosen model can follow too.
pub(crate) fn rebase_custom(
    list: &[crate::whisper_custom::CustomModel],
    old: &Path,
    new: &Path,
    moved: &[String],
) -> (Vec<crate::whisper_custom::CustomModel>, Vec<(String, String)>) {
    let mut changes = Vec::new();
    let next = list
        .iter()
        .map(|m| match file_in(old, m).filter(|file| moved.iter().any(|n| n.eq_ignore_ascii_case(file))) {
            Some(file) => {
                let path = new.join(file).to_string_lossy().into_owned();
                let id = crate::whisper_custom::id_for_path(&path);
                changes.push((m.id.clone(), id.clone()));
                crate::whisper_custom::CustomModel { id, path, ..m.clone() }
            }
            None => m.clone(),
        })
        .collect();
    (next, changes)
}
