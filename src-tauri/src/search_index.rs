use crate::{find_var_tokens, lock, parse_var_token, Db, Prompt, Settings};
use icu_normalizer::DecomposingNormalizer;
use regex::Regex;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::LazyLock;
use tauri::State;

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}]+").unwrap());
static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{M}+").unwrap());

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
    tokens: Vec<Range<usize>>,
    kind: SearchField,
    entry_index: usize,
}

impl Field {
    fn words(&self) -> impl Iterator<Item = &str> {
        self.tokens.iter().map(|range| &self.text[range.clone()])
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
                let tokens = WORD.find_iter(&text).map(|word| word.range()).collect();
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

    fn grams(&self) -> HashSet<u32> {
        self.fields
            .iter()
            .flat_map(|field| (1..=3).flat_map(|size| grams(&field.text, size)))
            .collect()
    }

    fn words(&self) -> HashSet<&str> {
        self.fields.iter().flat_map(Field::words).collect()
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
    ) -> Option<SearchHit> {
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
    ) -> SearchHit {
        SearchHit {
            id: self.id.clone(),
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
    let mut hash = DefaultHasher::new();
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

struct WordPosting {
    utf16: Vec<u16>,
    units: u64,
    slots: HashSet<usize>,
}

fn units_mask(units: &[u16]) -> u64 {
    units.iter().fold(0, |mask, &u| mask | (1 << (u % 64)))
}

#[derive(Default)]
pub(crate) struct SearchIndex {
    slots_by_id: HashMap<String, usize>,
    documents: Vec<Option<Document>>,
    free: Vec<usize>,
    grams: HashMap<u32, HashSet<usize>>,
    words: HashMap<String, WordPosting>,
}

impl SearchIndex {
    pub(crate) fn sync(&mut self, prompts: &[Prompt]) {
        let mut live = HashSet::with_capacity(prompts.len());
        for (order, p) in prompts.iter().enumerate().filter(|(_, p)| !p.secret) {
            live.insert(p.id.as_str());
            let signature = signature(p);
            if let Some(&slot) = self.slots_by_id.get(&p.id) {
                let entry = self.documents[slot].as_mut().unwrap();
                if entry.signature == signature {
                    entry.order = order;
                    continue;
                }
                self.remove(&p.id);
            }
            self.insert(Document::new(p, order, signature));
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
    }

    // The same result as sync(prompts) when the rows named in `changed` and `removed` are the
    // only ones that differ from the last sync (a committed save reports exactly those). Only
    // those prompts are hashed; every other prompt just gets its position refreshed. A count
    // that does not add up (an index that drifted from the list) falls back to the full sync.
    pub(crate) fn sync_delta(&mut self, prompts: &[Prompt], changed: &[String], removed: &[String]) {
        for id in removed {
            if self.slots_by_id.contains_key(id) {
                self.remove(id);
            }
        }
        let changed: HashSet<&str> = changed.iter().map(String::as_str).collect();
        let mut live = 0;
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
                        self.insert(Document::new(p, order, signature));
                    }
                }
                None => self.insert(Document::new(p, order, signature(p))),
            }
        }
        if self.slots_by_id.len() != live {
            self.sync(prompts);
        }
    }

    fn insert(&mut self, doc: Document) {
        let slot = self.free.pop().unwrap_or_else(|| {
            self.documents.push(None);
            self.documents.len() - 1
        });
        for gram in doc.grams() {
            self.grams.entry(gram).or_default().insert(slot);
        }
        for word in doc.words() {
            if let Some(posting) = self.words.get_mut(word) {
                posting.slots.insert(slot);
            } else {
                let utf16: Vec<_> = word.encode_utf16().collect();
                self.words.insert(
                    word.to_owned(),
                    WordPosting {
                        units: units_mask(&utf16),
                        utf16,
                        slots: HashSet::from([slot]),
                    },
                );
            }
        }
        self.slots_by_id.insert(doc.id.clone(), slot);
        self.documents[slot] = Some(doc);
    }

    fn remove(&mut self, id: &str) {
        let slot = self.slots_by_id.remove(id).unwrap();
        let doc = self.documents[slot].take().unwrap();
        for gram in doc.grams() {
            let posting = self.grams.get_mut(&gram).unwrap();
            posting.remove(&slot);
            if posting.is_empty() {
                self.grams.remove(&gram);
            }
        }
        for word in doc.words() {
            let posting = self.words.get_mut(word).unwrap();
            posting.slots.remove(&slot);
            if posting.slots.is_empty() {
                self.words.remove(word);
            }
        }
        self.free.push(slot);
    }

    fn phrase_candidates(&self, phrase: &str) -> Option<&HashSet<usize>> {
        let mut smallest: Option<&HashSet<usize>> = None;
        for gram in grams(phrase, phrase.len().min(3)) {
            let slots = self.grams.get(&gram)?;
            if smallest.is_none_or(|best| slots.len() < best.len()) {
                smallest = Some(slots);
            }
        }
        smallest
    }

    pub(crate) fn search(&self, raw: &str, options: SearchOptions) -> Vec<SearchHit> {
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
        } else if let Some(candidates) = self.phrase_candidates(phrase) {
            for &slot in candidates {
                let doc = self.documents[slot].as_ref().unwrap();
                if !doc.allowed(&query, options) {
                    continue;
                }
                let score = |field: &Field| {
                    if field.text.starts_with(phrase) {
                        120
                    } else if field.text.contains(phrase) {
                        100
                    } else {
                        0
                    }
                };
                if let Some(hit) = doc.best(options, score, false) {
                    if options.fuzzy {
                        exact[slot] = true;
                    }
                    hits.push((doc, hit));
                }
            }
        }

        if options.fuzzy && !phrase.is_empty() && hits.len() < self.slots_by_id.len() {
            self.fuzzy_hits(&query, options, &exact, &mut hits);
        }
        // The library reapplies its locale-aware display order when it combines these
        // scores with confidential prompts and OCR results.
        hits.sort_unstable_by(|(a_doc, a), (b_doc, b)| {
            b.score
                .cmp(&a.score)
                .then_with(|| a_doc.sort_name().cmp(b_doc.sort_name()))
                .then_with(|| a_doc.order.cmp(&b_doc.order))
        });
        hits.into_iter().map(|(_, hit)| hit).collect()
    }

    fn fuzzy_hits<'a>(
        &'a self,
        query: &Query,
        options: SearchOptions,
        exact: &[bool],
        hits: &mut Vec<(&'a Document, SearchHit)>,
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
            for (word, posting) in &self.words {
                // Each missing unit needs an edit. Mask collisions only admit extra
                // candidates, which still have to pass the substring or distance check.
                if (units & !posting.units).count_ones() as usize > max {
                    continue;
                }
                if word.contains(term) || edit.within(&term_utf16, &posting.utf16, max) {
                    matching_words.insert(word.as_str());
                    for &slot in &posting.slots {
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
        for (slot, count) in matched_terms.into_iter().enumerate() {
            if count != matches.len() {
                continue;
            }
            let doc = self.documents[slot].as_ref().unwrap();
            if !doc.allowed(query, options) {
                continue;
            }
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
            if let Some(hit) = doc.best(options, score, true) {
                hits.push((doc, hit));
            }
        }
    }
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

#[tauri::command(async)]
pub(crate) fn search_prompts(
    state: State<Db>,
    query: String,
    skip_file: Option<bool>,
) -> Vec<SearchHit> {
    let store = lock(&state);
    let options = SearchOptions {
        skip_file: skip_file.unwrap_or(false),
        ..SearchOptions::from(&store.settings)
    };
    let hits = store.search_index.borrow().search(&query, options);
    hits
}
