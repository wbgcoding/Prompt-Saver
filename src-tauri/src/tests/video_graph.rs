use crate::export_graph::{av_token, parse_filter_args, parse_graph, validate_export_graph};
use crate::video_graph::{build_graphs, path_arg, EditOp, ExportGraphs, GraphSource};
use serde::Deserialize;
use serde_json::json;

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
    assert!(moving.contains("]scale=100:80,format=rgba,colorchannelmixer=aa="), "{moving}");
    assert!(moving.contains(",loop=loop=-1:size=32767,setpts=PTS-STARTPTS+10.000/TB,trim=end=15.000["), "{moving}");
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
