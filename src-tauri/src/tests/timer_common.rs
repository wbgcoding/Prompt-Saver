use super::*;

// ---- The shared timer thread ----
//
// Real intervals here are hours; every test below injects millisecond ones
// through the same registration call the app uses, so the behaviour under
// test is the scheduling itself and not a production constant.

pub(super) fn wait_until(mut cond: impl FnMut() -> bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    cond()
}

pub(super) const NEVER_AGAIN: Duration = Duration::from_secs(3600);

// Counts the threads this process currently owns, so the "one thread instead
// of one per chore" claim is a measured number rather than an assertion about
// the source.
#[cfg(windows)]
pub(super) mod thread_census {
    #[repr(C)]
    #[derive(Default)]
    struct ThreadEntry32 {
        size: u32,
        usage: u32,
        thread_id: u32,
        owner_pid: u32,
        base_pri: i32,
        delta_pri: i32,
        flags: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> isize;
        fn Thread32First(snap: isize, entry: *mut ThreadEntry32) -> i32;
        fn Thread32Next(snap: isize, entry: *mut ThreadEntry32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
        fn GetCurrentProcessId() -> u32;
    }

    pub fn live_threads() -> usize {
        const SNAP_THREAD: u32 = 0x0000_0004;
        let size = std::mem::size_of::<ThreadEntry32>() as u32;
        unsafe {
            let snap = CreateToolhelp32Snapshot(SNAP_THREAD, 0);
            if snap == -1 {
                return 0;
            }
            let me = GetCurrentProcessId();
            let mut entry = ThreadEntry32 { size, ..Default::default() };
            let mut n = 0usize;
            if Thread32First(snap, &mut entry) != 0 {
                loop {
                    if entry.owner_pid == me {
                        n += 1;
                    }
                    entry.size = size;
                    if Thread32Next(snap, &mut entry) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
            n
        }
    }
}

// Each registered job gets its own dedicated thread on purpose (a hung job
// must not block any other job's timer): so four chores now cost exactly
// four threads, same as four hand-rolled `loop { sleep(); work(); }` threads
// would. This proves the Scheduler is not secretly sharing one thread again.
//
// The census sees every thread in the process, the test harness's own
// included, so each attempt brackets its measurement with a baseline reading
// and only accepts a round where the baseline did not move underneath it.
// A round is also rejected outright when `with_jobs` itself is off by more
// than the four chores: cargo runs every test in this binary concurrently,
// so another test's own thread can start or stop in the narrow window
// between the two `live_threads()` reads even when the before/after
// baseline matches: that used to flake this test under load rather than
// prove anything about the Scheduler.
#[cfg(windows)]
#[test]
pub(super) fn four_chores_cost_four_dedicated_threads() {
    use thread_census::live_threads;
    const CHORES: usize = 4;

    let mut measured = None;
    for _ in 0..40 {
        let before = live_threads();

        let s = Scheduler::start();
        for name in ["one", "two", "three", "four"] {
            s.register_periodic(name, NEVER_AGAIN, NEVER_AGAIN, || {});
        }
        wait_until(|| live_threads() >= before + CHORES, Duration::from_secs(5));
        let with_jobs = live_threads();
        s.shutdown(Duration::from_millis(500));
        wait_until(|| live_threads() <= before, Duration::from_secs(5));
        let after = live_threads();

        if before == after && with_jobs.saturating_sub(before) == CHORES {
            measured = Some((before, with_jobs));
            break;
        }
    }

    let (idle, with_jobs) =
        measured.expect("the process never stayed quiet long enough to count its threads");
    println!("idle threads: {idle} baseline, {with_jobs} with four registered chores");
    assert_eq!(with_jobs - idle, CHORES, "each chore should own its own thread");
}

pub(super) fn wn_notes() -> Vec<WhatsNewSection> {
    parse_release_notes(
        "## Prompt Saver 1.0.0\nfirst\n\n## Prompt Saver 1.1.0\nsecond\n\n## Prompt Saver 2.0.0\nthird\n",
    )
}

// Scans every function of the crate for calls to `callee(` made while a `let x = lock(&state)`
// guard of that function is still alive (panics on one). Returns how many definitions of the
// callee and how many call sites were seen.
pub(super) fn calls_under_store_guard(callee: &str) -> (usize, usize) {
    let call = format!("{callee}(");
    let src = production_sources();
    let code: String = src
        .lines()
        .map(|l| match l.find("//") {
            Some(i) => &l[..i],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n");
    // Every top-level fn start, whatever its visibility or asyncness.
    let mut starts: Vec<usize> = Vec::new();
    let mut off = 0;
    for line in code.split('\n') {
        let rest = line.strip_prefix("pub(crate) ").or_else(|| line.strip_prefix("pub ")).unwrap_or(line);
        if rest.strip_prefix("async ").unwrap_or(rest).starts_with("fn ") {
            starts.push(off);
        }
        off += line.len() + 1;
    }
    let mut checked = 0;
    let mut defs = 0;
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(code.len());
        let body = &code[start..end];
        let head = body.lines().next().unwrap_or("");
        let name = head.split("fn ").nth(1).unwrap_or("?").split(['(', '<']).next().unwrap_or("?").to_string();
        if name == callee {
            defs += 1;
            continue;
        }
        if !body.contains(&call) {
            continue;
        }
        // (guard name, brace depth it was declared at)
        let mut guards: Vec<(String, i32)> = Vec::new();
        let mut depth = 0i32;
        for line in body.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("let ") {
                if rest.contains("= lock(&state)") {
                    let nm = rest.trim_start_matches("mut ").split([' ', ':']).next().unwrap_or("").to_string();
                    guards.push((nm, depth));
                }
            }
            if let Some(arg) = t.strip_prefix("drop(") {
                let nm = arg.trim_end_matches(';').trim_end_matches(')').to_string();
                guards.retain(|(g, _)| *g != nm);
            }
            if t.contains(&call) {
                checked += 1;
                assert!(guards.is_empty(), "{name} calls {callee} while holding the store lock");
            }
            for ch in line.chars() {
                match ch {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        guards.retain(|(_, d)| *d <= depth);
                    }
                    _ => {}
                }
            }
        }
    }
    (defs, checked)
}

pub(super) fn long_child() -> std::process::Command {
    use std::os::windows::process::CommandExt;
    // ping by its full path: a test binary that links native libraries gets a PATH cargo has
    // extended with their build folders, and a lookup through cmd can then fail at once.
    let system_root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut cmd = std::process::Command::new(std::path::Path::new(&system_root).join("System32").join("PING.EXE"));
    cmd.args(["-n", "30", "127.0.0.1"]);
    cmd.stdout(std::process::Stdio::null());
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub(super) fn exits_within(child: &mut std::process::Child, ms: u64) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_millis(ms);
    while std::time::Instant::now() < deadline {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    false
}

pub(super) fn txt_round_trip(text: &str) -> ImportedPrompt {
    let mut p = test_prompt("p");
    p.text = text.to_string();
    let mut data = parse_txt(&to_txt(&[p]));
    assert_eq!(data.prompts.len(), 1, "one block in, one block out: {text:?}");
    data.prompts.remove(0)
}

// A standalone restore in a folder another machine holds locked must be refused
// with exit 3 and leave the store alone (the check used to sit behind the
// restore arm, which returned before reaching it).
pub(super) fn restore_fixture(name: &str) -> (PathBuf, String) {
    let dir = scratch_dir("ddlock", name);
    {
        let live = db_conn_at(&dir).expect("live store");
        live.execute("INSERT INTO meta(key, value) VALUES('marker', 'live')", []).unwrap();
    }
    let backup_name = "2024-01-01_00-00-00".to_string();
    let folder = dir.join("backups").join(&backup_name);
    fs::create_dir_all(&folder).unwrap();
    {
        let snap = db_conn_at(&folder).expect("snapshot store");
        snap.execute("INSERT INTO meta(key, value) VALUES('marker', 'backup')", []).unwrap();
    }
    (dir, backup_name)
}

pub(super) fn marker_of(dir: &Path) -> String {
    let conn = Connection::open(dir.join("data.db")).unwrap();
    conn.query_row("SELECT value FROM meta WHERE key = 'marker'", [], |r| r.get(0)).unwrap()
}

pub(super) fn recall_rects(dpi_for_wishes: f64, dpi_on_screen: f64) -> Vec<Rect> {
    let mut settings = Settings::default();
    for id in ["a", "b", "c"] {
        settings.floating.insert(id.to_string(), Pos::default());
    }
    settings.float_folders.push(FloatFolder {
        id: "f".to_string(),
        name: String::new(),
        pos: Pos::default(),
        scale: 1.0,
        members: vec!["a".to_string(), "b".to_string()],
    });
    let work = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
    let (_ids, wishes) = recall_wishes(&settings, &[], work, dpi_for_wishes);
    let spots = spread_free_positions(&wishes, &[], work);
    // What the windows really occupy: the logical box times the screen's factor.
    let (_ids, real) = recall_wishes(&settings, &[], work, dpi_on_screen);
    spots
        .iter()
        .zip(real.iter())
        .map(|((x, y), r)| Rect { x: *x, y: *y, w: r.w, h: r.h })
        .collect()
}

pub(super) fn any_overlap(rects: &[Rect]) -> bool {
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            if a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5 {
                return true;
            }
        }
    }
    false
}

// A stand-in for ffmpeg that prints nothing and just sleeps, like a real one
// stuck reading a stalled source.
pub(super) fn silent_stub(dir: &Path) -> PathBuf {
    let src = dir.join("stub.rs");
    fs::write(&src, "fn main() { std::thread::sleep(std::time::Duration::from_secs(30)); }").unwrap();
    let exe = dir.join("stub.exe");
    let status = std::process::Command::new("rustc")
        .arg(&src)
        .arg("-o")
        .arg(&exe)
        .arg("-Copt-level=0")
        .status()
        .expect("rustc is on the path while tests run");
    assert!(status.success());
    exe
}

// Alternating pure red and pure blue pixel columns: the hardest case for subsampled chroma.
pub(super) fn red_blue_columns(w: u32, h: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for _y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(if x % 2 == 0 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] });
        }
    }
    rgba
}

// Spread between the red and blue content of the first two decoded pixels (0 = fully smeared).
pub(super) fn red_blue_separation(jpeg: &[u8]) -> i32 {
    let img = image::load_from_memory(jpeg).expect("decode").to_rgba8();
    let a = img.get_pixel(8, 4).0;
    let b = img.get_pixel(9, 4).0;
    (a[0] as i32 - b[0] as i32).abs() + (a[2] as i32 - b[2] as i32).abs()
}

// ---- the command line writes the same data the app does ----

// A real store folder holding one prompt "p1" with text `text`, plus `settings`.
pub(super) fn cli_store_fixture(tag: &str, text: &str, settings: &Settings) -> PathBuf {
    let dir = scratch_dir("ddlock", tag);
    let mut conn = db_conn_at(&dir).expect("store");
    let mut p = backup_import_common::test_prompt("p1");
    p.text = text.to_string();
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &[p], &mut written).expect("seed prompt");
    db_write_settings(&conn, settings).expect("seed settings");
    dir
}

pub(super) fn cli_run(dir: &Path, items: &[&str]) -> i32 {
    let argv: Vec<String> = items.iter().map(|s| s.to_string()).collect();
    let dir = dir.to_path_buf();
    cli::run_standalone_with(move || dir.clone(), &argv, Path::new("."))
}

pub(super) fn cli_versions_of(dir: &Path, id: &str) -> Vec<PromptVersion> {
    db_list_versions(&db_conn_at(dir).expect("store"), id)
}
