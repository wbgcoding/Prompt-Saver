use crate::parallel::{par_map, par_map_indexed};
use crate::{find_var_tokens, lock, parse_var_token, Db, Prompt, Settings};
use icu_normalizer::DecomposingNormalizer;
use regex::Regex;
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::ops::Range;
use std::sync::LazyLock;
use tauri::{AppHandle, Manager, State};

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").unwrap());
static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{M}+").unwrap());

// A multiply-and-rotate hasher for the index's own keys (n-gram numbers, words, signatures).
// SipHash is built to resist crafted keys, which these never are, and it dominated the cost of
// building and syncing a library of 100,000 prompts.
#[derive(Default)]
struct FastHasher(u64);

impl FastHasher {
    const K: u64 = 0x517c_c1b7_2722_0a95;

    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(Self::K);
    }
}

impl Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            self.add(u64::from_le_bytes(*chunk));
        }
        if !rest.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(tail) ^ ((rest.len() as u64) << 56));
        }
    }

    fn write_u8(&mut self, byte: u8) {
        self.add(u64::from(byte));
    }

    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }

    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    let lower = s.to_lowercase();
    let decomposed = DecomposingNormalizer::new_nfd().normalize(&lower);
    MARK.replace_all(&decomposed, "").replace('ß', "ss")
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    WORD.find_iter(s).map(|m| m.as_str())
}

#[cfg(test)]
pub(crate) fn tokenize(s: &str) -> Vec<String> {
    words(&fold(s)).map(str::to_owned).collect()
}

// Phrase and mid-word matches need punctuation and spacing in the postings too.
// Byte grams are only a shortlist, so splitting a UTF-8 character here is harmless.
fn grams(s: &str, size: usize) -> impl Iterator<Item = u32> + '_ {
    s.as_bytes().windows(size).map(move |bytes| {
        bytes
            .iter()
            .fold(size as u32, |key, &byte| (key << 8) | u32::from(byte))
    })
}

#[derive(Clone, Copy)]
pub(crate) struct SearchOptions {
    pub(crate) fuzzy: bool,
    pub(crate) tags: bool,
    pub(crate) notes: bool,
    pub(crate) choice_vars: bool,
    /// Leaves the attached file path out of the matched fields.
    pub(crate) skip_file: bool,
}

impl From<&Settings> for SearchOptions {
    fn from(settings: &Settings) -> Self {
        let on = |key| settings.ui_flags.get(key).copied().unwrap_or(true);
        Self {
            fuzzy: on("fuzzySearch"),
            tags: on("tags"),
            notes: on("promptNotes"),
            choice_vars: on("choiceVars"),
            skip_file: false,
        }
    }
}

#[derive(Default)]
struct Query {
    phrase: String,
    excludes: Vec<String>,
    conditions: Vec<(bool, bool, String)>,
}

impl Query {
    fn parse(raw: &str) -> Self {
        let mut query = Self::default();
        let lower = raw.to_lowercase();
        for term in lower.split(js_space).filter(|term| !term.is_empty()) {
            let neg = term.starts_with('-') && term.len() > 1;
            let body = if neg { &term[1..] } else { term };
            match body.split_once(':') {
                Some((prefix @ ("tag" | "var"), value)) if !value.is_empty() => {
                    query
                        .conditions
                        .push((prefix == "tag", neg, value.to_owned()));
                }
                _ if neg => {
                    let exclude = fold(body);
                    if !exclude.is_empty() {
                        query.excludes.push(exclude);
                    }
                }
                _ => {
                    if !query.phrase.is_empty() {
                        query.phrase.push(' ');
                    }
                    query.phrase.push_str(term);
                }
            }
        }
        query.phrase = fold(&query.phrase);
        query
    }
}

fn js_space(ch: char) -> bool {
    matches!(ch, '\u{0009}'..='\u{000D}' | ' ' | '\u{00A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
        | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum SearchField {
    Name,
    Text,
    File,
    Variant,
    Tags,
    Notes,
}

impl SearchField {
    fn weight(self) -> u32 {
        match self {
            Self::Name => 6,
            Self::Tags => 4,
            Self::Notes => 1,
            _ => 2,
        }
    }

    fn enabled(self, options: SearchOptions) -> bool {
        match self {
            Self::File => !options.skip_file,
            Self::Tags => options.tags,
            Self::Notes => options.notes,
            _ => true,
        }
    }
}

struct Field {
    text: String,
    tokens: Vec<Range<u32>>,
    kind: SearchField,
    entry_index: usize,
}

impl Field {
    fn words(&self) -> impl Iterator<Item = &str> {
        self.tokens
            .iter()
            .map(|range| &self.text[range.start as usize..range.end as usize])
    }
}

struct Document {
    id: String,
    order: usize,
    signature: u64,
    fields: Vec<Field>,
    tags: HashSet<String>,
    choice_vars: HashSet<String>,
    plain_vars: HashSet<String>,
}

impl Document {
    fn new(p: &Prompt, order: usize, signature: u64) -> Self {
        let mut fields = Vec::new();
        let mut add = |text: &str, kind, entry_index| {
            if !text.is_empty() {
                let text = fold(text);
                let tokens = WORD
                    .find_iter(&text)
                    .map(|word| word.start() as u32..word.end() as u32)
                    .collect();
                fields.push(Field {
                    text,
                    tokens,
                    kind,
                    entry_index,
                });
            }
        };
        add(&p.name, SearchField::Name, 0);
        add(&p.text, SearchField::Text, 0);
        add(&p.file_path, SearchField::File, 0);
        for (i, variant) in p.variants.iter().enumerate() {
            add(variant, SearchField::Variant, i + 1);
        }
        add(&p.tags.join(" "), SearchField::Tags, 0);
        add(&p.notes, SearchField::Notes, 0);

        let mut choice_vars = HashSet::new();
        let mut plain_vars = HashSet::new();
        for entry in std::iter::once(&p.text)
            .chain(&p.variants)
            .filter(|text| text.contains("{?"))
        {
            for (_, _, token) in find_var_tokens(entry) {
                let (name, _, _) = parse_var_token(&token);
                choice_vars.insert(name.to_lowercase());
                let name = token
                    .split(['|', '='])
                    .next()
                    .unwrap_or_default()
                    .trim_matches(js_space);
                plain_vars.insert(name.to_lowercase());
            }
        }
        Self {
            id: p.id.clone(),
            order,
            signature,
            fields,
            tags: p
                .tags
                .iter()
                .map(|t| t.trim_matches(js_space).to_lowercase())
                .collect(),
            choice_vars,
            plain_vars,
        }
    }

    // Sorted and without repeats, so a posting list takes the document once.
    fn grams(&self) -> Vec<u32> {
        let mut all: Vec<u32> = self
            .fields
            .iter()
            .flat_map(|field| grams(&field.text, 3))
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn words(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self.fields.iter().flat_map(Field::words).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn sort_name(&self) -> &str {
        self.fields
            .first()
            .filter(|field| matches!(field.kind, SearchField::Name | SearchField::Text))
            .map_or("", |field| field.text.as_str())
    }

    fn allowed(&self, query: &Query, options: SearchOptions) -> bool {
        let vars = if options.choice_vars {
            &self.choice_vars
        } else {
            &self.plain_vars
        };
        query.conditions.iter().all(|(tag, neg, value)| {
            let values = if *tag { &self.tags } else { vars };
            values.contains(value) != *neg
        }) && !self
            .fields
            .iter()
            .filter(|f| f.kind.enabled(options))
            .any(|f| query.excludes.iter().any(|ex| f.text.contains(ex)))
    }

    fn best(
        &self,
        options: SearchOptions,
        score: impl Fn(&Field) -> u32,
        fuzzy: bool,
    ) -> Option<HitInfo> {
        let mut best = 0;
        let mut matched = None;
        for field in self
            .fields
            .iter()
            .filter(|field| field.kind.enabled(options))
        {
            let score = score(field) * field.kind.weight() / 2;
            if score > best {
                best = score;
                matched = Some(field);
            }
        }
        matched.map(|field| self.hit(best, fuzzy, field.entry_index, Some(field.kind)))
    }

    fn hit(
        &self,
        score: u32,
        fuzzy: bool,
        entry_index: usize,
        field: Option<SearchField>,
    ) -> HitInfo {
        HitInfo {
            score,
            fuzzy,
            entry_index,
            field,
        }
    }
}

// Test hook: how many prompts were hashed on this thread, so a test can prove that a sync after
// one edit hashes that prompt and no other.
#[cfg(test)]
thread_local! {
    pub(crate) static SIGNATURES_COMPUTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn signature(p: &Prompt) -> u64 {
    #[cfg(test)]
    SIGNATURES_COMPUTED.with(|c| c.set(c.get() + 1));
    let mut hash = FastHasher::default();
    (
        &p.name,
        &p.text,
        &p.file_path,
        &p.variants,
        &p.tags,
        &p.notes,
    )
        .hash(&mut hash);
    hash.finish()
}

// How one document matched, without its id: a long result list is ranked on these and only the
// page that is sent gets ids.
#[derive(Clone, Copy)]
struct HitInfo {
    score: u32,
    fuzzy: bool,
    entry_index: usize,
    field: Option<SearchField>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchHit {
    pub(crate) id: String,
    pub(crate) score: u32,
    pub(crate) fuzzy: bool,
    pub(crate) entry_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) field: Option<SearchField>,
}

impl SearchHit {
    fn new(doc: &Document, info: HitInfo) -> Self {
        Self {
            id: doc.id.clone(),
            score: info.score,
            fuzzy: info.fuzzy,
            entry_index: info.entry_index,
            field: info.field,
        }
    }
}

// One page of an answer: the hits at the requested place in the ranking, how many documents matched
// in all, and the matches among the ids the caller asked about whatever their place.
#[derive(Serialize)]
pub(crate) struct SearchPage {
    pub(crate) hits: Vec<SearchHit>,
    pub(crate) total: usize,
    pub(crate) wanted: Vec<SearchHit>,
}

// Slot numbers of the documents holding an entry, ascending.
type Slots = Vec<u32>;

fn slots_add(slots: &mut Slots, slot: u32) {
    // A bulk build and a fresh slot both append; only a reused slot lands in the middle.
    if slots.last().is_none_or(|&last| last < slot) {
        slots.push(slot);
    } else if let Err(at) = slots.binary_search(&slot) {
        slots.insert(at, slot);
    }
}

fn slots_remove(slots: &mut Slots, slot: u32) {
    if let Ok(at) = slots.binary_search(&slot) {
        slots.remove(at);
    }
}

struct WordPosting {
    utf16: Vec<u16>,
    units: u64,
    slots: Slots,
}

fn add_word(words: &mut FastMap<String, WordPosting>, word: &str, slot: u32) {
    if let Some(posting) = words.get_mut(word) {
        slots_add(&mut posting.slots, slot);
    } else {
        let utf16: Vec<_> = word.encode_utf16().collect();
        let posting = WordPosting { units: units_mask(&utf16), utf16, slots: vec![slot] };
        words.insert(word.to_owned(), posting);
    }
}

// What only `old` and what only `new` holds, of two sorted lists without duplicates.
fn sorted_difference<'a, T: Ord + Copy>(old: &'a [T], new: &'a [T]) -> (Vec<T>, Vec<T>) {
    let (mut gone, mut added) = (Vec::new(), Vec::new());
    let (mut a, mut b) = (0, 0);
    while a < old.len() && b < new.len() {
        match old[a].cmp(&new[b]) {
            std::cmp::Ordering::Less => { gone.push(old[a]); a += 1; }
            std::cmp::Ordering::Greater => { added.push(new[b]); b += 1; }
            std::cmp::Ordering::Equal => { a += 1; b += 1; }
        }
    }
    gone.extend_from_slice(&old[a..]);
    added.extend_from_slice(&new[b..]);
    (gone, added)
}

fn units_mask(units: &[u16]) -> u64 {
    units.iter().fold(0, |mask, &u| mask | (1 << (u % 64)))
}

// A library at or above this size builds its documents on every core.
const PARALLEL_MIN: usize = 2048;
// Documents prepared per round of a parallel build, which bounds the memory held outside the index.
const BUILD_CHUNK: usize = 8192;
// The postings are split by key, so a bulk build fills each part on its own thread.
const SHARDS: usize = 16;

fn gram_shard(gram: u32) -> usize {
    (gram.wrapping_mul(0x9E37_79B1) >> 28) as usize
}

fn word_shard(word: &str) -> usize {
    let mut hash = FastHasher::default();
    word.hash(&mut hash);
    (hash.finish() % SHARDS as u64) as usize
}

fn by_shard<T>(items: Vec<T>, shard: impl Fn(&T) -> usize) -> Vec<Vec<T>> {
    let mut parts: Vec<Vec<T>> = (0..SHARDS).map(|_| Vec::new()).collect();
    for item in items {
        parts[shard(&item)].push(item);
    }
    parts
}

// A document with its posting keys, grouped by shard, ready to be attached to the index.
struct Prepared {
    doc: Document,
    grams: Vec<Vec<u32>>,
    words: Vec<Vec<String>>,
}

impl Prepared {
    fn new(p: &Prompt, order: usize, signature: u64) -> Self {
        let doc = Document::new(p, order, signature);
        let grams = by_shard(doc.grams(), |&gram| gram_shard(gram));
        let words = by_shard(
            doc.words().into_iter().map(str::to_owned).collect(),
            |word| word_shard(word),
        );
        Self { doc, grams, words }
    }
}

#[derive(Default)]
struct Shard {
    grams: FastMap<u32, Slots>,
    words: FastMap<String, WordPosting>,
}

#[derive(Default)]
pub(crate) struct SearchIndex {
    slots_by_id: HashMap<String, usize>,
    documents: Vec<Option<Document>>,
    free: Vec<usize>,
    shards: [Shard; SHARDS],
    // False until the first sync, so a search or the warm-up knows the index still has to be built.
    built: bool,
    // The order the next document added at the end of the list takes (see sync_one).
    next_order: usize,
    // Set while sync_one adds a prompt: it takes a new slot at the end, never a freed one.
    append_slot: bool,
}

// How many freed slots sync_one lets pile up before it takes them again.
const MAX_HOLES: usize = 10_000;

// What a phrase can be found in: every document (too short for a trigram), or only those on one
// posting list.
enum Shortlist<'a> {
    Everything,
    Slots(&'a [u32]),
}

impl SearchIndex {
    pub(crate) fn is_built(&self) -> bool {
        self.built
    }

    pub(crate) fn sync(&mut self, prompts: &[Prompt]) {
        self.built = true;
        self.next_order = prompts.len();
        let signatures: Vec<u64> = if prompts.len() >= PARALLEL_MIN {
            par_map(prompts, |p| if p.secret { 0 } else { signature(p) })
        } else {
            prompts.iter().map(signature).collect()
        };
        let mut live = HashSet::with_capacity(prompts.len());
        let mut fresh: Vec<(&Prompt, usize, u64)> = Vec::new();
        for (order, p) in prompts.iter().enumerate().filter(|(_, p)| !p.secret) {
            if !live.insert(p.id.as_str()) {
                // The same id twice: the later entry wins, as it would one by one.
                fresh.retain(|(queued, ..)| queued.id != p.id);
            }
            let signature = signatures[order];
            if let Some(&slot) = self.slots_by_id.get(&p.id) {
                let entry = self.documents[slot].as_mut().unwrap();
                if entry.signature == signature {
                    entry.order = order;
                    continue;
                }
                self.remove(&p.id);
            }
            fresh.push((p, order, signature));
        }
        let removed: Vec<_> = self
            .slots_by_id
            .keys()
            .filter(|id| !live.contains(id.as_str()))
            .cloned()
            .collect();
        for id in removed {
            self.remove(&id);
        }
        if fresh.len() >= PARALLEL_MIN {
            for chunk in fresh.chunks(BUILD_CHUNK) {
                let prepared = par_map(chunk, |&(p, order, signature)| {
                    Prepared::new(p, order, signature)
                });
                self.attach(prepared);
            }
        } else {
            let prepared = fresh
                .into_iter()
                .map(|(p, order, signature)| Prepared::new(p, order, signature))
                .collect();
            self.attach(prepared);
        }
    }

    // The same result as sync(prompts) when the rows named in `changed` and `removed` are the
    // only ones that differ from the last sync (a committed save reports exactly those). Only
    // those prompts are hashed; every other prompt just gets its position refreshed. An index
    // not built yet, or a count that does not add up (an index that drifted from the list),
    // takes the full sync.
    pub(crate) fn sync_delta(&mut self, prompts: &[Prompt], changed: &[String], removed: &[String]) {
        if !self.built {
            self.sync(prompts);
            return;
        }
        for id in removed {
            if self.slots_by_id.contains_key(id) {
                self.remove(id);
            }
        }
        let changed: HashSet<&str> = changed.iter().map(String::as_str).collect();
        let mut live = 0;
        let mut fresh = Vec::new();
        for (order, p) in prompts.iter().enumerate() {
            let touched = changed.contains(p.id.as_str());
            if p.secret {
                if touched && self.slots_by_id.contains_key(&p.id) {
                    self.remove(&p.id);
                }
                continue;
            }
            live += 1;
            match self.slots_by_id.get(&p.id) {
                Some(&slot) if !touched => self.documents[slot].as_mut().unwrap().order = order,
                Some(&slot) => {
                    let signature = signature(p);
                    let entry = self.documents[slot].as_mut().unwrap();
                    if entry.signature == signature {
                        entry.order = order;
                    } else {
                        self.remove(&p.id);
                        fresh.push(Prepared::new(p, order, signature));
                    }
                }
                None => fresh.push(Prepared::new(p, order, signature(p))),
            }
        }
        self.attach(fresh);
        self.next_order = prompts.len();
        if self.slots_by_id.len() != live {
            self.sync(prompts);
        }
    }

    // The sync after a save that wrote the rows of one prompt only (RowChange): that prompt is
    // hashed again, or `removed` dropped, and no other prompt is looked at. The order of the others
    // stays as it is, since it only breaks ties between hits of the same rank: an edited prompt
    // keeps its own, one added at the end of the list ranks behind every other.
    pub(crate) fn sync_one(&mut self, prompts: &[Prompt], put: Option<&Prompt>, removed: Option<&str>) {
        if !self.built {
            self.sync(prompts);
            return;
        }
        if let Some(id) = removed {
            if self.slots_by_id.contains_key(id) {
                self.remove(id);
            }
        }
        let Some(p) = put else { return };
        let held = self.slots_by_id.get(&p.id).copied();
        if p.secret {
            if held.is_some() {
                self.remove(&p.id);
            }
            return;
        }
        let signature = signature(p);
        if let Some(slot) = held {
            let entry = self.documents[slot].as_ref().unwrap();
            if entry.signature == signature {
                return;
            }
            // The same slot is kept: only the postings that differ are touched.
            self.rework(slot, Document::new(p, entry.order, signature));
            return;
        }
        self.next_order += 1;
        // A slot of its own at the end of every posting list: a freed slot is low in the lists
        // and taking it would shift the rest of each list one place. The holes are filled by the
        // next bulk sync, and reused here once too many pile up.
        self.append_slot = self.free.len() < MAX_HOLES;
        self.attach(vec![Prepared::new(p, self.next_order - 1, signature)]);
        self.append_slot = false;
    }

    // Swaps the document in `slot` for `new`, adding the new document's postings and dropping the
    // old one's where the two differ, which for an edit is a few keys rather than all of them.
    fn rework(&mut self, slot: usize, new: Document) {
        let key = slot as u32;
        let old = self.documents[slot].take().unwrap();
        let (old_grams, new_grams) = (old.grams(), new.grams());
        let (gone, added) = sorted_difference(&old_grams, &new_grams);
        for gram in gone {
            let grams = &mut self.shards[gram_shard(gram)].grams;
            let posting = grams.get_mut(&gram).unwrap();
            slots_remove(posting, key);
            if posting.is_empty() {
                grams.remove(&gram);
            }
        }
        for gram in added {
            slots_add(self.shards[gram_shard(gram)].grams.entry(gram).or_default(), key);
        }
        let (old_words, new_words) = (old.words(), new.words());
        let (gone, added) = sorted_difference(&old_words, &new_words);
        for word in gone {
            let words = &mut self.shards[word_shard(word)].words;
            let posting = words.get_mut(word).unwrap();
            slots_remove(&mut posting.slots, key);
            if posting.slots.is_empty() {
                words.remove(word);
            }
        }
        for word in added {
            add_word(&mut self.shards[word_shard(word)].words, word, key);
        }
        self.documents[slot] = Some(new);
    }

    fn attach(&mut self, items: Vec<Prepared>) {
        let mut keys = Vec::with_capacity(items.len());
        for Prepared { doc, grams, words } in items {
            let reused = if self.append_slot { None } else { self.free.pop() };
            let slot = reused.unwrap_or_else(|| {
                self.documents.push(None);
                self.documents.len() - 1
            });
            self.slots_by_id.insert(doc.id.clone(), slot);
            self.documents[slot] = Some(doc);
            keys.push((slot as u32, grams, words));
        }
        let fill = |part: usize, shard: &mut Shard| {
            for (slot, grams, words) in &keys {
                for &gram in &grams[part] {
                    slots_add(shard.grams.entry(gram).or_default(), *slot);
                }
                for word in &words[part] {
                    add_word(&mut shard.words, word, *slot);
                }
            }
        };
        if keys.len() >= PARALLEL_MIN {
            std::thread::scope(|scope| {
                for (part, shard) in self.shards.iter_mut().enumerate() {
                    let fill = &fill;
                    scope.spawn(move || fill(part, shard));
                }
            });
        } else {
            for (part, shard) in self.shards.iter_mut().enumerate() {
                fill(part, shard);
            }
        }
    }

    fn remove(&mut self, id: &str) {
        let slot = self.slots_by_id.remove(id).unwrap();
        let doc = self.documents[slot].take().unwrap();
        let key = slot as u32;
        for gram in doc.grams() {
            let grams = &mut self.shards[gram_shard(gram)].grams;
            let posting = grams.get_mut(&gram).unwrap();
            slots_remove(posting, key);
            if posting.is_empty() {
                grams.remove(&gram);
            }
        }
        for word in doc.words() {
            let words = &mut self.shards[word_shard(word)].words;
            let posting = words.get_mut(word).unwrap();
            slots_remove(&mut posting.slots, key);
            if posting.slots.is_empty() {
                words.remove(word);
            }
        }
        self.free.push(slot);
    }

    // Phrases of one or two bytes have no trigram to look up. They match almost anything in a
    // library of any size, so every document is checked.
    fn phrase_candidates(&self, phrase: &str) -> Option<Shortlist<'_>> {
        if phrase.len() < 3 {
            return Some(Shortlist::Everything);
        }
        let mut smallest: Option<&Slots> = None;
        for gram in grams(phrase, 3) {
            let slots = self.shards[gram_shard(gram)].grams.get(&gram)?;
            if smallest.is_none_or(|best| slots.len() < best.len()) {
                smallest = Some(slots);
            }
        }
        smallest.map(|slots| Shortlist::Slots(slots.as_slice()))
    }

    #[cfg(test)]
    pub(crate) fn search(&self, raw: &str, options: SearchOptions) -> Vec<SearchHit> {
        sort_hits(self.collect(raw, options))
            .into_iter()
            .map(|(doc, info)| SearchHit::new(doc, info))
            .collect()
    }

    // `limit` hits from place `offset` of the ranking (every hit from there on without a limit).
    // Order and scores are those of `search`. `want` names ids whose own hits are returned as well,
    // so a caller holding a short page still knows whether a few chosen prompts matched.
    pub(crate) fn search_page(
        &self,
        raw: &str,
        options: SearchOptions,
        offset: usize,
        limit: Option<usize>,
        want: &HashSet<&str>,
    ) -> SearchPage {
        let ranked = self.collect(raw, options);
        let total = ranked.len();
        let mut wanted = if want.is_empty() {
            Vec::new()
        } else {
            par_filter_map(&ranked, |&(doc, info)| {
                want.contains(doc.id.as_str()).then_some((doc, info))
            })
        };
        wanted.sort_unstable_by(hit_order);
        let page = match limit {
            Some(limit) => top_hits(ranked, offset.saturating_add(limit).min(total)),
            None => sort_hits(ranked),
        };
        let shown = |part: Vec<Ranked>| {
            part.into_iter()
                .map(|(doc, info)| SearchHit::new(doc, info))
                .collect()
        };
        SearchPage {
            hits: shown(page.into_iter().skip(offset).take(limit.unwrap_or(usize::MAX)).collect()),
            total,
            wanted: shown(wanted),
        }
    }

    // Every hit of the query, in no particular order.
    fn collect(&self, raw: &str, options: SearchOptions) -> Vec<Ranked<'_>> {
        let query = Query::parse(raw);
        let phrase = query.phrase.as_str();
        let mut hits = Vec::new();
        let mut exact = if options.fuzzy {
            vec![false; self.documents.len()]
        } else {
            Vec::new()
        };
        if phrase.is_empty() {
            for doc in self
                .documents
                .iter()
                .flatten()
                .filter(|doc| doc.allowed(&query, options))
            {
                hits.push((doc, doc.hit(1, false, 0, None)));
            }
        } else if let Some(shortlist) = self.phrase_candidates(phrase) {
            let score = |field: &Field| {
                if field.text.starts_with(phrase) {
                    120
                } else if field.text.contains(phrase) {
                    100
                } else {
                    0
                }
            };
            let check = |&slot: &u32| {
                let doc = self.documents[slot as usize].as_ref()?;
                if !doc.allowed(&query, options) {
                    return None;
                }
                let hit = doc.best(options, score, false)?;
                Some((slot as usize, doc, hit))
            };
            let everything: Vec<u32>;
            let slots = match shortlist {
                Shortlist::Everything => {
                    everything = (0..self.documents.len() as u32).collect();
                    &everything[..]
                }
                Shortlist::Slots(slots) => slots,
            };
            for (slot, doc, hit) in par_filter_map(slots, check) {
                if options.fuzzy {
                    exact[slot] = true;
                }
                hits.push((doc, hit));
            }
        }

        if options.fuzzy && !phrase.is_empty() && hits.len() < self.slots_by_id.len() {
            self.fuzzy_hits(&query, options, &exact, &mut hits);
        }
        hits
    }

    fn fuzzy_hits<'a>(
        &'a self,
        query: &Query,
        options: SearchOptions,
        exact: &[bool],
        hits: &mut Vec<Ranked<'a>>,
    ) {
        let mut matched_terms = vec![0; self.documents.len()];
        let mut matches = Vec::new();
        for (i, term) in words(&query.phrase).enumerate() {
            let mut any = false;
            let mut matching_words = HashSet::new();
            let term_utf16: Vec<_> = term.encode_utf16().collect();
            let units = units_mask(&term_utf16);
            let max = if term_utf16.len() <= 5 { 1 } else { 2 };
            let mut edit = EditDistance::default();
            for (word, posting) in self.shards.iter().flat_map(|shard| &shard.words) {
                // Each missing unit needs an edit. Mask collisions only admit extra
                // candidates, which still have to pass the substring or distance check.
                if (units & !posting.units).count_ones() as usize > max {
                    continue;
                }
                if word.contains(term) || edit.within(&term_utf16, &posting.utf16, max) {
                    matching_words.insert(word.as_str());
                    for &slot in &posting.slots {
                        let slot = slot as usize;
                        if matched_terms[slot] == i && !exact[slot] {
                            matched_terms[slot] += 1;
                            any = true;
                        }
                    }
                }
            }
            if !any {
                return;
            }
            matches.push(matching_words);
        }
        if matches.is_empty() {
            return;
        }
        let complete: Vec<u32> = matched_terms
            .iter()
            .enumerate()
            .filter(|&(_, &count)| count == matches.len())
            .map(|(slot, _)| slot as u32)
            .collect();
        // A document can contain every token across several fields. Each field still
        // has to match the whole fuzzy query to earn that field's weight.
        let score = |field: &Field| {
            if matches
                .iter()
                .all(|terms| field.words().any(|word| terms.contains(word)))
            {
                40
            } else {
                0
            }
        };
        hits.extend(par_filter_map(&complete, |&slot| {
            let doc = self.documents[slot as usize].as_ref().unwrap();
            if !doc.allowed(query, options) {
                return None;
            }
            Some((doc, doc.best(options, score, true)?))
        }));
    }
}

// A result list below this size is built and sorted on the calling thread.
const PARALLEL_HITS: usize = 8192;
const HIT_CHUNK: usize = 1024;
// A large result list is sorted as this many runs, merged pairwise.
const HIT_RUNS: usize = 16;

// `filter_map` over a slice, spread over all cores when the slice is long. Order is kept.
fn par_filter_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> Option<R> + Sync) -> Vec<R> {
    if items.len() < PARALLEL_HITS {
        return items.iter().filter_map(f).collect();
    }
    par_map_indexed(items.len().div_ceil(HIT_CHUNK), |chunk| {
        let from = chunk * HIT_CHUNK;
        let to = (from + HIT_CHUNK).min(items.len());
        items[from..to].iter().filter_map(&f).collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect()
}

type Ranked<'a> = (&'a Document, HitInfo);

fn hit_order(a: &Ranked, b: &Ranked) -> Ordering {
    b.1.score
        .cmp(&a.1.score)
        .then_with(|| a.0.sort_name().cmp(b.0.sort_name()))
        .then_with(|| a.0.order.cmp(&b.0.order))
}

fn merge_runs<'a>(a: Vec<Ranked<'a>>, b: Vec<Ranked<'a>>) -> Vec<Ranked<'a>> {
    let mut merged = Vec::with_capacity(a.len() + b.len());
    let mut a = a.into_iter().peekable();
    let mut b = b.into_iter().peekable();
    while let (Some(left), Some(right)) = (a.peek(), b.peek()) {
        let next = if hit_order(right, left) == Ordering::Less {
            &mut b
        } else {
            &mut a
        };
        merged.extend(next.next());
    }
    merged.extend(a);
    merged.extend(b);
    merged
}

// Best score first, then by name, then by library order. A long list is cut into runs that are
// sorted and merged on separate threads, since comparing names across 100,000 documents is mostly
// waiting on memory.
fn sort_hits(mut hits: Vec<Ranked>) -> Vec<Ranked> {
    if hits.len() < PARALLEL_HITS {
        hits.sort_unstable_by(hit_order);
        return hits;
    }
    let run = hits.len().div_ceil(HIT_RUNS);
    let mut runs = Vec::with_capacity(HIT_RUNS);
    while !hits.is_empty() {
        runs.push(hits.split_off(hits.len().saturating_sub(run)));
    }
    std::thread::scope(|scope| {
        for run in &mut runs {
            scope.spawn(|| run.sort_unstable_by(hit_order));
        }
    });
    while runs.len() > 1 {
        let mut pairs = Vec::new();
        let mut it = runs.into_iter();
        while let Some(a) = it.next() {
            pairs.push((a, it.next().unwrap_or_default()));
        }
        runs = std::thread::scope(|scope| {
            let handles: Vec<_> = pairs
                .into_iter()
                .map(|(a, b)| scope.spawn(move || merge_runs(a, b)))
                .collect();
            handles
                .into_iter()
                .map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e))
                })
                .collect()
        });
    }
    runs.pop().unwrap_or_default()
}

// The `keep` best hits in order, found without ordering the rest: a long list is cut into runs
// that each keep their own best, and only those survivors are ordered.
fn top_hits(mut hits: Vec<Ranked>, keep: usize) -> Vec<Ranked> {
    if keep == 0 {
        return Vec::new();
    }
    if keep >= hits.len() {
        return sort_hits(hits);
    }
    if hits.len() >= PARALLEL_HITS {
        let run = hits.len().div_ceil(HIT_RUNS);
        hits = std::thread::scope(|scope| {
            let handles: Vec<_> = hits
                .chunks_mut(run)
                .map(|part| {
                    scope.spawn(move || {
                        if part.len() > keep {
                            part.select_nth_unstable_by(keep - 1, hit_order);
                        }
                        part[..keep.min(part.len())].to_vec()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|e| std::panic::resume_unwind(e))
                })
                .collect()
        });
    }
    if hits.len() > keep {
        hits.select_nth_unstable_by(keep - 1, hit_order);
        hits.truncate(keep);
    }
    hits.sort_unstable_by(hit_order);
    hits
}

#[derive(Default)]
struct EditDistance {
    prev: Vec<usize>,
    curr: Vec<usize>,
}

impl EditDistance {
    fn within(&mut self, term: &[u16], word: &[u16], max: usize) -> bool {
        // JS measures typos in UTF-16 units. Truncating a long word also tests the
        // leading prefix, with the same allowed length as the whole-word comparison.
        if word.len() + max < term.len() {
            return false;
        }
        let word = &word[..word.len().min(term.len() + max)];
        let width = word.len() + 1;
        self.prev.clear();
        self.prev.extend(0..width);
        self.curr.resize(width, 0);
        for (i, a) in term.iter().enumerate() {
            self.curr[0] = i + 1;
            let mut row_min = i + 1;
            for (j, b) in word.iter().enumerate() {
                let cell = (self.prev[j] + usize::from(a != b))
                    .min(self.prev[j + 1] + 1)
                    .min(self.curr[j] + 1);
                self.curr[j + 1] = cell;
                row_min = row_min.min(cell);
            }
            if row_min > max {
                return false;
            }
            std::mem::swap(&mut self.prev, &mut self.curr);
        }
        self.prev[width - 1] <= max
    }
}

// The library as far as the index reads it, one entry per prompt. Pictures and every other
// field stay behind, so the copy taken under the store lock stays small; a confidential entry
// is never indexed and brings only what says so.
pub(crate) fn index_copy(prompts: &[Prompt]) -> Vec<Prompt> {
    prompts
        .iter()
        .map(|p| {
            if p.secret {
                return Prompt { id: p.id.clone(), secret: true, ..Default::default() };
            }
            Prompt {
                id: p.id.clone(),
                name: p.name.clone(),
                text: p.text.clone(),
                file_path: p.file_path.clone(),
                variants: p.variants.clone(),
                tags: p.tags.clone(),
                notes: p.notes.clone(),
                ..Default::default()
            }
        })
        .collect()
}

// Builds the index of the loaded library in the background, so neither the start nor the first
// keystroke waits for it. The build runs on a copy of the prompts outside the store lock; the lock
// is held only to take the copy and to bring the finished index up to date with later edits.
pub(crate) fn warm_up(app: &AppHandle) {
    let Some(state) = app.try_state::<Db>() else {
        return;
    };
    let prompts = {
        let store = lock(&state);
        if store.search_index.borrow().is_built() {
            return;
        }
        index_copy(&store.prompts)
    };
    let mut fresh = SearchIndex::default();
    fresh.sync(&prompts);
    drop(prompts);
    let store = lock(&state);
    if !store.search_index.borrow().is_built() {
        *store.search_index.borrow_mut() = fresh;
        store.sync_search_index();
    }
}

// A store swapped in behind the running app (takeover, data folder switch) starts with an unbuilt
// index; building it on a worker right after the swap keeps the first keystroke from building it
// under the store lock. Call it once the lock is released.
pub(crate) fn warm_up_in_background(app: &AppHandle) {
    let h = app.clone();
    std::thread::spawn(move || warm_up(&h));
}

// `limit` / `offset` cut the ranked answer into pages (no limit = every hit); `want` lists ids whose
// own hits come back in `wanted` whatever their place.
#[tauri::command(async)]
pub(crate) fn search_prompts(
    state: State<Db>,
    query: String,
    skip_file: Option<bool>,
    limit: Option<usize>,
    offset: Option<usize>,
    want: Option<Vec<String>>,
) -> SearchPage {
    let store = lock(&state);
    if !store.search_index.borrow().is_built() {
        store.sync_search_index();
    }
    let options = SearchOptions {
        skip_file: skip_file.unwrap_or(false),
        ..SearchOptions::from(&store.settings)
    };
    let want = want.unwrap_or_default();
    let want: HashSet<&str> = want.iter().map(String::as_str).collect();
    let page = store.search_index.borrow().search_page(
        &query,
        options,
        offset.unwrap_or(0),
        limit,
        &want,
    );
    page
}
