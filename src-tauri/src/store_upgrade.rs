use super::*;

// The self-filling placeholder names, kept in step with DYN_VARS in ui/promptVars.js.
pub(crate) const DYN_NAMES: [&str; 16] = [
    "date", "time", "datetime", "weekday", "yesterday", "tomorrow", "week", "month",
    "year", "timestamp", "epoch", "clipboard", "username", "uuid", "random", "counter",
];

// Placeholders are written {?Name}, {?Name=default}, {?Name|A, B} and {?@date}. Rewrites
// every old-style token ({#{Name}#}, {#{/date\}#}, bare {#{date}#}) of text in source
// order. Idempotent. A token whose body is empty or would exceed the new body limit stays
// as typed.
pub(crate) fn upgrade_placeholders(text: &str) -> String {
    if !text.contains("{#{") {
        return text.to_string();
    }
    let tokens = find_old_var_tokens(text);
    if tokens.is_empty() {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0usize;
    for (start, end, body) in tokens {
        out.extend(chars[cursor..start].iter().copied());
        cursor = end;
        let fenced_dyn = body
            .strip_prefix('/')
            .and_then(|b| b.strip_suffix('\\'))
            .filter(|b| DYN_NAMES.contains(b));
        let rewritten = if body.is_empty() {
            None
        } else if let Some(name) = fenced_dyn {
            Some(format!("{{?@{name}}}"))
        } else if DYN_NAMES.contains(&body.as_str()) {
            Some(format!("{{?@{body}}}"))
        } else if body.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '@') {
            Some(format!("{{?{body}}}"))
        } else {
            Some(format!("{{?_{body}}}"))
        };
        match rewritten {
            Some(token) if token.chars().count() <= 203 => out.push_str(&token),
            _ => out.extend(chars[start..end].iter().copied()),
        }
    }
    out.extend(chars[cursor..].iter().copied());
    out
}

// Text from a file or folder written in another tool spells a placeholder {{name}}. Only a
// plain name (letters, digits, underscore, inner space or hyphen, at most 200 characters)
// becomes {?name}; a self-filling name becomes {?@name}. A body with a dot, pipe, equals sign
// or brace, a ${{ ... }} expression and a {{{ ... }}} triple stay as typed, so template and
// workflow code survives an import. Run on imported text only: a prompt typed or saved in
// the app keeps {{x}} as it is.
pub(crate) fn upgrade_mustache_placeholders(text: &str) -> String {
    if !text.contains("{{") {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < n {
        if chars[i] == '{' && chars.get(i + 1) == Some(&'{') && (i == 0 || !matches!(chars[i - 1], '{' | '$')) {
            let mut j = i + 2;
            while j < n && j - i <= 204 && chars[j] != '}' && chars[j] != '\n' && chars[j] != '{' {
                j += 1;
            }
            if j + 1 < n && chars[j] == '}' && chars[j + 1] == '}' && chars.get(j + 2) != Some(&'}') {
                let body: String = chars[i + 2..j].iter().collect();
                let name = body.trim();
                let plain = name.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
                    && name.chars().count() <= 200
                    && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '));
                if plain {
                    if DYN_NAMES.contains(&name) {
                        out.push_str(&format!("{{?@{name}}}"));
                    } else {
                        out.push_str(&format!("{{?{name}}}"));
                    }
                    i = j + 2;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

// Imported text: the retired {#{name}#} spelling and {{name}} both become {?name}.
pub(crate) fn upgrade_imported_placeholders(text: &str) -> String {
    upgrade_mustache_placeholders(&upgrade_placeholders(text))
}

// The same rewrite for one prompt's text and every rotation entry.
pub(crate) fn upgrade_prompt_placeholders(p: &mut Prompt) {
    p.text = upgrade_placeholders(&p.text);
    for v in &mut p.variants {
        *v = upgrade_placeholders(v);
    }
}

// id is the prompts table's primary key, so a duplicate fails the whole rewrite, and
// save_prompts then fails for good and the window reports a store that cannot save. Only an
// import or a hand-edited backup can duplicate an id; the second prompt gets a fresh one.
pub(crate) fn dedupe_prompt_ids(prompts: &mut [Prompt]) {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for p in prompts.iter_mut() {
        if p.id.is_empty() || !seen.insert(p.id.clone()) {
            p.id = gen_id();
            seen.insert(p.id.clone());
        }
    }
}

pub(crate) fn migrate_prompts(prompts: &mut [Prompt]) {
    dedupe_prompt_ids(prompts);
    for p in prompts {
        // An entry with a file copies that file; its picture is only the preview. A picture alone,
        // with no text to copy, copies the picture.
        if !p.file_path.is_empty() {
            p.copy_image = false;
        } else if !p.image.is_empty() && p.text.is_empty() {
            p.copy_image = true;
        }
        p.font = canonical_font(&p.font);
        upgrade_prompt_placeholders(p);
    }
}

// One-time data upgrade for stored history: every version row and trash entry in the old
// placeholder spelling is rewritten, so a restored snapshot reads right. Returns whether it
// all landed; the caller records the new data version only then, and the rewrite is
// idempotent, so a failed run repeats at the next start.
pub(crate) fn upgrade_stored_placeholders(app: &AppHandle, store: &mut Store) -> bool {
    let Some(mut conn) = db_conn(app) else {
        return false;
    };
    if upgrade_history_placeholders(&mut conn, &mut store.trash).is_err() {
        return false;
    }
    // The prompts were upgraded in memory by migrate_prompts and are written here with the
    // trash. A locked store (rows that failed to decrypt) is never written.
    if store.prompts_locked {
        return false;
    }
    save_prompts_and_trash(app, store)
}

// The version rows (in one transaction) and the in-memory trash entries through
// upgrade_placeholders; returns how many of them changed, so a second run is 0.
pub(crate) fn upgrade_history_placeholders(conn: &mut Connection, trash: &mut [Prompt]) -> rusqlite::Result<usize> {
    let mut changed = db_upgrade_version_rows(conn)?;
    for p in trash {
        let before = (p.text.clone(), p.variants.clone());
        p.font = canonical_font(&p.font);
        upgrade_prompt_placeholders(p);
        if before != (p.text.clone(), p.variants.clone()) {
            changed += 1;
        }
    }
    Ok(changed)
}

// Every prompt_versions row (text and rotation entries) through upgrade_placeholders,
// in one transaction; a row that needs no change is not written.
pub(crate) fn db_upgrade_version_rows(conn: &mut Connection) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let reader = RowReader::for_conn(&tx);
    let mut rewritten = 0usize;
    {
        let rows: Vec<(i64, String, String)> = {
            let mut stmt = tx.prepare("SELECT id, text, variants FROM prompt_versions")?;
            let mapped = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            mapped.flatten().collect()
        };
        for (id, text_enc, variants_enc) in rows {
            let text = reader.dec(&text_enc);
            let variants_raw = reader.dec(&variants_enc);
            // dec_str answers "" for what it cannot read; a non-empty stored value that reads back
            // empty is left alone.
            if (text.is_empty() && !text_enc.is_empty()) || (variants_raw.is_empty() && !variants_enc.is_empty()) {
                continue;
            }
            let variants = decode_variants(&variants_raw);
            let new_text = upgrade_placeholders(&text);
            let new_variants: Vec<String> = variants.iter().map(|v| upgrade_placeholders(v)).collect();
            if new_text == text && new_variants == variants {
                continue;
            }
            tx.execute(
                "UPDATE prompt_versions SET text = ?1, variants = ?2 WHERE id = ?3",
                params![enc_row(&tx, &new_text), enc_row(&tx, &encode_variants(&new_variants)), id],
            )?;
            rewritten += 1;
        }
    }
    tx.commit()?;
    Ok(rewritten)
}
