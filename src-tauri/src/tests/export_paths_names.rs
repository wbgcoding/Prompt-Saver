use super::*;

#[test]
fn export_file_name_is_valid_accepts_a_plain_name() {
    assert!(export_file_name_is_valid("Demo 1"));
    assert!(export_file_name_is_valid("clip-edit"));
    assert!(export_file_name_is_valid("My Video v1.2.3"));
}

// A bare ".." only means "walk up a level" when it stands alone with
// separators around it: inside a longer name it is just two dots and
// must stay legal, unlike a full ".." path segment.
#[test]
fn export_file_name_is_valid_accepts_two_dots_inside_a_longer_name() {
    assert!(export_file_name_is_valid("v1..2"));
    assert!(export_file_name_is_valid("a..b"));
}

#[test]
fn export_file_name_is_valid_rejects_a_separator_or_a_lone_dot_segment() {
    assert!(!export_file_name_is_valid("a/b"));
    assert!(!export_file_name_is_valid("a\\b"));
    assert!(!export_file_name_is_valid("."));
    assert!(!export_file_name_is_valid(".."));
    assert!(!export_file_name_is_valid("..\\evil"));
    assert!(!export_file_name_is_valid(""));
    assert!(!export_file_name_is_valid("   "));
    assert!(!export_file_name_is_valid("a:b"));
    assert!(!export_file_name_is_valid("a*b"));
    assert!(!export_file_name_is_valid("a?b"));
    assert!(!export_file_name_is_valid("a\"b"));
    assert!(!export_file_name_is_valid("a<b"));
    assert!(!export_file_name_is_valid("a>b"));
    assert!(!export_file_name_is_valid("a|b"));
    assert!(!export_file_name_is_valid("a\u{7}b"));
}

#[test]
fn export_file_name_is_valid_rejects_a_trailing_dot_or_a_reserved_device_name() {
    assert!(!export_file_name_is_valid("clip."));
    assert!(!export_file_name_is_valid("CON"));
    assert!(!export_file_name_is_valid("con"));
    assert!(!export_file_name_is_valid("Con.take2"));
    assert!(!export_file_name_is_valid("LPT1"));
    // Only an exact reserved segment is refused, not merely a prefix.
    assert!(export_file_name_is_valid("Console"));
}

#[test]
fn export_dest_is_same_as_src_matches_same_file_and_ignores_case() {
    let root = std::env::temp_dir().join(format!("ps-exportdest-samesrc-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let src = root.join("clip.mp4");
    std::fs::write(&src, b"x").unwrap();
    let same_case = root.join("CLIP.mp4");
    let other = root.join("clip-edit.mp4");

    assert!(export_dest_is_same_as_src(&src, &src));
    assert!(export_dest_is_same_as_src(&same_case, &src));
    assert!(!export_dest_is_same_as_src(&other, &src));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn export_dest_dir_accepts_the_picked_folder_and_rejects_anywhere_else() {
    let root = std::env::temp_dir().join(format!("ps-exportdesttest-{}", std::process::id()));
    let picked = root.join("picked");
    let other = root.join("elsewhere");
    let src_dir = root.join("source");
    let no_recording_dir = root.join("unused-recording-dir");
    std::fs::create_dir_all(&picked).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    std::fs::create_dir_all(&src_dir).unwrap();
    let src = src_dir.join("clip.mp4");
    std::fs::write(&src, b"x").unwrap();

    // Inside the folder a save dialog actually returned: accepted.
    assert!(export_dest_dir_is_authorized_against(&picked.join("out.mp4"), &src, Some(&picked), None, std::slice::from_ref(&no_recording_dir), None));
    // A path outside anything the app ever resolved: rejected.
    assert!(!export_dest_dir_is_authorized_against(&other.join("out.mp4"), &src, Some(&picked), None, std::slice::from_ref(&no_recording_dir), None));
    // The standing videoExportDir preference is accepted the same way.
    assert!(export_dest_dir_is_authorized_against(&other.join("out.mp4"), &src, None, other.to_str(), std::slice::from_ref(&no_recording_dir), None));
    // Saving back into the source file's own folder, when that folder IS the
    // configured recording folder, is accepted with no pick at all.
    assert!(export_dest_dir_is_authorized_against(&src_dir.join("out.mp4"), &src, None, None, std::slice::from_ref(&src_dir), None));
    // Nothing remembered and nothing configured: rejected.
    assert!(!export_dest_dir_is_authorized_against(&other.join("out.mp4"), &src, None, None, std::slice::from_ref(&no_recording_dir), None));

    let _ = std::fs::remove_dir_all(&root);
}

// Finding 2 (security pass 348): a src_path naming any existing file used
// to authorize that file's own parent folder as an export destination, with
// no restriction on where that folder was. An attacker-controlled src_path
// pointing into an arbitrary folder must no longer grant write access to it
// just because the destination sits alongside it.
#[test]
fn export_dest_dir_fallback_requires_src_inside_a_trusted_folder() {
    let root = std::env::temp_dir().join(format!("ps-exportdest-untrusted-{}", std::process::id()));
    let untrusted_dir = root.join("attacker-chosen");
    let recording_dir = root.join("recordings");
    std::fs::create_dir_all(&untrusted_dir).unwrap();
    std::fs::create_dir_all(&recording_dir).unwrap();
    let untrusted_src = untrusted_dir.join("clip.mp4");
    std::fs::write(&untrusted_src, b"x").unwrap();
    let recording_src = recording_dir.join("rec-clip.mp4");
    std::fs::write(&recording_src, b"x").unwrap();

    // src_path sits in a folder this app never resolved as its own: the
    // "save back next to source" fallback must not authorize it.
    assert!(!export_dest_dir_is_authorized_against(
        &untrusted_dir.join("out.mp4"),
        &untrusted_src,
        None,
        None,
        std::slice::from_ref(&recording_dir),
        None,
    ));
    // src_path sits inside the actual configured recording folder: the same
    // fallback still works for the ordinary case it exists for.
    assert!(export_dest_dir_is_authorized_against(
        &recording_dir.join("out.mp4"),
        &recording_src,
        None,
        None,
        std::slice::from_ref(&recording_dir),
        None,
    ));

    // A fresh capture in the <data>/recordings staging folder may be
    // exported back next to itself, just like one in recordingDir.
    let staging_dir = root.join("data-recordings");
    std::fs::create_dir_all(&staging_dir).unwrap();
    let staged_src = staging_dir.join("rec-fresh.mp4");
    std::fs::write(&staged_src, b"x").unwrap();
    let both = [staging_dir.clone(), recording_dir.clone()];
    assert!(export_dest_dir_is_authorized_against(&staging_dir.join("rec-fresh-edit.mp4"), &staged_src, None, None, &both, None));
    // The app's own temp folder (the clipboard export's throwaway file) is
    // accepted; the untrusted folder still is not, temp dir or no temp dir.
    let temp_dir = root.join("app-temp");
    std::fs::create_dir_all(&temp_dir).unwrap();
    assert!(export_dest_dir_is_authorized_against(&temp_dir.join("clip.mp4"), &untrusted_src, None, None, &both, Some(&temp_dir)));
    assert!(!export_dest_dir_is_authorized_against(&untrusted_dir.join("out.mp4"), &untrusted_src, None, None, &both, Some(&temp_dir)));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn sanitize_canvas_mode_keeps_the_two_known_alternatives_and_rejects_the_rest() {
    assert_eq!(sanitize_canvas_mode("monitor"), "monitor");
    assert_eq!(sanitize_canvas_mode("all"), "all");
    assert_eq!(sanitize_canvas_mode("window"), "window");
    assert_eq!(sanitize_canvas_mode(""), "window");
    assert_eq!(sanitize_canvas_mode("Monitor"), "window");
    assert_eq!(sanitize_canvas_mode("drop table settings"), "window");
}

// An overlay picture or extra clip an export names is read by ffmpeg like the source, so it needs
// the attachment trust: an app folder, a file the user picked, a stored attachment, or a file the
// saved editor state vetted. Any other local file the page names is refused.
#[test]
fn export_media_needs_the_attachment_trust() {
    use std::collections::{BTreeSet, HashSet};
    let base = scratch_dir("export", "mediatrust");
    let roots = vec![base.join("data")];
    let inside = touch(&base.join("data").join("files").join("logo.png"));
    let picked = touch(&base.join("Pictures").join("picked.png"));
    let stored_file = touch(&base.join("Pictures").join("stored.png"));
    let vetted_file = touch(&base.join("Pictures").join("vetted.png"));
    let stranger = touch(&base.join("Documents").join("private.png"));
    let none: HashSet<String> = HashSet::new();
    let unmarked: BTreeSet<String> = BTreeSet::new();
    let check = |paths: &[&str], vetted: &[String], stored: &HashSet<String>| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        crate::video_editor::export_media_trusted(&paths, vetted, &roots, stored, &unmarked)
    };
    assert!(check(&[], &[], &none), "no overlay, nothing to refuse");
    assert!(check(&[&inside], &[], &none), "a file in an app folder passes");
    assert!(!check(&[&stranger], &[], &none), "any other local file is refused");
    assert!(!check(&[&inside, &stranger], &[], &none), "one stranger refuses the whole request");
    assert!(!check(&[&picked], &[], &none));
    crate::asset_scope::grant_picked_file(&picked);
    assert!(check(&[&picked], &[], &none), "a file picked in the dialog passes");
    assert!(!check(&[&stranger], &[], &none), "a pick grants only that file");
    let stored: HashSet<String> = [crate::asset_scope::stored_key(&stored_file)].into_iter().collect();
    assert!(check(&[&stored_file], &[], &stored), "a stored attachment passes");
    assert!(check(&[&vetted_file], std::slice::from_ref(&vetted_file), &none), "a file the saved editor state vetted passes");
    assert!(!check(&[&stranger], std::slice::from_ref(&vetted_file), &none), "the vetted list names files, not folders");
    let _ = fs::remove_dir_all(&base);
}

// export_video runs that check after the text gate and before the graph is built, and answers
// with the error the page already maps.
#[test]
fn export_video_vets_media_files_before_building_graphs() {
    let src = include_str!("../video_editor_export.rs").replace("\r\n", "\n");
    let body = &src[src.find("pub(crate) async fn export_video(").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let gate = body.find("export_media_trusted(").expect("the media files are vetted");
    assert!(body.find("export_request_refusal(").unwrap() < gate, "the text gate runs first");
    assert!(gate < body.find("validated_graphs(").unwrap(), "the vet runs before the graphs are built");
    let measured = body.find("measure_sections(").expect("the section files are measured");
    assert!(gate < measured && measured < body.find("validated_graphs(").unwrap(), "after the vet, before the graphs");
    assert!(body[gate..].contains("\"source-not-allowed\""), "a refusal uses the error the page maps");
}
