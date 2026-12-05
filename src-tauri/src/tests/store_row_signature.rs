use super::*;

// A save only prints and seals the rows whose content changed: an untouched row is compared by
// a content signature and never serialized.

fn serialized() -> usize {
    ROWS_SERIALIZED.with(|c| c.get())
}

fn reset_serialized() {
    ROWS_SERIALIZED.with(|c| c.set(0));
}

#[test]
fn an_unchanged_row_is_not_serialized_and_a_changed_one_is() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(300);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let before = stored_rows(&conn, "prompts");

    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 0, "a save with nothing changed prints no row");

    prompts[17].text = "edited".into();
    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 1, "one edited prompt means one row printed");
    let after = stored_rows(&conn, "prompts");
    for (b, a) in before.iter().zip(after.iter()) {
        if a.0 == "id017" {
            assert_eq!(stored_prompt(&a.2).text, "edited");
            if sealing_is_randomised() {
                assert_ne!(a.2, b.2);
            }
        } else if sealing_is_randomised() {
            assert_eq!(a.2, b.2, "an untouched row keeps its exact bytes");
        }
    }
}

#[test]
fn a_save_after_a_load_prints_only_what_changed() {
    let mut conn = row_test_db();
    let mut prompts = numbered_prompts(40);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();

    let mut loaded = WrittenRows::new();
    let (mut rows, ..) = db_load(&conn, &mut loaded);
    assert_eq!(rows.len(), prompts.len());
    reset_serialized();
    db_write_prompts(&mut conn, &rows, &mut loaded).unwrap();
    assert_eq!(serialized(), 0, "the first save after a load prints nothing");

    rows[3].name = "Renamed".into();
    prompts[3].name = "Renamed".into();
    reset_serialized();
    db_write_prompts(&mut conn, &rows, &mut loaded).unwrap();
    assert_eq!(serialized(), 1);
    assert_eq!(stored_prompt(&stored_rows(&conn, "prompts")[3].2).name, "Renamed");
}

#[test]
fn an_image_edit_that_keeps_its_length_and_ends_is_still_written() {
    // The trap for a cheap signature that looks at an image's length and edges only: a PNG
    // replaced by another of the same size shares both.
    let mut conn = row_test_db();
    let image = format!("data:image/png;base64,{}", "A".repeat(200_000));
    let mut prompts = vec![Prompt { image: image.clone(), ..test_prompt("img") }, test_prompt("other")];
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();

    let mut edited = image.into_bytes();
    let mid = edited.len() / 2;
    edited[mid] = b'B';
    prompts[0].image = String::from_utf8(edited).unwrap();
    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 1);
    let stored = stored_prompt(&stored_rows(&conn, "prompts")[0].2);
    assert_eq!(stored.image, prompts[0].image, "the changed middle byte reached the disk");
}

// One mutation per Prompt field. row_signature destructures the struct, so a new field cannot
// be forgotten at compile time; this proves each existing one actually counts.
#[test]
fn every_prompt_field_counts_as_a_change() {
    let base = Prompt {
        id: "p".into(),
        name: "n".into(),
        text: "t".into(),
        color: "#112233".into(),
        image: "data:image/png;base64,AAAA".into(),
        show_image: false,
        copy_image: false,
        file_path: "a.txt".into(),
        pdf_page: 1,
        icon_path: "i.png".into(),
        caption: "c".into(),
        caption_size: 3,
        font: "f".into(),
        font_size: 4,
        favorite: false,
        tags: vec!["x".into()],
        notes: "no".into(),
        hotkey: "k".into(),
        hotkey_paste: "paste".into(),
        trashed_at: 5,
        variants: vec!["v".into()],
        rotate_mode: "random".into(),
        rotate_auto: false,
        media_duration_ms: 6,
        media_width: 7,
        media_height: 8,
        media_size_bytes: 9,
        image_text: "ocr".into(),
        secret: false,
    };
    type Edit = Box<dyn Fn(&mut Prompt)>;
    let edits: Vec<(&str, Edit)> = vec![
        ("name", Box::new(|p| p.name.push('!'))),
        ("text", Box::new(|p| p.text.push('!'))),
        ("color", Box::new(|p| p.color = "#445566".into())),
        ("image", Box::new(|p| p.image.push('B'))),
        ("show_image", Box::new(|p| p.show_image = true)),
        ("copy_image", Box::new(|p| p.copy_image = true)),
        ("file_path", Box::new(|p| p.file_path.push('!'))),
        ("pdf_page", Box::new(|p| p.pdf_page += 1)),
        ("icon_path", Box::new(|p| p.icon_path.push('!'))),
        ("caption", Box::new(|p| p.caption.push('!'))),
        ("caption_size", Box::new(|p| p.caption_size += 1)),
        ("font", Box::new(|p| p.font.push('!'))),
        ("font_size", Box::new(|p| p.font_size += 1)),
        ("favorite", Box::new(|p| p.favorite = true)),
        ("tags", Box::new(|p| p.tags.push("y".into()))),
        ("tags order", Box::new(|p| p.tags = vec!["y".into(), "x".into()])),
        ("notes", Box::new(|p| p.notes.push('!'))),
        ("hotkey", Box::new(|p| p.hotkey.push('!'))),
        ("hotkey_paste", Box::new(|p| p.hotkey_paste = "copy".into())),
        ("trashed_at", Box::new(|p| p.trashed_at += 1)),
        ("variants", Box::new(|p| p.variants.push("w".into()))),
        ("variants split", Box::new(|p| p.variants = vec!["".into(), "v".into()])),
        ("rotate_mode", Box::new(|p| p.rotate_mode.clear())),
        ("rotate_auto", Box::new(|p| p.rotate_auto = true)),
        ("media_duration_ms", Box::new(|p| p.media_duration_ms += 1)),
        ("media_width", Box::new(|p| p.media_width += 1)),
        ("media_height", Box::new(|p| p.media_height += 1)),
        ("media_size_bytes", Box::new(|p| p.media_size_bytes += 1)),
        ("image_text", Box::new(|p| p.image_text.push('!'))),
        ("secret", Box::new(|p| p.secret = true)),
    ];
    for (field, edit) in edits {
        let mut conn = row_test_db();
        let mut written = WrittenRows::new();
        let mut prompts = vec![base.clone()];
        db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
        edit(&mut prompts[0]);
        reset_serialized();
        db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
        assert_eq!(serialized(), 1, "a change of {field} must be written");
        assert_eq!(
            as_json(&stored_prompt(&stored_rows(&conn, "prompts")[0].2)),
            as_json(&prompts[0]),
            "a change of {field} must reach the disk"
        );
    }
}

#[test]
fn a_stale_entry_forces_a_rewrite_whatever_the_content() {
    let mut conn = row_test_db();
    let prompts = numbered_prompts(5);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    for hash in written.values_mut() {
        *hash = STALE_ROW_HASH;
    }
    reset_serialized();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    assert_eq!(serialized(), 5, "a voided map rewrites every row");
}

#[test]
fn a_row_missing_from_the_table_is_inserted_even_when_the_map_lists_it() {
    let mut conn = row_test_db();
    let prompts = numbered_prompts(4);
    let mut written = WrittenRows::new();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    conn.execute("DELETE FROM prompts WHERE id = 'id002'", []).unwrap();
    db_write_prompts(&mut conn, &prompts, &mut written).unwrap();
    let ids: Vec<String> = stored_rows(&conn, "prompts").into_iter().map(|r| r.0).collect();
    assert_eq!(ids, vec!["id000", "id001", "id002", "id003"]);
}
