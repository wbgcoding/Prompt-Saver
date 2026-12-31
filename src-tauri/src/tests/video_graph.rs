use crate::export_graph::{av_token, parse_filter_args, parse_graph, validate_export_graph};
use crate::video_graph::{build_graphs, path_arg, EditOp, ExportGraphs, GraphSource};
use serde::Deserialize;
use serde_json::json;
use std::os::windows::process::CommandExt;
use std::sync::atomic::Ordering;
use super::rec_conversion::test_ffmpeg;
use super::video_common::{run_editor_export, test_graph_source};
use super::EXPORT_GEN_TEST_LOCK;
use crate::{CopyAudio, ExportRequest, VIDEO_EXPORT_GEN};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    name: String,
    format: String,
    copy_audio: Option<String>,
    source: GraphSource,
    ops: Vec<EditOp>,
    video: Option<String>,
    palette: Option<String>,
    audio: Option<String>,
}

#[test]
fn export_graphs_match_the_editor_corpus_byte_for_byte() {
    let corpus = include_str!("../../../tests/fixtures/video_graph_corpus.json");
    let cases: Vec<Case> = serde_json::from_str(corpus).expect("valid export graph corpus");
    assert!(!cases.is_empty());
    for case in cases {
        let graphs = match case.copy_audio.as_deref() {
            Some("mix") => ExportGraphs::copy_mix(),
            Some("all" | "first") => ExportGraphs::default(),
            None => build_graphs(&case.source, &case.ops, &case.format, "C:/fonts")
                .unwrap_or_else(|error| panic!("{}: {error}", case.name)),
            Some(mode) => panic!("unknown copy mode in corpus: {mode}"),
        };
        assert_eq!(graphs.video, case.video, "{} video", case.name);
        assert_eq!(graphs.palette, case.palette, "{} palette", case.name);
        assert_eq!(graphs.audio, case.audio, "{} audio", case.name);
    }
}

#[test]
fn nested_filter_options_preserve_paths_and_literal_caption_text() {
    for path in [r"C:\Media\plain.mp4", "C:/Media/It's a clip.mp4", "D:/it''s/a'b'c.png", "E:/x/'.png"] {
        let quoted: Vec<_> = format!("'{}'[out]", path_arg(path)).chars().collect();
        let option: Vec<_> = av_token(&quoted, &mut 0, &['[']).chars().collect();
        let mut end = 0;
        assert_eq!(av_token(&option, &mut end, &[':']), path.replace('\\', "/"));
        assert_eq!(end, option.len());
    }

    let source = serde_json::from_value(json!({"durationMs": 1000, "width": 640, "height": 480, "fps": 30})).unwrap();
    for caption in ["   Step 1", "Step 1   ", "  both  ", "a: b", "C:\\x  ", "\t", ""] {
        let op = serde_json::from_value(json!({
            "type": "text", "startMs": 0, "endMs": 1000, "x": 12, "y": 32,
            "fontPx": 18, "color": "#ffffff", "text": caption,
        })).unwrap();
        let video = build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().video.unwrap();
        validate_export_graph(&video, &[], &[]).unwrap();
        let text = parse_graph(&video).unwrap().into_iter().find(|filter| filter.name == "drawtext").unwrap();
        let args = parse_filter_args(&text.args.unwrap());
        assert!(args.iter().any(|(key, value)| key.as_deref() == Some("text") && value == caption), "{caption:?}");
    }
}

#[test]
fn speed_preserves_pitch_with_bounded_tempo_stages() {
    let source = serde_json::from_value(json!({
        "durationMs": 1000, "width": 640, "height": 480, "fps": 30,
        "sys": {"mute": false, "vol": 100},
    })).unwrap();
    for rate in [0.1, 0.13, 0.25, 0.3, 0.49, 0.5, 0.75, 1.3, 1.9, 2.0, 2.01, 3.0, 4.0, 7.7, 10.0] {
        let op = EditOp::Speed { rate, pitch: Some(true) };
        let audio = build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().audio.unwrap();
        let stages: Vec<f64> = parse_graph(&audio).unwrap().into_iter().filter(|filter| filter.name == "atempo")
            .map(|filter| filter.args.unwrap().parse().unwrap()).collect();
        assert!(!stages.is_empty(), "{rate}");
        assert!(stages.iter().all(|stage| (0.4999..=2.0001).contains(stage)), "{rate}: {stages:?}");
        assert!((stages.iter().product::<f64>() / rate - 1.0).abs() < 1e-4, "{rate}: {stages:?}");
    }
}

#[test]
fn an_inserted_clip_is_padded_to_square_pixels_so_concat_accepts_it() {
    // A clip of another aspect ratio leaves a non-square SAR after scale and pad, and concat
    // refuses the mismatch against the recording; setsar=1 after the pad makes them equal.
    let clip = std::env::temp_dir().join(format!("clip-sar-{}.mp4", std::process::id()));
    std::fs::write(&clip, b"x").unwrap();
    let source = serde_json::from_value(json!({"durationMs": 5000, "width": 1920, "height": 1080, "fps": 30})).unwrap();
    let op = serde_json::from_value(json!({
        "type": "clip", "path": clip.to_string_lossy(), "position": "end", "durationMs": 2000, "hasAudio": false,
    })).unwrap();
    let built = build_graphs(&source, &[op], "mp4", "C:/fonts");
    let verdict = built.as_ref().ok().and_then(|g| g.video.as_deref()).map(|video| {
        validate_export_graph(video, &[std::fs::canonicalize(&clip).unwrap()], &[])
    });
    let _ = std::fs::remove_file(&clip);
    let video = built.unwrap().video.unwrap();
    assert!(video.contains("pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,setpts=PTS-STARTPTS"), "{video}");
    verdict.unwrap().unwrap();
}

#[test]
fn an_inserted_section_squares_the_recording_and_pads_an_odd_size() {
    let source = serde_json::from_value(json!({"durationMs": 5000, "width": 641, "height": 361, "fps": 30})).unwrap();
    let op = serde_json::from_value(json!({
        "type": "clip", "path": "C:/media/clip.mp4", "position": "end", "durationMs": 2000, "hasAudio": false,
    })).unwrap();
    let video = build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().video.unwrap();
    assert!(video.contains("setpts=PTS-STARTPTS,setsar=1["), "{video}");
    assert!(video.contains("decrease,format=yuv444p,pad=641:361:(ow-iw)/2:(oh-ih)/2:color=black,format=yuv420p,setsar=1"), "{video}");
}

#[test]
fn a_soft_halo_turns_inward_where_it_would_leave_the_picture() {
    let source = serde_json::from_value(json!({"durationMs": 1000, "width": 640, "height": 480, "fps": 30})).unwrap();
    let frame = |x: u32, y: u32, w: u32, h: u32| json!({
        "type": "frame", "startMs": 0, "endMs": 1000, "rect": {"x": x, "y": y, "w": w, "h": h},
        "opacity": 100, "color": "#ff0000", "thickness": 4, "style": "soft",
    });
    let crop = json!({"type": "crop", "rect": {"x": 100, "y": 100, "w": 200, "h": 200}});
    for (ops, halo) in [
        (vec![frame(0, 0, 640, 480)], "drawbox=x=4:y=4:w=632:h=472:"),
        (vec![frame(12, 12, 616, 456)], "drawbox=x=0:y=0:w=640:h=480:"),
        (vec![frame(100, 100, 200, 200), crop], "drawbox=x=104:y=104:w=192:h=192:"),
    ] {
        let ops: Vec<EditOp> = serde_json::from_value(serde_json::Value::Array(ops)).unwrap();
        let video = build_graphs(&source, &ops, "mp4", "C:/fonts").unwrap().video.unwrap();
        assert!(video.contains(halo), "{halo}: {video}");
    }
}

#[test]
fn the_sound_of_a_video_overlay_fades_with_the_export() {
    let source = serde_json::from_value(json!({"durationMs": 5000, "width": 640, "height": 480, "fps": 30})).unwrap();
    let ops: Vec<EditOp> = serde_json::from_value(json!([
        {"type": "fade", "inMs": 0, "outMs": 1000},
        {
            "type": "video", "startMs": 0, "endMs": 5000, "rect": {"x": 0, "y": 0, "w": 100, "h": 50},
            "opacity": 100, "path": "C:/media/over.mp4", "videoDurationMs": 5000, "hasAudio": true, "volume": 100,
        },
    ])).unwrap();
    let audio = build_graphs(&source, &ops, "mp4", "C:/fonts").unwrap().audio.expect("the overlay sound is mixed");
    let fade = audio.find("afade=t=out").expect("the overlay sound fades out");
    assert!(audio.find("amovie=").unwrap() < fade, "the fade follows the overlay chain: {audio}");
    assert!(audio.find("volume=1.00").unwrap() < fade, "{audio}");
    assert!(audio.ends_with("[aout]"), "{audio}");
}

#[test]
fn pressed_keys_cost_one_filter_pair_per_row_and_key_however_often_they_are_pressed() {
    // Two keys taking turns in one row: the filter count must not follow the press count.
    let events: Vec<_> = (0..600)
        .flat_map(|i| [
            json!({"vk": 65 + i % 2, "t_ms": i * 100, "down": true}),
            json!({"vk": 65 + i % 2, "t_ms": i * 100 + 20, "down": false}),
        ])
        .collect();
    let source = serde_json::from_value(json!({
        "durationMs": 60000, "width": 640, "height": 480, "fps": 30,
        "keySidecar": {"hold_ms": 10, "events": events},
    })).unwrap();
    let op = serde_json::from_value(json!({
        "type": "keys", "startMs": 0, "endMs": 60000, "rect": {"x": 0, "y": 0, "w": 200, "h": 30},
        "opacity": 100, "preset": "pressed", "color": "#ffffff", "activeColor": "#000000",
    })).unwrap();
    let video = build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().video.unwrap();
    assert_eq!(video.matches("drawbox=").count(), 2, "one box per key");
    assert_eq!(video.matches("drawtext=").count(), 2, "one caption per key");
    assert_eq!(video.matches("between(t,").count(), 1200, "every press stays in both filters of its key");
}

// A recording with non-square pixels keeps them: the inserted section is fitted into the shape the
// recording is shown in, instead of the recording being relabelled as square.
#[test]
fn an_inserted_section_keeps_the_pixel_aspect_of_the_recording() {
    let clip = std::env::temp_dir().join(format!("clip-aspect-{}.mp4", std::process::id()));
    std::fs::write(&clip, b"x").unwrap();
    let graph = |sar: serde_json::Value| {
        let source = serde_json::from_value(json!({"durationMs": 5000, "width": 1440, "height": 1080, "fps": 30, "sar": sar})).unwrap();
        let op = serde_json::from_value(json!({
            "type": "clip", "path": clip.to_string_lossy(), "position": "end", "durationMs": 2000, "hasAudio": false,
        })).unwrap();
        build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().video.unwrap()
    };
    let video = graph(json!([4, 3]));
    assert!(video.contains("setpts=PTS-STARTPTS,setsar=4/3:max=65535["), "{video}");
    assert!(video.contains("scale=iw*sar:ih,scale=1920:1080:force_original_aspect_ratio=decrease,pad=1920:1080:(ow-iw)/2:(oh-ih)/2:color=black,scale=1440:1080,setsar=4/3:max=65535,setpts=PTS-STARTPTS"), "{video}");
    validate_export_graph(&video, &[std::fs::canonicalize(&clip).unwrap()], &[]).unwrap();
    let square = graph(serde_json::Value::Null);
    assert_eq!(graph(json!([1, 1])), square);
    // The section itself may have non-square pixels, so it is stretched in a square recording too.
    assert!(square.contains("scale=iw*sar:ih,scale=1440:1080:force_original_aspect_ratio=decrease"), "{square}");
    let _ = std::fs::remove_file(&clip);
}

fn image_overlay_graph(extra: serde_json::Value) -> String {
    let source = serde_json::from_value(json!({"durationMs": 20000, "width": 640, "height": 480, "fps": 30})).unwrap();
    let mut op = json!({
        "type": "image", "startMs": 10000, "endMs": 15000, "path": "C:/media/a.gif",
        "rect": {"x": 10, "y": 20, "w": 100, "h": 80},
    });
    op.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let op = serde_json::from_value(op).unwrap();
    build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().video.unwrap()
}

#[test]
fn a_still_picture_keeps_its_chain_and_a_moving_one_loops_from_its_start() {
    let still = image_overlay_graph(json!({}));
    assert_eq!(image_overlay_graph(json!({"rotQuarters": 0, "animated": false})), still);
    assert!(still.contains("]trim=end=15.000,scale=100:80,format=rgba,colorchannelmixer=aa="), "{still}");
    assert!(!still.contains("loop") && !still.contains("transpose"), "{still}");
    let moving = image_overlay_graph(json!({"animated": true}));
    // The loop holds the frames of the file, not the scaled ones.
    let looped = "]loop=loop=-1:size=32767,setpts=PTS-STARTPTS+10.000/TB,trim=end=15.000,scale=100:80,format=rgba,";
    assert!(moving.contains(looped), "{moving}");
    assert!(!moving.contains("]trim=end="), "{moving}");
}

#[test]
fn a_turned_picture_is_righted_before_it_is_scaled() {
    let graph = image_overlay_graph(json!({"rotQuarters": 3}));
    let turn = graph.find("transpose=clock").expect("turned");
    assert!(turn < graph.find("scale=100:80").unwrap(), "{graph}");
}

// A palette made and applied in one graph holds every frame in memory until the last one is in.
#[test]
fn a_gif_graph_never_makes_and_applies_the_palette_at_once() {
    let source: GraphSource = serde_json::from_value(json!({"durationMs": 5000, "width": 1280, "height": 720, "fps": 30})).unwrap();
    let built = build_graphs(&source, &[], "gif", "C:/fonts").unwrap();
    let video = built.video.unwrap();
    assert!(video.contains("paletteuse") && !video.contains("palettegen"), "{video}");
}

fn run_ffmpeg(ffmpeg: &std::path::Path, args: &[&str], out: &std::path::Path) -> String {
    let done = crate::ffmpeg::output_in_job(
        std::process::Command::new(ffmpeg).args(["-y", "-hide_banner", "-nostdin"]).args(args).arg(out)
            .creation_flags(crate::CREATE_NO_WINDOW),
        std::time::Duration::from_secs(120),
    )
    .expect("could not run ffmpeg");
    let log = String::from_utf8_lossy(&done.stderr).into_owned();
    assert!(done.status.success(), "{log}");
    log
}

// Where the sound stops being silent and where the picture stops being black, in seconds.
fn sound_and_picture_start(ffmpeg: &std::path::Path, file: &std::path::Path) -> (f64, f64) {
    let log = run_ffmpeg(
        ffmpeg,
        &["-i", file.to_str().unwrap(), "-af", "silencedetect=n=-40dB:d=0.3", "-vf", "blackdetect=d=0.3:pix_th=0.15", "-f", "null"],
        std::path::Path::new("-"),
    );
    let first = |key: &str| -> f64 {
        let tail = log.split(key).nth(1).unwrap_or_else(|| panic!("no {key} in {log}"));
        tail.split_whitespace().next().unwrap().parse().unwrap()
    };
    (first("silence_end: "), first("black_end:"))
}

#[test]
fn sound_and_picture_stay_together_when_a_track_starts_late_or_ends_early() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-synctest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let make = |name: &str, args: &[&str]| {
        let out = dir.join(name);
        let mut all = args.to_vec();
        all.extend(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"]);
        run_ffmpeg(&ffmpeg, &all, &out);
        out
    };
    let export = |name: &str, src: &std::path::Path, ops: serde_json::Value, duration_ms: u64| {
        let dest = dir.join(name);
        let mut req = ExportRequest {
            draft: None,
            src_path: src.to_string_lossy().to_string(),
            dest_path: dest.to_string_lossy().to_string(),
            ops: serde_json::from_value(ops).unwrap(),
            source: test_graph_source(duration_ms, 64, 64, true),
            lossless_copy: false,
            copy_audio: CopyAudio::All,
            lossless_quality: false,
            format: "mp4".to_string(),
            video_kbps: Some(1000),
            trim_start_ms: None,
            trim_end_ms: None,
            total_ms: 60_000,
            run: String::new(),
            after: Default::default(),
        };
        let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        req.measure_sections(&ffmpeg);
        run_editor_export(&ffmpeg, src, &dest, &req, my_gen, |_| {}).expect("the export succeeds");
        sound_and_picture_start(&ffmpeg, &dest)
    };
    let together = |what: &str, (sound, picture): (f64, f64), at: f64| {
        assert!((sound - picture).abs() <= 0.08 && (picture - at).abs() <= 0.1, "{what}: sound at {sound}, picture at {picture}, both belong at {at}");
    };
    let clip = |path: &std::path::Path, position: &str, duration_ms: u64| {
        json!({"type": "clip", "path": path, "position": position, "durationMs": duration_ms, "hasAudio": true})
    };

    // The sound track starts at 2 s; tone and white picture both belong at 3 s.
    let late = make("late.mp4", &[
        "-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=6,drawbox=c=white:t=fill:enable='gte(t,3)'",
        "-itsoffset", "2", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3,adelay=1000:all=1",
    ]);
    together("late sound", export("late-out.mp4", &late, json!([{"type": "fade", "inMs": 0, "outMs": 500}]), 6000), 3.0);

    // The same file as a section in front of a silent black recording.
    let dark = make("dark.mp4", &["-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=1", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=1", "-t", "1"]);
    together("late section sound", export("late-section-out.mp4", &dark, json!([clip(&late, "start", 6000)]), 1000), 3.0);

    // The recording's sound ends at 4 of 8 s; a section appended at the end belongs at 8 s.
    let short = make("short.mp4", &["-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=8", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=4"]);
    let white = make("white.mp4", &["-f", "lavfi", "-i", "color=c=white:s=64x64:r=15:d=2", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=2"]);
    together("short sound", export("short-out.mp4", &short, json!([clip(&white, "end", 2000)]), 8000), 8.0);
    // With 1 to 6 s cut out, the last piece lies wholly behind the end of the sound.
    let cut = json!([{"type": "cut", "startMs": 1000, "endMs": 6000}, clip(&white, "end", 2000)]);
    together("piece without sound", export("cut-out.mp4", &short, cut, 8000), 3.0);

    // A section of 2 s picture and 4 s sound in front: the recording belongs at 4 s.
    let section = make("section.mp4", &["-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=2", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=4"]);
    let main = make("main.mp4", &["-f", "lavfi", "-i", "color=c=white:s=64x64:r=15:d=3", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3"]);
    together("short section picture", export("section-out.mp4", &main, json!([clip(&section, "start", 4000)]), 3000), 4.0);

    // The recording's picture ends at 2 s, its sound at 4 s: the appended section belongs at 4 s.
    let frozen = make("frozen.mp4", &["-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=2", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=4"]);
    together("short recording picture", export("frozen-out.mp4", &frozen, json!([clip(&white, "end", 2000)]), 4000), 4.0);

    // The picture track starts at 2 s; white picture and tone both belong at 3 s.
    let offset = make("offset.mp4", &[
        "-itsoffset", "2", "-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=4,drawbox=c=white:t=fill:enable='gte(t,1)'",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3,adelay=3000:all=1",
    ]);
    together("late picture", export("offset-out.mp4", &offset, json!([{"type": "fade", "inMs": 0, "outMs": 500}]), 6000), 3.0);

    // The sound of a section starts 2 s into it; the recording behind it still belongs at 4 s.
    let quiet = make("quiet.mp4", &[
        "-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=4",
        "-itsoffset", "2", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=2",
    ]);
    together("late section track", export("quiet-out.mp4", &main, json!([clip(&quiet, "start", 4000)]), 3000), 4.0);

    // The picture track of a section starts 2 s into it.
    together("late section picture", export("late-picture-out.mp4", &dark, json!([clip(&offset, "start", 6000)]), 1000), 3.0);

    // A section file whose clock starts at 5 s instead of zero.
    let shifted = dir.join("shifted.mkv");
    run_ffmpeg(&ffmpeg, &["-i", late.to_str().unwrap(), "-c", "copy", "-output_ts_offset", "5"], &shifted);
    together("section with a shifted clock", export("shifted-out.mp4", &dark, json!([clip(&shifted, "start", 6000)]), 1000), 3.0);

    // The same files laid over a silent black recording: their sound keeps its place against
    // their own picture.
    let black = make("black.mp4", &["-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=6", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=6", "-t", "6"]);
    let overlay = |path: &std::path::Path| json!([{
        "type": "video", "startMs": 0, "endMs": 6000, "rect": {"x": 0, "y": 0, "w": 64, "h": 64},
        "opacity": 100, "path": path, "videoDurationMs": 6000, "hasAudio": true, "volume": 100,
    }]);
    together("late overlay sound", export("late-overlay-out.mp4", &black, overlay(&late), 6000), 3.0);
    together("overlay with a shifted clock", export("shifted-overlay-out.mp4", &black, overlay(&shifted), 6000), 3.0);
    let _ = std::fs::remove_dir_all(&dir);
}

// A dark 4 s recording with silent sound, the background the overlay tests lay a clip on.
fn overlay_background(ffmpeg: &std::path::Path, dir: &std::path::Path) -> std::path::PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let out = dir.join("black.mp4");
    run_ffmpeg(ffmpeg, &[
        "-f", "lavfi", "-i", "color=c=black:s=64x64:r=15:d=4", "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=4",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-t", "4",
    ], &out);
    out
}

// Lays a file over the background for the whole 4 s and returns the exported video.
fn export_over(
    ffmpeg: &std::path::Path, dir: &std::path::Path, name: &str, overlay: &std::path::Path, file_ms: u64, looping: bool,
) -> std::path::PathBuf {
    let src = dir.join("black.mp4");
    let dest = dir.join(name);
    let mut req = ExportRequest {
        draft: None,
        src_path: src.to_string_lossy().to_string(),
        dest_path: dest.to_string_lossy().to_string(),
        ops: serde_json::from_value(json!([{
            "type": "video", "startMs": 0, "endMs": 4000, "rect": {"x": 0, "y": 0, "w": 64, "h": 64}, "opacity": 100,
            "path": overlay, "videoDurationMs": file_ms, "hasAudio": true, "volume": 100, "loop": looping,
        }])).unwrap(),
        source: test_graph_source(4000, 64, 64, true),
        lossless_copy: false,
        copy_audio: CopyAudio::All,
        lossless_quality: false,
        format: "mp4".to_string(),
        video_kbps: Some(1000),
        trim_start_ms: None,
        trim_end_ms: None,
        total_ms: 60_000,
        run: String::new(),
        after: Default::default(),
    };
    let _gen = EXPORT_GEN_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let my_gen = VIDEO_EXPORT_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    req.measure_sections(ffmpeg);
    run_editor_export(ffmpeg, &src, &dest, &req, my_gen, |_| {}).expect("the export succeeds");
    dest
}

fn decode(ffmpeg: &std::path::Path, file: &std::path::Path, args: &[&str]) -> Vec<u8> {
    let out = file.with_extension("raw");
    let mut all = vec!["-i", file.to_str().unwrap()];
    all.extend_from_slice(args);
    run_ffmpeg(ffmpeg, &all, &out);
    std::fs::read(out).unwrap()
}

// The loudness of each tenth of a second.
fn sound_levels(ffmpeg: &std::path::Path, file: &std::path::Path) -> Vec<f64> {
    let pcm = decode(ffmpeg, file, &["-vn", "-ac", "1", "-ar", "48000", "-f", "f32le"]);
    let samples: Vec<f64> = pcm.as_chunks::<4>().0.iter().map(|b| f64::from(f32::from_le_bytes(*b))).collect();
    samples.as_chunks::<4800>().0.iter().map(|part| (part.iter().map(|s| s * s).sum::<f64>() / 4800.0).sqrt()).collect()
}

#[test]
fn a_repeating_overlay_is_heard_in_every_pass() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-repeatsound-{}", std::process::id()));
    overlay_background(&ffmpeg, &dir);
    // 1 s of picture in every case; the tone starts late, outlasts the picture or ends early.
    for (name, late, tone_s, heard) in [("late", "0.5", "0.4", (5, 9)), ("long", "0", "1.6", (0, 10)), ("short", "0", "0.4", (0, 4))] {
        let clip = dir.join(format!("{name}.mp4"));
        let tone = format!("sine=frequency=440:sample_rate=48000:duration={tone_s}");
        run_ffmpeg(&ffmpeg, &[
            "-f", "lavfi", "-i", "color=c=white:s=64x64:r=15:d=1", "-itsoffset", late, "-f", "lavfi", "-i", &tone,
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
        ], &clip);
        let file_ms = if name == "long" { 1600 } else { 1000 };
        let levels = sound_levels(&ffmpeg, &export_over(&ffmpeg, &dir, &format!("{name}-out.mp4"), &clip, file_ms, true));
        for pass in 0..4 {
            // The tenth at each edge of the tone holds the codec's ramp.
            for tenth in 0..10 {
                let level = levels[pass * 10 + tenth];
                if tenth > heard.0 && tenth + 1 < heard.1 {
                    assert!(level > 0.05, "{name}: silent in pass {pass} at tenth {tenth}: {levels:?}");
                } else if tenth + 1 < heard.0 || tenth > heard.1 {
                    assert!(level < 0.01, "{name}: sound in pass {pass} at tenth {tenth}: {levels:?}");
                }
            }
        }
        if name == "late" {
            let once = sound_levels(&ffmpeg, &export_over(&ffmpeg, &dir, "once-out.mp4", &clip, file_ms, false));
            assert!(once[6] > 0.05 && once[7] > 0.05, "{once:?}");
            assert!(once[..4].iter().chain(&once[11..]).all(|level| *level < 0.01), "{once:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// The mean brightness of each 64x64 frame.
fn frame_levels(ffmpeg: &std::path::Path, file: &std::path::Path) -> Vec<i64> {
    let gray = decode(ffmpeg, file, &["-an", "-fps_mode", "passthrough", "-pix_fmt", "gray", "-f", "rawvideo"]);
    gray.as_chunks::<4096>().0.iter().map(|frame| frame.iter().map(|&p| i64::from(p)).sum::<i64>() / 4096).collect()
}

#[test]
fn a_repeating_overlay_moves_in_every_pass() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-repeatpicture-{}", std::process::id()));
    overlay_background(&ffmpeg, &dir);
    // 1 s that brightens frame by frame, with sound that outlasts it.
    let clip = dir.join("ramp.mp4");
    run_ffmpeg(&ffmpeg, &[
        "-f", "lavfi", "-i", "nullsrc=s=64x64:r=15:d=1,geq=lum=N*16:cb=128:cr=128",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=1.4",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
    ], &clip);
    let frames = frame_levels(&ffmpeg, &export_over(&ffmpeg, &dir, "ramp-out.mp4", &clip, 1400, true));
    assert_eq!(frames.len(), 60, "{frames:?}");
    assert!(frames[14] - frames[0] > 150, "{frames:?}");
    for (i, level) in frames.iter().enumerate() {
        assert!((level - frames[i % 15]).abs() <= 6, "frame {i} differs from the first pass: {frames:?}");
    }
    let once = frame_levels(&ffmpeg, &export_over(&ffmpeg, &dir, "ramp-once.mp4", &clip, 1400, false));
    for i in 0..15 {
        assert!((once[i] - frames[i]).abs() <= 6, "{once:?}");
    }
    // Without repeat the overlay shows for the file's 1.4 s: its last picture stands, then it is gone.
    assert!(once[15..20].iter().all(|level| (level - once[14]).abs() <= 6), "{once:?}");
    assert!(once[23..].iter().all(|level| *level < 30), "{once:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_overlay_picture_that_starts_late_in_its_file_shows_late() {
    let Some(ffmpeg) = test_ffmpeg() else { return };
    let dir = std::env::temp_dir().join(format!("ps-latepicture-{}", std::process::id()));
    overlay_background(&ffmpeg, &dir);
    // The sound starts at once, the white picture 0.4 s later and lasts 0.6 s.
    let clip = dir.join("late.mp4");
    run_ffmpeg(&ffmpeg, &[
        "-itsoffset", "0.4", "-f", "lavfi", "-i", "color=c=white:s=64x64:r=15:d=0.6",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=1",
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac",
    ], &clip);
    let once = frame_levels(&ffmpeg, &export_over(&ffmpeg, &dir, "once.mp4", &clip, 1000, false));
    assert!(once[..5].iter().all(|level| *level < 30), "white too early: {once:?}");
    assert!(once[7..15].iter().all(|level| *level > 200), "{once:?}");
    // Repeating, each pass keeps the file's 1 s: before its picture the last frame stands.
    let repeated = export_over(&ffmpeg, &dir, "repeated.mp4", &clip, 1000, true);
    let frames = frame_levels(&ffmpeg, &repeated);
    assert!(frames[..5].iter().all(|level| *level < 30), "white too early: {frames:?}");
    assert!(frames[7..].iter().all(|level| *level > 200), "{frames:?}");
    let levels = sound_levels(&ffmpeg, &repeated);
    assert!([2, 12, 22, 32, 37].iter().all(|&tenth| levels[tenth] > 0.05), "{levels:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// Without it drawtext puts the top of the tallest letter of each text at y, so captions of
// different letters stand on different lines.
#[test]
fn every_caption_at_a_fixed_place_starts_at_the_font_ascent() {
    let source = serde_json::from_value(json!({
        "durationMs": 5000, "width": 640, "height": 480, "fps": 30,
        "keySidecar": {"hold_ms": 100, "events": [{"vk": 190, "t_ms": 100, "down": true}, {"vk": 190, "t_ms": 200, "down": false}]},
    })).unwrap();
    let ops: Vec<EditOp> = serde_json::from_value(json!([
        {"type": "text", "startMs": 0, "endMs": 5000, "x": 20, "y": 40, "text": "x", "fontPx": 40, "color": "#ffffff", "back": "none"},
        {
            "type": "keys", "startMs": 0, "endMs": 5000, "rect": {"x": 0, "y": 100, "w": 200, "h": 30},
            "opacity": 100, "preset": "pressed", "color": "#ffffff", "activeColor": "#000000",
        },
    ])).unwrap();
    let video = build_graphs(&source, &ops, "mp4", "C:/fonts").unwrap().video.unwrap();
    assert_eq!(video.matches("drawtext=").count(), 2, "{video}");
    assert_eq!(video.matches(":y_align=font:").count(), 2, "{video}");
}

#[test]
fn an_overlay_opening_in_front_of_the_trim_starts_behind_the_inserted_clip() {
    let source = serde_json::from_value(json!({"durationMs": 20000, "width": 640, "height": 480, "fps": 30})).unwrap();
    let ops: Vec<EditOp> = serde_json::from_value(json!([
        {"type": "trim", "startMs": 5000, "endMs": 20000},
        {"type": "clip", "path": "C:/x/clip.mp4", "position": "start", "durationMs": 3000, "atMs": 0, "missing": false, "hasAudio": false},
        {"type": "text", "startMs": 0, "endMs": 9000, "x": 12, "y": 32, "fontPx": 18, "color": "#ffffff", "text": "hi"},
    ])).unwrap();
    let video = build_graphs(&source, &ops, "mp4", "C:/fonts").unwrap().video.unwrap();
    assert!(video.contains("between(t,3.000,7.000)") || video.contains("between(t\\,3.000\\,7.000)"), "{video}");
}

// The preview covers the frame on screen, so the export has to cover that whole frame too, and not
// only the frames that start after the mark.
#[test]
fn pixelate_starts_with_the_frame_that_holds_the_mark() {
    let window = |start: f64, end: f64, extra: Option<serde_json::Value>| {
        let source = serde_json::from_value(json!({"durationMs": 5000, "width": 640, "height": 480, "fps": 30})).unwrap();
        let mut ops: Vec<EditOp> = vec![serde_json::from_value(json!({
            "type": "pixelate", "startMs": start, "endMs": end, "rect": {"x": 0, "y": 0, "w": 64, "h": 64}, "blockPx": 16,
        })).unwrap()];
        ops.extend(extra.map(|op| serde_json::from_value(op).unwrap()));
        let video = build_graphs(&source, &ops, "mp4", "C:/fonts").unwrap().video.unwrap();
        video.split("between(t,").nth(1).unwrap().split(')').next().unwrap().to_owned()
    };
    // Frame 2 starts at 66.667 ms, which rounds up to 0.067.
    assert_eq!(window(66.667, 133.333, None), "0.066,0.133");
    assert_eq!(window(80.0, 133.333, None), "0.066,0.133");
    assert_eq!(window(0.0, 1000.0, None), "0.000,1.000");
    // A trim from 10 ms keeps frame 1 on as the first: the frame marked at 149 ms is shown at 100 ms.
    assert_eq!(window(149.0, 1000.0, Some(json!({"type": "trim", "startMs": 10, "endMs": 5000}))), "0.099,0.990");
    assert_eq!(window(66.667, 133.333, Some(json!({"type": "speed", "rate": 2.0}))), "0.032,0.067");
}

#[test]
fn key_captions_name_every_key_and_follow_the_keyboard_layout() {
    let keys = [(0x5b, "Win"), (0x61, "Num 1"), (0x21, "PgUp"), (0x24, "Home"), (0x2d, "Ins"), (0xc0, "Ö"), (0xdb, "ß"), (0xe2, "<"), (0xba, ";")];
    for (vk, caption) in keys {
        let source = serde_json::from_value(json!({
            "durationMs": 1000, "width": 640, "height": 480, "fps": 30,
            "keySidecar": {"hold_ms": 100, "events": [{"vk": vk, "t_ms": 0, "down": true}]},
            "keyChars": {"Backquote": "ö", "BracketLeft": "ß", "Oem102": "<"},
        })).unwrap();
        let op = serde_json::from_value(json!({
            "type": "keys", "startMs": 0, "endMs": 1000, "rect": {"x": 0, "y": 0, "w": 200, "h": 30},
            "opacity": 100, "preset": "pressed", "color": "#ffffff", "activeColor": "#000000",
        })).unwrap();
        let video = build_graphs(&source, &[op], "mp4", "C:/fonts").unwrap().video.unwrap();
        let text = parse_graph(&video).unwrap().into_iter().find(|filter| filter.name == "drawtext").unwrap();
        let args = parse_filter_args(&text.args.unwrap());
        assert!(args.iter().any(|(key, value)| key.as_deref() == Some("text") && value == caption), "{vk}: {video}");
    }
}
