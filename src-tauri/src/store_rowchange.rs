use super::*;

// How one prompt command changed the library. A save that knows this writes the rows of that one
// prompt and leaves the other rows alone; the full save compares every row of the table to find
// the same thing, which at 100,000 rows is most of the time a command takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowChange<'a> {
    // The prompt kept its place in the list and its fields changed.
    Edited(&'a str),
    // The prompt was put at the end of the list.
    Added(&'a str),
    // The prompt left the list for the front of the trash.
    Trashed(&'a str),
    // The trash entry `from` came back as `id`, at the end of the list.
    Restored { from: &'a str, id: &'a str },
}

impl RowChange<'_> {
    // The prompt as it stands now: in the list, or for a delete at the front of the trash.
    pub(crate) fn row<'s>(&self, store: &'s Store) -> Option<&'s Prompt> {
        match *self {
            RowChange::Edited(id) => store.prompts.iter().find(|p| p.id == id),
            RowChange::Added(id) | RowChange::Restored { id, .. } => store.prompts.last().filter(|p| p.id == id),
            RowChange::Trashed(id) => store.trash.first().filter(|p| p.id == id),
        }
    }

    // Both tables change when a prompt moves between them.
    pub(crate) fn kinds(&self) -> &'static [&'static str] {
        match self {
            RowChange::Edited(_) | RowChange::Added(_) => &["prompts"],
            RowChange::Trashed(_) | RowChange::Restored { .. } => &["prompts", "trash"],
        }
    }

    // The same with the settings row, for a change written in one transaction with it.
    pub(crate) fn kinds_with_settings(&self) -> &'static [&'static str] {
        match self {
            RowChange::Edited(_) | RowChange::Added(_) => &["settings", "prompts"],
            RowChange::Trashed(_) | RowChange::Restored { .. } => &["settings", "prompts", "trash"],
        }
    }
}

// Whether the map of rows written so far allows trusting a narrow write for `change`: it must
// describe both tables as the last save left them (nothing voided it, no write is owed), and its
// sizes must be those the change leaves behind, so a row some other path moved or dropped sends
// the save down the full comparison.
fn change_fits(change: RowChange, live: usize, trashed: usize, written: &WrittenRows) -> bool {
    let (prompts, trash) = (written.table("prompts"), written.table("trash"));
    match change {
        RowChange::Edited(id) => written.describes("prompts") && prompts.len() == live && prompts.contains_key(id),
        RowChange::Added(id) => written.describes("prompts") && prompts.len() + 1 == live && !prompts.contains_key(id),
        RowChange::Trashed(id) => {
            written.describes("prompts")
                && written.describes("trash")
                && prompts.len() == live + 1
                && prompts.contains_key(id)
                && trash.len() + 1 == trashed
                && !trash.contains_key(id)
        }
        RowChange::Restored { from, id } => {
            written.describes("prompts")
                && written.describes("trash")
                && prompts.len() + 1 == live
                && !prompts.contains_key(id)
                && trash.len() == trashed + 1
                && trash.contains_key(from)
        }
    }
}

// Writes the rows of one change in one transaction. `row` is the prompt as it is to be stored
// and `live` / `trashed` are the sizes of the two lists after the change. Returns None, with
// nothing written, when the map or the tables do not match what the change expects (the caller
// then runs the full save), otherwise the rows the search index has to look at again.
#[cfg(test)]
pub(crate) fn db_write_row_change(
    conn: &mut Connection,
    change: RowChange,
    row: &Prompt,
    live: usize,
    trashed: usize,
    written: &mut WrittenRows,
) -> rusqlite::Result<Option<RowDelta>> {
    db_write_row_change_with(conn, change, row, live, trashed, written, &|_| Ok(()))
}

// The same, with `alongside` run inside the transaction first: a write that has to land or fail
// together with the rows (the settings row of an add, a delete or a restore) shares its commit.
pub(crate) fn db_write_row_change_with(
    conn: &mut Connection,
    change: RowChange,
    row: &Prompt,
    live: usize,
    trashed: usize,
    written: &mut WrittenRows,
    alongside: &dyn Fn(&Connection) -> rusqlite::Result<()>,
) -> rusqlite::Result<Option<RowDelta>> {
    if !change_fits(change, live, trashed, written) {
        return Ok(None);
    }
    let sig = row_signature(row);
    let tx = conn.transaction()?;
    alongside(&tx)?;
    if let RowChange::Edited(id) = change {
        if written.table("prompts").get(id) == Some(&sig) {
            tx.commit()?;
            return Ok(Some(RowDelta::default())); // the stored row already holds exactly this
        }
    }
    let sealer = RowSealer::for_conn(&tx);
    let json = serde_json::to_string(row).unwrap_or_default();
    note_row_serialized();
    let data = sealer.seal(&json);
    // One row must be touched by each statement; anything else means the table is not what the
    // map says, and the transaction is dropped (rolled back) unwritten.
    let one = |n: usize| n == 1;
    let (prompts_update, trash_update, delta) = match change {
        RowChange::Edited(id) => {
            if !one(tx.execute("UPDATE prompts SET data = ?2 WHERE id = ?1", params![id, data])?) {
                return Ok(None);
            }
            (RowsUpdate::of(vec![(id.to_owned(), sig)], vec![]), None, RowDelta { changed: vec![id.to_owned()], removed: vec![] })
        }
        RowChange::Added(id) => {
            ensure_order_index(&tx, "prompts")?;
            let ord: i64 = tx.query_row("SELECT COALESCE(MAX(ord), -1) + 1 FROM prompts", [], |r| r.get(0))?;
            if !one(tx.execute("INSERT OR IGNORE INTO prompts(id, ord, data) VALUES(?1, ?2, ?3)", params![id, ord, data])?) {
                return Ok(None);
            }
            (RowsUpdate::of(vec![(id.to_owned(), sig)], vec![]), None, RowDelta { changed: vec![id.to_owned()], removed: vec![] })
        }
        RowChange::Trashed(id) => {
            ensure_order_index(&tx, "trash")?;
            if !one(tx.execute("DELETE FROM prompts WHERE id = ?1", params![id])?) {
                return Ok(None);
            }
            // The front of the trash: a position below every other entry, which a later full
            // save keeps as it is.
            let ord: i64 = tx.query_row("SELECT COALESCE(MIN(ord), 1) - 1 FROM trash", [], |r| r.get(0))?;
            if !one(tx.execute("INSERT OR IGNORE INTO trash(id, ord, data) VALUES(?1, ?2, ?3)", params![id, ord, data])?) {
                return Ok(None);
            }
            (
                RowsUpdate::of(vec![], vec![id.to_owned()]),
                Some(RowsUpdate::of(vec![(id.to_owned(), sig)], vec![])),
                RowDelta { changed: vec![], removed: vec![id.to_owned()] },
            )
        }
        RowChange::Restored { from, id } => {
            ensure_order_index(&tx, "prompts")?;
            if !one(tx.execute("DELETE FROM trash WHERE id = ?1", params![from])?) {
                return Ok(None);
            }
            let ord: i64 = tx.query_row("SELECT COALESCE(MAX(ord), -1) + 1 FROM prompts", [], |r| r.get(0))?;
            if !one(tx.execute("INSERT OR IGNORE INTO prompts(id, ord, data) VALUES(?1, ?2, ?3)", params![id, ord, data])?) {
                return Ok(None);
            }
            (
                RowsUpdate::of(vec![(id.to_owned(), sig)], vec![]),
                Some(RowsUpdate::of(vec![], vec![from.to_owned()])),
                RowDelta { changed: vec![id.to_owned()], removed: vec![] },
            )
        }
    };
    tx.commit()?;
    adopt_row_change(written, "prompts", prompts_update);
    if let Some(update) = trash_update {
        adopt_row_change(written, "trash", update);
    }
    Ok(Some(delta))
}
