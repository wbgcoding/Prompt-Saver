// Pure helpers: the export filter graph.
use super::*;
use super::format_helpers_common::*;

#[test]
fn the_token_reader_skips_leading_blanks_and_trims_trailing_ones() {
    assert_eq!(token_of("  \t\n a b \r", &[':']).0, "a b");
    assert_eq!(token_of("", &[':']), (String::new(), 0));
    assert_eq!(token_of("   ", &[':']).0, "");
}

#[test]
fn the_token_reader_stops_at_an_unquoted_terminator() {
    assert_eq!(token_of("a:b", &[':']), ("a".to_string(), 1));
    assert_eq!(token_of("ab,cd", &[',', ';']), ("ab".to_string(), 2));
    assert_eq!(token_of(":x", &[':']), (String::new(), 0));
}

#[test]
fn the_token_reader_honours_backslash_escapes() {
    assert_eq!(token_of("a\\:b", &[':']), ("a:b".to_string(), 4));
    assert_eq!(token_of("a\\\\b", &[':']).0, "a\\b");
    assert_eq!(token_of("a\\ ", &[':']).0, "a ", "an escaped blank is not trimmed");
    assert_eq!(token_of("a\\'b", &[':']).0, "a'b");
}

#[test]
fn the_token_reader_keeps_a_lone_trailing_backslash() {
    assert_eq!(token_of("ab\\", &[':']).0, "ab\\");
    assert_eq!(token_of("\\", &[':']).0, "\\");
}

#[test]
fn the_token_reader_keeps_quoted_text_literally() {
    assert_eq!(token_of("'a:b'", &[':']), ("a:b".to_string(), 5));
    assert_eq!(token_of("'a b '", &[':']).0, "a b ", "quoted blanks are not trimmed");
    assert_eq!(token_of("a'b c'd", &[':']).0, "ab cd");
    assert_eq!(token_of("'a\\b'", &[':']).0, "a\\b", "a backslash inside quotes is literal");
    assert_eq!(token_of("''", &[':']).0, "");
}

#[test]
fn the_token_reader_takes_an_unterminated_quote_to_the_end() {
    assert_eq!(token_of("'abc", &[':']), ("abc".to_string(), 4));
    assert_eq!(token_of("'abc  ", &[':']).0, "abc", "without a closing quote the tail is trimmed");
}

#[test]
fn the_token_reader_handles_unicode_and_newlines_inside_the_token() {
    assert_eq!(token_of("caf\u{e9}\u{1f600}:x", &[':']).0, "caf\u{e9}\u{1f600}");
    assert_eq!(token_of("a\nb", &[':']).0, "a\nb");
}

#[test]
fn a_single_filter_graph_has_a_name_and_no_arguments() {
    let g = parse_graph("null").unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].name, "null");
    assert_eq!(g[0].args, None);
}

#[test]
fn a_chain_is_split_at_commas_and_semicolons() {
    let g = parse_graph("scale=1280:720,fps=30;null").unwrap();
    assert_eq!(g.len(), 3);
    assert_eq!((g[0].name.as_str(), g[0].args.as_deref()), ("scale", Some("1280:720")));
    assert_eq!((g[1].name.as_str(), g[1].args.as_deref()), ("fps", Some("30")));
    assert_eq!((g[2].name.as_str(), g[2].args.as_deref()), ("null", None));
}

#[test]
fn link_labels_around_filters_are_skipped() {
    assert_eq!(graph_names("[0:v]trim=start=0:end=5,setpts=PTS-STARTPTS[v0];[v0]null[vout]"), ["trim", "setpts", "null"]);
    assert_eq!(graph_names("[a][b]concat=n=2[c]"), ["concat"]);
    assert_eq!(graph_names(" [a] \n null "), ["null"]);
}

#[test]
fn an_unterminated_link_label_is_an_error() {
    assert_eq!(parse_graph("[0:v").err().as_deref(), Some("unterminated link label"));
    assert_eq!(parse_graph("null[abc").err().as_deref(), Some("unterminated link label"));
    assert_eq!(parse_graph("[").err().as_deref(), Some("unterminated link label"));
}

#[test]
fn a_stray_closing_bracket_after_arguments_is_an_error() {
    assert_eq!(parse_graph("a=b]").err().as_deref(), Some("unexpected character in the graph"));
}

#[test]
fn an_empty_graph_is_one_nameless_filter() {
    let g = parse_graph("").unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].name, "");
    assert_eq!(g[0].args, None);
    assert_eq!(graph_names("null,"), ["null", ""]);
}

#[test]
fn filter_arguments_are_unescaped_once() {
    let g = parse_graph("drawtext='a,b':x=1").unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].args.as_deref(), Some("a,b:x=1"));
    let g = parse_graph("a=b\\,c").unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].args.as_deref(), Some("b,c"));
}

#[test]
fn a_filter_name_keeps_its_instance_label_and_blanks_are_trimmed() {
    assert_eq!(graph_names("scale@s1=2:2"), ["scale@s1"]);
    assert_eq!(graph_names(" null , fps=1 "), ["null", "fps"]);
    let g = parse_graph(" fps = 1 ").unwrap();
    assert_eq!(g[0].name, "fps");
    assert_eq!(g[0].args.as_deref(), Some("1"));
}

#[test]
fn a_filter_with_an_empty_argument_string_has_empty_arguments() {
    let g = parse_graph("null=").unwrap();
    assert_eq!(g[0].args.as_deref(), Some(""));
}

#[test]
fn an_option_key_is_a_plain_run_ending_at_the_equals_sign() {
    assert_eq!(key_of("key=val"), (Some("key".to_string()), 4));
    assert_eq!(key_of(" key = val"), (Some("key".to_string()), 6));
    assert_eq!(key_of("a-b_c.d/e=1").0.as_deref(), Some("a-b_c.d/e"));
    assert_eq!(key_of("/file=x").0.as_deref(), Some("/file"));
    assert_eq!(key_of("a==").1, 2);
}

#[test]
fn a_token_that_is_not_a_key_leaves_the_position_alone() {
    for s in ["", "abc", "=1", " =1", "C\\:/x=1", "a b=1", "a:b=1", "a'b=1", "k\u{e9}y=1"] {
        assert_eq!(key_of(s), (None, 0), "{s:?} is a positional value");
    }
}

#[test]
fn filter_options_split_at_unescaped_colons() {
    assert!(parse_filter_args("").is_empty());
    assert_eq!(parse_filter_args("1280:720"), [pos("1280"), pos("720")]);
    assert_eq!(parse_filter_args("w=1:h=2"), [kv("w", "1"), kv("h", "2")]);
    assert_eq!(parse_filter_args("x:y=2"), [pos("x"), kv("y", "2")]);
    assert_eq!(parse_filter_args(" w = 5 "), [kv("w", "5")]);
}

#[test]
fn a_windows_path_with_an_escaped_drive_colon_is_one_positional_value() {
    assert_eq!(parse_filter_args("C\\:/clips/a=b.mp4"), [pos("C:/clips/a=b.mp4")]);
}

#[test]
fn quoted_and_escaped_option_values_may_hold_colons_and_equals_signs() {
    assert_eq!(parse_filter_args("text='hello: world':x=1"), [kv("text", "hello: world"), kv("x", "1")]);
    assert_eq!(parse_filter_args("t=a\\=b"), [kv("t", "a=b")]);
}

#[test]
fn empty_option_slots_are_kept_and_a_trailing_colon_adds_nothing() {
    assert_eq!(parse_filter_args("a="), [kv("a", "")]);
    assert_eq!(parse_filter_args("a:"), [pos("a")]);
    assert_eq!(parse_filter_args("a::b"), [pos("a"), pos(""), pos("b")]);
    assert_eq!(parse_filter_args(":"), [pos("")]);
}

#[test]
fn a_movie_source_is_one_path_with_an_optional_numeric_loop() {
    assert_eq!(movie_source_path(Some("a.mp4")).as_deref(), Some("a.mp4"));
    assert_eq!(movie_source_path(Some("filename=a.mp4")).as_deref(), Some("a.mp4"));
    assert_eq!(movie_source_path(Some("a.mp4:loop=2")).as_deref(), Some("a.mp4"));
    assert_eq!(movie_source_path(Some("loop=3:filename=a.mp4")).as_deref(), Some("a.mp4"));
}

#[test]
fn a_movie_source_with_any_other_shape_is_refused() {
    assert_eq!(movie_source_path(None), None);
    for bad in [
        "",
        "filename=",
        "loop=2",
        "a.mp4:loop=x",
        "a.mp4:loop=",
        "a.mp4:loop=-1",
        "a.mp4:format_name=lavfi",
        "a.mp4:b.mp4",
        "loop=0:a.mp4",
        "filename=a.mp4:filename=b.mp4",
        "a.mp4:filename=b.mp4",
        "streams=dv:a.mp4",
    ] {
        assert_eq!(movie_source_path(Some(bad)), None, "{bad:?}");
    }
}

#[test]
fn media_extensions_match_any_case_and_only_the_last_extension() {
    for p in ["a.PNG", "dir/b.Mp4", "c.jfif", "x.y.webm", "d.JXL"] {
        assert!(has_export_media_ext(Path::new(p)), "{p}");
    }
    for p in ["a.txt", "a", "a.tar.gz", "dir.png/file", "a.", ".png", "a.nfo", "a.asc", "a.png.txt", ""] {
        assert!(!has_export_media_ext(Path::new(p)), "{p:?}");
    }
}

#[test]
fn the_media_extension_list_is_lowercase_unique_and_has_no_text_formats() {
    let mut seen = std::collections::HashSet::new();
    for e in EXPORT_MEDIA_EXTS {
        assert_eq!(e, e.to_lowercase());
        assert!(!e.is_empty() && !e.contains('.'));
        assert!(seen.insert(e), "{e} is listed twice");
    }
    for text in ["txt", "nfo", "asc", "srt", "ass", "md", "json", "html"] {
        assert!(!EXPORT_MEDIA_EXTS.contains(&text), "{text} would let a text file become video");
    }
}

#[test]
fn the_filters_the_editor_builds_pass_without_any_file() {
    for g in [
        "null",
        "scale=1:1,fps=30",
        "scale@s1=2:2",
        "[0:v]trim=start=0:end=5,setpts=PTS-STARTPTS[v0]",
        "[0:a]atrim=0:5,asetpts=PTS-STARTPTS,volume=0.5[a0]",
        "drawtext=text=hi:x=1",
        "drawtext=a:b",
        "paletteuse=dither=bayer",
        "paletteuse=a:b:c:d:e",
    ] {
        assert_eq!(validate_export_graph(g, &[], &[]), Ok(()), "{g}");
    }
}

#[test]
fn an_unknown_or_oddly_cased_filter_is_refused_by_name() {
    assert_eq!(graph_refusal("nosuch"), "export graph not allowed: filter nosuch");
    assert_eq!(graph_refusal("Scale"), "export graph not allowed: filter Scale");
    assert_eq!(graph_refusal("scale=1:1,subtitles=a.srt"), "export graph not allowed: filter subtitles");
    assert_eq!(graph_refusal(""), "export graph not allowed: filter ");
    assert_eq!(graph_refusal("sendcmd=f=x"), "export graph not allowed: filter sendcmd");
}

#[test]
fn a_broken_graph_is_refused_with_the_parser_reason() {
    assert_eq!(graph_refusal("[0:v"), "export graph not allowed: unterminated link label");
    assert_eq!(graph_refusal("a=b]"), "export graph not allowed: unexpected character in the graph");
}

#[test]
fn file_loaded_options_are_refused_for_every_filter() {
    assert_eq!(graph_refusal("drawtext=/x=1"), "export graph not allowed: file-loaded option");
    assert_eq!(graph_refusal("scale=1:1:/w=2"), "export graph not allowed: file-loaded option");
    assert_eq!(graph_refusal("scale= /w=2"), "export graph not allowed: file-loaded option");
}

#[test]
fn a_text_file_option_is_refused_in_any_case_or_position() {
    assert_eq!(graph_refusal("drawtext=text=a:textfile=b"), "export graph not allowed: text file");
    assert_eq!(graph_refusal("drawtext=TextFile=b"), "export graph not allowed: text file");
    assert_eq!(graph_refusal("scale=textfile=b"), "export graph not allowed: text file");
    assert_eq!(graph_refusal("drawtext=a:b:c"), "export graph not allowed: text file");
}

#[test]
fn a_network_font_file_is_refused_by_key_or_as_the_first_value() {
    let refused = "export graph not allowed: network font file";
    // The graph text is unescaped twice (graph parser, then option parser): one backslash is written four times.
    assert_eq!(graph_refusal(r"drawtext=fontfile=\\\\\\\\host\\\\share\\\\a.ttf:text=a"), refused);
    assert_eq!(graph_refusal("drawtext=FontFile=//host/share/a.ttf"), refused);
    assert_eq!(graph_refusal(r"drawtext=fontfile=\\\\\\\\?\\\\UNC\\\\host\\\\share\\\\a.ttf"), refused);
    assert_eq!(graph_refusal("drawtext=//host/share/a.ttf:text=a"), refused);
    // A local font, and a text that merely looks like a path, stay allowed.
    assert!(validate_export_graph(r"drawtext=fontfile=C\\\\:/Windows/Fonts/arial.ttf:text=a", &[], &[]).is_ok());
    assert!(validate_export_graph("drawtext=text=//host:fontsize=20", &[], &[]).is_ok());
}

#[test]
fn paletteuse_may_not_write_its_search_tree() {
    assert_eq!(graph_refusal("paletteuse=debug_kdtree=out"), "export graph not allowed: file-writing option");
    assert_eq!(graph_refusal("paletteuse= DEBUG_KDTREE =out"), "export graph not allowed: file-writing option");
    assert_eq!(graph_refusal("paletteuse=a:b:c:d:e:f"), "export graph not allowed: file-writing option");
}

#[test]
fn a_media_source_needs_a_file_the_request_names() {
    assert_eq!(graph_refusal("movie=x.png"), "export graph not allowed: media file not named by the request");
    assert_eq!(graph_refusal("amovie"), "export graph not allowed: media source options");
    assert_eq!(graph_refusal("movie=a.png:format_name=lavfi"), "export graph not allowed: media source options");
}

#[test]
fn a_network_looking_media_source_is_refused_unless_its_text_is_allowed() {
    let remote = "movie=//127.0.0.1/ps-no-such-share/a.png";
    assert_eq!(graph_refusal(remote), "export graph not allowed: media file not named by the request");
    // Named by the request, but nothing canonical exists behind it, so it still does not pass.
    let named = ["//127.0.0.1/PS-NO-SUCH-SHARE/A.png".to_string()];
    assert!(validate_export_graph(remote, &[], &named).is_err());
}

#[test]
fn a_named_media_file_passes_and_an_unnamed_one_does_not() {
    let dir = scratch_dir("fmt2", "graph-media");
    let named = dir.join("named.png");
    let other = dir.join("other.png");
    fs::write(&named, b"x").unwrap();
    fs::write(&other, b"x").unwrap();
    let allowed = vec![fs::canonicalize(&named).unwrap()];
    let ok = format!("movie='{}'[i0];[0:v][i0]overlay=1:2[vout]", graph_path(&named));
    assert_eq!(validate_export_graph(&ok, &allowed, &[]), Ok(()));
    let with_loop = format!("movie='{}':loop=2[i0]", graph_path(&named));
    assert_eq!(validate_export_graph(&with_loop, &allowed, &[]), Ok(()));
    let bad = format!("movie='{}'[i0]", graph_path(&other));
    assert_eq!(validate_export_graph(&bad, &allowed, &[]), Err("export graph not allowed: media file not named by the request".to_string()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_request_may_carry_no_graph_at_all() {
    let dir = scratch_dir("fmt2", "graph-none");
    let src = dir.join("rec.mp4");
    fs::write(&src, b"x").unwrap();
    assert_eq!(validate_export_request_graphs(&src, &[], &[]), Ok(()));
    assert_eq!(validate_export_request_graphs(&src, &[], &["null", "scale=1:1"]), Ok(()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_request_media_file_without_a_media_extension_is_refused() {
    let dir = scratch_dir("fmt2", "graph-ext");
    let src = dir.join("rec.mp4");
    let text = dir.join("notes.txt");
    fs::write(&src, b"x").unwrap();
    fs::write(&text, b"x").unwrap();
    let media = vec![text.to_string_lossy().to_string()];
    assert_eq!(
        validate_export_request_graphs(&src, &media, &["null"]),
        Err("export graph not allowed: media file type".to_string())
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_request_graph_may_read_the_source_itself() {
    let dir = scratch_dir("fmt2", "graph-src");
    let src = dir.join("rec.mp4");
    fs::write(&src, b"x").unwrap();
    let own = format!("movie='{}'[i0]", graph_path(&src));
    assert_eq!(validate_export_request_graphs(&src, &[], &[&own]), Ok(()));
    let elsewhere = dir.join("elsewhere.mp4");
    fs::write(&elsewhere, b"x").unwrap();
    let theirs = format!("movie='{}'[i0]", graph_path(&elsewhere));
    assert!(validate_export_request_graphs(&src, &[], &[&theirs]).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_named_media_file_that_is_a_folder_or_missing_is_not_allowed() {
    let dir = scratch_dir("fmt2", "graph-nofile");
    let src = dir.join("rec.mp4");
    fs::write(&src, b"x").unwrap();
    let folder = dir.join("folder.png");
    fs::create_dir_all(&folder).unwrap();
    let missing = dir.join("missing.png");
    for media in [&folder, &missing] {
        let graph = format!("movie='{}'[i0]", graph_path(&dir.join("rec.mp4")).replace("rec.mp4", &media.file_name().unwrap().to_string_lossy()));
        let r = validate_export_request_graphs(&src, &[media.to_string_lossy().to_string()], &[&graph]);
        assert!(r.is_err(), "{media:?} must not be readable by a graph");
    }
    let _ = fs::remove_dir_all(&dir);
}

// The encoder receives the fragments as one script, so a quote one fragment leaves open must not
// swallow the start of the next: the joined text is checked as well.
#[test]
fn a_quote_left_open_cannot_hide_the_next_fragment_from_the_check() {
    let dir = scratch_dir("fmt2", "graph-joined");
    let src = dir.join("rec.mp4");
    fs::write(&src, b"x").unwrap();
    let video = "[0:v]drawtext=text='x";
    let audio = r"[0:a]anull=x'[aout];movie=C\:/secret.txt";
    assert!(validate_export_request_graphs(&src, &[], &[video, audio]).is_err());
    // Two ordinary fragments still pass.
    assert_eq!(validate_export_request_graphs(&src, &[], &["[0:v]null[vout]", "[0:a]anull[aout]"]), Ok(()));
    let _ = fs::remove_dir_all(&dir);
}
