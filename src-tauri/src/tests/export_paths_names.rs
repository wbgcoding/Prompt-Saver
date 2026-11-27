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
