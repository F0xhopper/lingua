//! Data access: the read-only corpus (a local SQLite file) and the learner's own data
//! (SQLite locally, Postgres on Supabase), reached through the `Db` interface.

use crate::db::{Db, Row, Sqlite, Val};
use crate::paths::{self, DAY};
use crate::skills;
use crate::vals;
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// The user id used in local development.
pub const LOCAL_USER: &str = "local";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Source {
    /// Authentic text from the Vulgate treebank.
    #[serde(rename = "v")]
    Vulgate,
    /// A practice sentence composed by the model. Never presented as Scripture.
    #[serde(rename = "g")]
    Generated,
}

impl Source {
    pub fn code(self) -> &'static str {
        match self {
            Source::Vulgate => "v",
            Source::Generated => "g",
        }
    }
    pub fn from_code(c: &str) -> Source {
        if c == "g" {
            Source::Generated
        } else {
            Source::Vulgate
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Word {
    pub form: String,
    pub lemma: String,
    #[serde(default)]
    pub pos: String,
    #[serde(default)]
    pub morph: String,
    /// Readable parse, e.g. "verb: 3rd sg. perfect indicative active".
    pub parse: String,
    pub gloss: String,
    /// True when no space follows this word (enclitics).
    #[serde(default)]
    pub glue: bool,
    /// The punctuation that follows this word in a modern edition ("" for none). The
    /// treebank has none: it is worked out from the syntax when the sentence is loaded.
    #[serde(default)]
    pub after: String,
    /// The dictionary form with its long vowels marked ("" when it is not known).
    #[serde(default)]
    pub long: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Exercise {
    pub source: Source,
    pub id: i64,
    pub citation: String,
    pub text: String,
    pub reference: String,
    pub words: Vec<Word>,
    pub skills: Vec<String>,
    pub difficulty: f64,
    /// The preceding sentence, for context.
    pub context: Option<String>,
    pub book_id: i64,
    /// The other sentences of the same verse that come first. The reference is the English
    /// of the whole verse, so the learner is shown the whole verse it belongs to.
    #[serde(default)]
    pub before: Vec<String>,
    /// The other sentences of the same verse that follow.
    #[serde(default)]
    pub after: Vec<String>,
    /// The words that stand in front of the sentence on the page: the earlier part of its
    /// verse, or else the sentence before. Shown in grey, and never to be translated.
    #[serde(default)]
    pub lead: Vec<Word>,
    /// The words that follow it in its verse.
    #[serde(default)]
    pub trail: Vec<Word>,
}

/// Words that leave a sentence hanging when it ends on one: the treebank has cut it off
/// from the clause they lead into ("propterea dixi quia").
const DANGLING: [&str; 16] = ["quia", "quod", "quoniam", "ut", "ne", "si", "nisi", "et", "sed", "aut", "vel", "atque", "ac", "cum", "dum", "que"];
/// The fewest words that make something worth translating on its own.
const STANDS_MIN: usize = 4;

impl Exercise {
    /// True when the sentence ends by announcing speech that is not part of it.
    pub fn opens_speech(&self) -> bool {
        self.words.last().is_some_and(|w| w.after == ":")
    }

    /// True when this is a whole thought, fit to be translated by itself: not a couple of
    /// words, not the introduction to something said, and not cut off at a conjunction.
    pub fn stands(&self) -> bool {
        let Some(last) = self.words.last() else { return false };
        self.source != Source::Vulgate || (self.words.len() >= STANDS_MIN && !self.opens_speech() && !DANGLING.contains(&last.lemma.to_lowercase().as_str()))
    }
}

/// A sentence set for translation on its own has at least this many words, where its verse
/// has more to give, and a joined one no more than `UNIT_MAX`.
pub const UNIT_MIN: i64 = 6;
const UNIT_MAX: i64 = 26;
/// How much harder than the chosen sentence a neighbour may be and still be joined to it.
const UNIT_HARDER: f64 = 10.0;
/// Below this level a joined sentence is kept to `BEGINNER_MAX` words and `BEGINNER_REACH` in difficulty.
const BEGINNER: f64 = 15.0;
const BEGINNER_MAX: i64 = 8;
const BEGINNER_REACH: f64 = 18.0;
/// Words that tie a sentence to the one before: it gives that one's reason or its consequence.
const LEANING: [&str; 6] = ["enim", "nam", "namque", "ergo", "igitur", "itaque"];
/// A word met this many times or fewer in the whole text is rare.
const RARE_FREQ: f64 = 2.0;

#[derive(Clone, Debug, Serialize)]
pub struct Book {
    pub id: i64,
    pub name: String,
    pub chapters: i64,
    pub sentences: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ScopeItem {
    pub book_id: i64,
    pub from: i64,
    pub to: i64,
}

/// The books and chapters practice is drawn from. Empty means everything.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Scope {
    pub items: Vec<ScopeItem>,
}

impl Scope {
    /// SQL condition over a `sentences` row aliased `s`. Values are integers, so inlining is safe.
    pub fn sql(&self) -> String {
        if self.items.is_empty() {
            return "1".into();
        }
        let parts: Vec<String> =
            self.items.iter().map(|i| format!("(s.book_id={} AND s.chapter BETWEEN {} AND {})", i.book_id, i.from, i.to)).collect();
        format!("({})", parts.join(" OR "))
    }
}

/// Evidence for one skill.
#[derive(Clone, Copy, Debug, Default)]
pub struct SkillState {
    pub ok: f64,
    pub bad: f64,
    pub last_ts: i64,
}

/// What the learner is taken to know, and how much of the text that covers.
pub struct Coverage {
    pub known: usize,
    pub total: usize,
    /// Share of running words in the corpus whose lemma is known.
    pub of_text: f64,
    /// Words the learner has shown they know (read correctly three times). Names are not counted.
    pub evidenced: usize,
    /// Share of running words covered by those words and by names.
    pub evidenced_of_text: f64,
}

/// A word the learner looked up, marked or got wrong, with its place in the review schedule.
#[derive(Clone, Debug, Serialize)]
pub struct TrackedWord {
    pub lemma: String,
    /// The dictionary form with its long vowels marked, or "".
    pub long: String,
    pub gloss: String,
    pub due: i64,
    pub ivl: i64,
    pub lapses: i64,
    pub last_ts: i64,
}

struct LemmaInfo {
    lemma: String,
    pos: String,
    rank: i64,
    freq: f64,
}

pub struct Store {
    /// The corpus: read-only.
    pub corpus: Connection,
    /// The learner's data.
    pub db: Box<dyn Db>,
    pub user: String,
    /// Seconds east of UTC of the learner's clock, when it is not this machine's.
    pub tz_offset: Option<i64>,
    /// Put in front of every key in the cache of questions. Empty in use, where the cache
    /// is shared by every learner; the tests set it, so that one test's questions are not
    /// found by another running against the same database.
    pub cache_scope: String,
    lemmas: RefCell<Option<Vec<LemmaInfo>>>,
    known: RefCell<Option<HashSet<String>>>,
    glosses: RefCell<Option<HashMap<String, String>>>,
    duplicates: RefCell<Option<HashSet<i64>>>,
    /// Dictionary forms with long vowels marked. Empty when the corpus was built before
    /// they were added.
    longs: RefCell<Option<HashMap<String, String>>>,
    /// Set when a query on the learner's data fails, so the request can be refused
    /// instead of carrying on as if there were no data.
    failed: std::cell::Cell<bool>,
}

impl Store {
    /// The local store, used by the evaluation commands.
    pub fn open() -> Result<Store> {
        Store::open_at(&paths::corpus_db(), &paths::user_db())
    }

    pub fn open_at(corpus: &Path, user: &Path) -> Result<Store> {
        Store::with_db(corpus, Box::new(Sqlite::open(user)?), LOCAL_USER)
    }

    pub fn with_db(corpus: &Path, db: Box<dyn Db>, user: &str) -> Result<Store> {
        if !corpus.exists() {
            bail!("No corpus found at {}. Run `lingua build-corpus` first.", corpus.display());
        }
        let conn = Connection::open_with_flags(corpus, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX)
            .context("opening the corpus")?;
        Ok(Store { corpus: conn, db, user: user.to_string(), tz_offset: None, cache_scope: String::new(), lemmas: RefCell::new(None), known: RefCell::new(None), glosses: RefCell::new(None), duplicates: RefCell::new(None), longs: RefCell::new(None), failed: std::cell::Cell::new(false) })
    }

    // ---- plumbing ----

    fn with_user(&self, params: Vec<Val>) -> Vec<Val> {
        let mut p = Vec::with_capacity(params.len() + 1);
        p.push(Val::User(self.user.clone()));
        p.extend(params);
        p
    }

    /// Query the learner's data. `?1` is the user id; `params` start at `?2`.
    pub fn uq(&self, sql: &str, params: Vec<Val>) -> Vec<Row> {
        match self.db.query(sql, &self.with_user(params)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("query failed: {e:#}");
                self.failed.set(true);
                Vec::new()
            }
        }
    }

    /// Change the learner's data. `?1` is the user id; `params` start at `?2`.
    pub fn ux(&self, sql: &str, params: Vec<Val>) -> Result<u64> {
        self.db.exec(sql, &self.with_user(params))
    }

    /// A single integer from the learner's data (0 when there is no row).
    pub fn scalar(&self, sql: &str, params: Vec<Val>) -> i64 {
        self.uq(sql, params).first().map(|r| r.i(0)).unwrap_or(0)
    }

    /// True if any read of the learner's data has failed on this store.
    pub fn failed(&self) -> bool {
        self.failed.get()
    }

    /// Run `f` as one transaction on the learner's data. It is rolled back on an error and
    /// also if `f` panics, so a pooled connection is never handed back mid-transaction.
    pub fn transaction<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        struct Guard<'a>(&'a dyn Db, bool);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                if !self.1 {
                    let _ = self.0.batch("ROLLBACK");
                }
            }
        }
        self.db.batch("BEGIN")?;
        let mut guard = Guard(self.db.as_ref(), false);
        let out = f()?;
        self.db.batch("COMMIT")?;
        guard.1 = true;
        Ok(out)
    }

    /// The end of the learner's day. Anything due by then counts as due today, so an
    /// evening session followed by a morning one does not push every review back a day.
    pub fn day_end(&self) -> i64 {
        self.day_start() + DAY
    }

    /// Count a request to the model against the learner's allowance for the day, kept with
    /// their data so it survives restarts. False when the allowance is used up.
    pub fn spend(&self, limit: u32) -> bool {
        // The UTC day, not the learner's: the clock a browser reports must not be able to reset it.
        let day = (paths::now() / DAY).to_string();
        let used = self.calls_today();
        if used >= limit {
            return false;
        }
        self.set_pref("ai_calls", &format!("{day}:{}", used + 1)).is_ok()
    }

    /// Requests to the model so far today.
    pub fn calls_today(&self) -> u32 {
        let day = (paths::now() / DAY).to_string();
        self.pref("ai_calls").and_then(|v| v.split_once(':').filter(|(d, _)| *d == day).and_then(|(_, n)| n.parse().ok())).unwrap_or(0)
    }

    /// Unix time of the most recent midnight on the learner's clock.
    pub fn day_start(&self) -> i64 {
        match self.tz_offset {
            Some(off) => {
                let local = paths::now() + off;
                local - local.rem_euclid(DAY) - off
            }
            None => paths::day_start(),
        }
    }

    /// The learner's day number for a timestamp (days since the epoch, on their clock).
    pub fn day_of(&self, ts: i64) -> i64 {
        let off = self.tz_offset.unwrap_or_else(|| {
            // This machine's offset, from where its midnight falls in UTC.
            let m = paths::day_start().rem_euclid(DAY);
            if m > DAY / 2 { DAY - m } else { -m }
        });
        (ts + off).div_euclid(DAY)
    }

    fn invalidate(&self) {
        *self.known.borrow_mut() = None;
    }

    // ---- preferences ----

    pub fn pref(&self, key: &str) -> Option<String> {
        self.uq("SELECT value FROM prefs WHERE user_id=?1 AND key=?2", vals![key]).first().and_then(|r| r.opt_s(0))
    }

    pub fn set_pref(&self, key: &str, value: &str) -> Result<()> {
        self.ux(
            "INSERT INTO prefs(user_id, key, value) VALUES(?1,?2,?3) ON CONFLICT(user_id, key) DO UPDATE SET value=excluded.value",
            vals![key, value],
        )?;
        Ok(())
    }

    pub fn ability(&self) -> Option<f64> {
        self.pref("ability").and_then(|v| v.parse().ok())
    }

    pub fn set_ability(&self, a: f64) -> Result<()> {
        self.invalidate();
        self.set_pref("ability", &format!("{:.3}", a.clamp(0.0, 100.0)))
    }

    /// The English of other verses near a sentence in its book: what the
    /// placement check sets beside the right one. They share its people and its words, so
    /// telling them apart takes reading the Latin.
    pub fn nearby_english(&self, ex: &Exercise, n: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Ok(mut st) = self.corpus.prepare(
            "SELECT reference FROM sentences WHERE book_id=?1 AND id BETWEEN ?2 - 14 AND ?2 + 14 AND id != ?2 AND reference != '' AND reference != ?3
             ORDER BY abs(id - ?2)",
        ) {
            if let Ok(rows) = st.query_map(params![ex.book_id, ex.id, ex.reference], |r| r.get::<_, String>(0)) {
                for r in rows.flatten() {
                    if !out.contains(&r) {
                        out.push(r);
                    }
                }
            }
        }
        // Of those, the ones nearest the right one in length: a short sentence among long
        // verses could be picked out without reading a word.
        let want = ex.reference.len() as i64;
        out.sort_by_key(|r| (r.len() as i64 - want).abs());
        out.truncate(n);
        out
    }

    /// Put the learner at a level by placement (a starting point chosen, the placement check,
    /// or starting again), as distinct from the level moving through work done. The band
    /// shown starts afresh from the new level.
    pub fn place(&self, a: f64) -> Result<()> {
        self.set_ability(a)?;
        self.ux("DELETE FROM prefs WHERE user_id=?1 AND key='band'", vals![])?;
        Ok(())
    }

    fn list_pref(&self, key: &str) -> Vec<String> {
        self.pref(key).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    pub fn focus(&self) -> Vec<String> {
        self.list_pref("focus")
    }
    pub fn avoid(&self) -> Vec<String> {
        self.list_pref("avoid")
    }
    pub fn set_focus(&self, v: &[String]) -> Result<()> {
        self.set_pref("focus", &serde_json::to_string(v)?)
    }
    pub fn set_avoid(&self, v: &[String]) -> Result<()> {
        self.set_pref("avoid", &serde_json::to_string(v)?)
    }

    pub fn scope(&self) -> Scope {
        self.pref("scope").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }
    pub fn set_scope(&self, s: &Scope) -> Result<()> {
        self.set_pref("scope", &serde_json::to_string(s)?)
    }

    // ---- corpus ----

    pub fn books(&self) -> Result<Vec<Book>> {
        let mut st = self.corpus.prepare("SELECT id, name, chapters, sentences FROM books WHERE sentences > 0 ORDER BY id")?;
        let rows = st.query_map([], |r| Ok(Book { id: r.get(0)?, name: r.get(1)?, chapters: r.get(2)?, sentences: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The average difficulty of each book's sentences, on the same 0 to 100 scale as the level.
    pub fn book_difficulty(&self) -> HashMap<i64, f64> {
        let mut out = HashMap::new();
        if let Ok(mut st) = self.corpus.prepare("SELECT book_id, avg(difficulty) FROM sentences GROUP BY book_id") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?))) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// The books in the order worth reading them: easiest first. Books that are only
    /// partly in the corpus (a handful of sentences) come last, whatever their difficulty.
    pub fn reading_path(&self) -> Vec<Book> {
        let hard = self.book_difficulty();
        let mut books = self.books().unwrap_or_default();
        let key = |b: &Book| (b.sentences < 150, hard.get(&b.id).copied().unwrap_or(100.0));
        books.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap());
        books
    }

    /// True when the learner's place in a book is at its last sentence.
    pub fn book_finished(&self, book_id: i64) -> bool {
        let last: i64 = self.corpus.query_row("SELECT coalesce(max(id), 0) FROM sentences WHERE book_id=?1", params![book_id], |r| r.get(0)).unwrap_or(0);
        self.bookmark(book_id).map(|m| m >= last).unwrap_or(false)
    }

    /// The book to read next: the one being read if it is not finished, otherwise the
    /// easiest book not yet finished.
    pub fn recommended_book(&self) -> Option<Book> {
        let path = self.reading_path();
        if let Some(b) = self.last_book().and_then(|id| path.iter().find(|b| b.id == id)) {
            if !self.book_finished(b.id) {
                return Some(b.clone());
            }
        }
        path.into_iter().find(|b| !self.book_finished(b.id))
    }

    pub fn scope_label(&self, scope: &Scope) -> String {
        if scope.items.is_empty() {
            return "Whole New Testament".into();
        }
        let books = self.books().unwrap_or_default();
        let parts: Vec<String> = scope
            .items
            .iter()
            .map(|i| {
                let b = books.iter().find(|b| b.id == i.book_id);
                let name = b.map(|b| b.name.clone()).unwrap_or_else(|| "?".into());
                match b {
                    Some(b) if i.from <= 1 && i.to >= b.chapters => name,
                    _ => format!("{} {}-{}", name, i.from, i.to),
                }
            })
            .collect();
        if parts.len() > 4 {
            format!("{} and {} more", parts[..3].join(", "), parts.len() - 3)
        } else {
            parts.join(", ")
        }
    }

    pub fn count_scope(&self, scope: &Scope) -> i64 {
        self.corpus.query_row(&format!("SELECT count(*) FROM sentences s WHERE {}", scope.sql()), [], |r| r.get(0)).unwrap_or(0)
    }

    /// Number of sentences per skill within a scope.
    pub fn skill_counts(&self, scope: &Scope) -> HashMap<String, i64> {
        let sql = format!(
            "SELECT k.skill, count(*) FROM sentence_skills k JOIN sentences s ON s.id=k.sentence_id WHERE {} GROUP BY k.skill",
            scope.sql()
        );
        let mut out = HashMap::new();
        if let Ok(mut st) = self.corpus.prepare(&sql) {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                for r in rows.flatten() {
                    out.insert(r.0, r.1);
                }
            }
        }
        out
    }

    fn load_glosses(&self) {
        if self.glosses.borrow().is_some() {
            return;
        }
        let mut map = HashMap::new();
        if let Ok(rows) = self.db.query("SELECT lemma, gloss FROM gloss_cache", &[]) {
            for r in rows {
                map.insert(r.s(0), r.s(1));
            }
        }
        *self.glosses.borrow_mut() = Some(map);
    }

    pub fn gloss(&self, lemma: &str) -> String {
        let g: Option<String> = self.corpus.query_row("SELECT gloss FROM lemmas WHERE lemma=?1", params![lemma], |r| r.get(0)).optional().ok().flatten();
        match g {
            Some(g) if !g.is_empty() => g,
            _ => {
                self.load_glosses();
                self.glosses.borrow().as_ref().and_then(|m| m.get(lemma).cloned()).unwrap_or_default()
            }
        }
    }

    /// The dictionary form of a lemma with its long vowels marked, or "" when it is not
    /// known (or the corpus was built before these were added).
    pub fn long(&self, lemma: &str) -> String {
        if self.longs.borrow().is_none() {
            let mut map = HashMap::new();
            if let Ok(mut st) = self.corpus.prepare("SELECT lemma, long FROM lemmas WHERE long != ''") {
                if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    map.extend(rows.flatten());
                }
            }
            *self.longs.borrow_mut() = Some(map);
        }
        self.longs.borrow().as_ref().and_then(|m| m.get(lemma).cloned()).unwrap_or_default()
    }

    /// Glosses looked up from the model are shared by every learner.
    pub fn cache_gloss(&self, lemma: &str, gloss: &str) -> Result<()> {
        self.db.exec(
            "INSERT INTO gloss_cache(lemma, gloss) VALUES(?1,?2) ON CONFLICT(lemma) DO UPDATE SET gloss=excluded.gloss",
            &vals![lemma, gloss],
        )?;
        if let Some(m) = self.glosses.borrow_mut().as_mut() {
            m.insert(lemma.to_string(), gloss.to_string());
        }
        Ok(())
    }

    /// The questions written for a passage, if any reader has had them before.
    pub fn cached_questions(&self, key: &str) -> Option<String> {
        self.db.query("SELECT questions FROM question_cache WHERE key=?1", &vals![format!("{}{key}", self.cache_scope)]).ok()?.first().and_then(|r| r.opt_s(0))
    }

    /// Questions written by the model are shared by every learner who reads the passage.
    pub fn cache_questions(&self, key: &str, questions: &str) -> Result<()> {
        self.db.exec("INSERT INTO question_cache(key, questions) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET questions=excluded.questions", &vals![format!("{}{key}", self.cache_scope), questions])?;
        Ok(())
    }

    /// The most frequent lemmas, used to keep composed sentences within known vocabulary.
    pub fn top_lemmas(&self, n: i64) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.corpus.prepare("SELECT lemma FROM lemmas WHERE pos NOT IN ('Ne','F-') ORDER BY rank LIMIT ?1") {
            if let Ok(rows) = st.query_map(params![n], |r| r.get::<_, String>(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn load(&self, source: Source, id: i64) -> Result<Exercise> {
        match source {
            Source::Vulgate => self.load_vulgate(id),
            Source::Generated => self.load_generated(id),
        }
    }

    /// The words of one sentence, with their meanings, parses and the punctuation worked out
    /// from the syntax.
    fn sentence_words(&self, id: i64, reference: &str) -> Result<Vec<Word>> {
        let mut st = self.corpus.prepare("SELECT form, lemma, pos, morph, after, head_idx, relation FROM tokens WHERE sentence_id=?1 ORDER BY idx")?;
        let rows = st.query_map(params![id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<i64>>(5)?,
                r.get::<_, Option<String>>(6)?.unwrap_or_default(),
            ))
        })?;
        let mut words = Vec::new();
        let mut syntax: Vec<(Option<usize>, String)> = Vec::new();
        for r in rows {
            let (form, lemma, pos, morph, after, head, relation) = r?;
            let parse = skills::describe(&pos, &morph);
            let gloss = self.gloss(&lemma);
            let long = self.long(&lemma);
            syntax.push((head.and_then(|h| usize::try_from(h).ok()), relation));
            words.push(Word { form, lemma, pos, morph, parse, gloss, glue: after.is_empty(), after: String::new(), long });
        }
        if let Some(last) = words.last_mut() {
            last.glue = false;
        }
        let toks: Vec<crate::punct::Tok> =
            words.iter().zip(&syntax).map(|(w, (head, relation))| crate::punct::Tok { lemma: &w.lemma, pos: &w.pos, morph: &w.morph, relation, head: *head }).collect();
        let marks = crate::punct::punctuate(&toks, reference);
        drop(toks);
        let last = words.len().saturating_sub(1);
        for (i, (w, mark)) in words.iter_mut().zip(marks).enumerate() {
            // Nothing comes between a word and the enclitic joined to it.
            if !w.glue || i == last {
                w.after = mark;
            }
        }
        Ok(words)
    }

    fn load_vulgate(&self, id: i64) -> Result<Exercise> {
        let (book_id, chapter, citation, text, reference, difficulty): (i64, i64, String, String, String, f64) = self
            .corpus
            .query_row("SELECT book_id, chapter, citation, text, reference, difficulty FROM sentences WHERE id=?1", params![id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .with_context(|| format!("sentence {id} not found"))?;
        let words = self.sentence_words(id, &reference)?;
        let mut st = self.corpus.prepare("SELECT skill FROM sentence_skills WHERE sentence_id=?1")?;
        let skills: Vec<String> = st.query_map(params![id], |r| r.get(0))?.flatten().collect();
        let prev: Option<(String, String)> = self
            .corpus
            .query_row("SELECT text, reference FROM sentences WHERE id=?1 AND book_id=?2 AND chapter=?3", params![id - 1, book_id, chapter], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let context = prev.as_ref().map(|p| p.0.clone());
        // The sentences that share this one's English: the rest of its verse, either side.
        let (mut before, mut after) = (Vec::new(), Vec::new());
        let mut st = self.corpus.prepare(
            "SELECT id, text FROM sentences WHERE id BETWEEN ?1 AND ?2 AND id<>?3 AND book_id=?4 AND chapter=?5 AND reference=?6 ORDER BY id",
        )?;
        let rest = st.query_map(params![id - 12, id + 12, id, book_id, chapter, reference], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        // The same text as words, so that what stands around the sentence can be opened too.
        let (mut lead, mut trail) = (Vec::new(), Vec::new());
        for (other, text) in rest.flatten() {
            let words = self.sentence_words(other, &reference)?;
            if other < id {
                before.push(text);
                lead.extend(words);
            } else {
                after.push(text);
                trail.extend(words);
            }
        }
        drop(st);
        // With nothing earlier in its own verse, the sentence before stands in front of it.
        if let Some((_, theirs)) = prev.filter(|_| before.is_empty()) {
            lead = self.sentence_words(id - 1, &theirs)?;
        }
        Ok(Exercise { source: Source::Vulgate, id, citation, text, reference, words, skills, difficulty, context, book_id, before, after, lead, trail })
    }

    /// The sentence as it is set for translation on its own. The treebank cuts a verse into
    /// very small pieces, and three words that lean on what was just said ("quadriduanus enim
    /// est") are not a thought to translate. A short sentence, or one that gives the reason
    /// for the one before, is joined with its neighbours in the same verse. Returns the
    /// exercise and the sentences it is made of.
    pub fn load_unit(&self, id: i64) -> Result<(Exercise, Vec<i64>)> {
        let ids = self.unit_ids(id);
        if ids.len() < 2 {
            return Ok((self.load_vulgate(id)?, vec![id]));
        }
        let mut parts = ids.iter().map(|i| self.load_vulgate(*i)).collect::<Result<Vec<_>>>()?;
        let last = parts.pop().expect("a unit has parts");
        let mut unit = parts.remove(0);
        // The unit keeps the chosen sentence's identity: attempts and reviews are of that one.
        unit.id = id;
        for part in parts.into_iter().chain([last]) {
            unit.text = format!("{} {}", unit.text, part.text);
            unit.words.extend(part.words);
            for k in part.skills {
                if !unit.skills.contains(&k) {
                    unit.skills.push(k);
                }
            }
            unit.difficulty = unit.difficulty.max(part.difficulty);
            unit.after = part.after;
            unit.trail = part.trail;
        }
        Ok((unit, ids))
    }

    /// Which sentences of a verse are set together with this one, in order.
    fn unit_ids(&self, id: i64) -> Vec<i64> {
        let alone = vec![id];
        let Ok((book_id, chapter, reference)) = self.corpus.query_row("SELECT book_id, chapter, reference FROM sentences WHERE id=?1", params![id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
        }) else {
            return alone;
        };
        if reference.is_empty() {
            return alone;
        }
        let mut verse: Vec<(i64, i64, f64)> = Vec::new();
        if let Ok(mut st) = self.corpus.prepare("SELECT id, n_tokens, difficulty FROM sentences WHERE id BETWEEN ?1 AND ?2 AND book_id=?3 AND chapter=?4 AND reference=?5 ORDER BY id") {
            if let Ok(rows) = st.query_map(params![id - 12, id + 12, book_id, chapter, reference], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))) {
                verse.extend(rows.flatten());
            }
        }
        let Some(at) = verse.iter().position(|v| v.0 == id) else { return alone };
        // A sentence that opens with "for" or "therefore" answers the one before it.
        let leans = self
            .corpus
            .prepare("SELECT lemma FROM tokens WHERE sentence_id=?1 ORDER BY idx LIMIT 3")
            .and_then(|mut st| st.query_map(params![id], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().any(|l| LEANING.contains(&l.as_str()))))
            .unwrap_or(false);
        let (mut lo, mut hi, mut total) = (at, at, verse[at].1);
        // A neighbour much harder than the sentence chosen would make the whole too hard for
        // the learner it was chosen for. One that answers the sentence before is given more room.
        let ability = self.ability().unwrap_or(crate::learner::START_LEVEL);
        let reach = (verse[at].2 + if leans { 2.0 * UNIT_HARDER } else { UNIT_HARDER }).max(ability - 8.0);
        // At the very start everything stays short and easy, joined or not.
        let (reach, most) = if ability < BEGINNER { (reach.min(BEGINNER_REACH), BEGINNER_MAX) } else { (reach, UNIT_MAX) };
        let fits = |total: i64, other: usize| total + verse[other].1 <= most && verse[other].2 <= reach;
        // Only sentences next to each other in the text are joined.
        let prev = |lo: usize| (lo > 0 && verse[lo - 1].0 == verse[lo].0 - 1).then(|| lo - 1);
        let next = |hi: usize| (hi + 1 < verse.len() && verse[hi + 1].0 == verse[hi].0 + 1).then(|| hi + 1);
        if leans {
            if let Some(p) = prev(lo).filter(|p| fits(total, *p)) {
                total += verse[p].1;
                lo = p;
            }
        }
        while total < UNIT_MIN {
            if let Some(p) = prev(lo).filter(|p| fits(total, *p)) {
                total += verse[p].1;
                lo = p;
            } else if let Some(n) = next(hi).filter(|n| fits(total, *n)) {
                total += verse[n].1;
                hi = n;
            } else {
                break;
            }
        }
        // A sentence that only says who is speaking ("et dixit ad eos:") is set with what
        // was said, where that is within reach.
        while self.load_vulgate(verse[hi].0).map(|ex| ex.opens_speech()).unwrap_or(false) {
            let Some(n) = next(hi).filter(|n| fits(total, *n)) else { break };
            total += verse[n].1;
            hi = n;
        }
        verse[lo..=hi].iter().map(|v| v.0).collect()
    }

    /// True for a word already in the review schedule.
    pub fn tracked(&self, lemma: &str) -> bool {
        self.scalar("SELECT COUNT(*) FROM lemma_state WHERE user_id=?1 AND lemma=?2", vals![lemma]) > 0
    }

    /// True for a word met only once or twice in the whole text. Such a word is not worth
    /// a place in the review schedule: its meaning is simply given wherever it turns up.
    pub fn rare(&self, lemma: &str) -> bool {
        self.load_lemmas();
        self.lemmas.borrow().as_ref().and_then(|all| all.iter().find(|l| l.lemma == lemma).map(|l| l.freq <= RARE_FREQ && l.pos != "Ne" && l.pos != "F-")).unwrap_or(false)
    }

    fn load_generated(&self, id: i64) -> Result<Exercise> {
        let rows = self.uq("SELECT topic, text, translation, skills, tokens, difficulty FROM generated WHERE user_id=?1 AND id=?2", vals![id]);
        let Some(r) = rows.first() else { bail!("composed sentence {id} not found") };
        let (topic, text, translation, difficulty) = (r.s(0), r.s(1), r.s(2), r.f(5));
        let words: Vec<Word> = serde_json::from_str(&r.s(4)).unwrap_or_default();
        let skills: Vec<String> = serde_json::from_str(&r.s(3)).unwrap_or_default();
        let citation = if topic.is_empty() { "Composed practice sentence".to_string() } else { format!("Composed practice sentence: {topic}") };
        Ok(Exercise { source: Source::Generated, id, citation, text, reference: translation, words, skills, difficulty, context: None, book_id: 0, before: Vec::new(), after: Vec::new(), lead: Vec::new(), trail: Vec::new() })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn save_generated(&self, topic: &str, text: &str, translation: &str, note: &str, skills: &[String], words: &[Word], difficulty: f64) -> Result<i64> {
        let rows = self.db.query(
            "INSERT INTO generated(user_id, ts, topic, text, translation, note, skills, tokens, difficulty) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) RETURNING id",
            &self.with_user(vals![paths::now(), topic, text, translation, note, serde_json::to_string(skills)?, serde_json::to_string(words)?, difficulty]),
        )?;
        rows.first().map(|r| r.i(0)).context("the composed sentence was not saved")
    }

    // ---- learner state ----

    pub fn skill_states(&self) -> HashMap<String, SkillState> {
        self.uq("SELECT skill, ok, bad, last_ts FROM skill_state WHERE user_id=?1", vals![])
            .iter()
            .map(|r| (r.s(0), SkillState { ok: r.f(1), bad: r.f(2), last_ts: r.i(3) }))
            .collect()
    }

    // ---- vocabulary ----

    /// How far down the frequency list words are assumed known at a given level.
    pub fn assumed_rank(level: f64) -> i64 {
        (80.0 + 14.0 * level) as i64
    }

    fn load_lemmas(&self) {
        if self.lemmas.borrow().is_some() {
            return;
        }
        let mut out = Vec::new();
        if let Ok(mut st) = self.corpus.prepare("SELECT lemma, pos, rank, freq FROM lemmas") {
            if let Ok(rows) = st.query_map([], |r| Ok(LemmaInfo { lemma: r.get(0)?, pos: r.get(1)?, rank: r.get(2)?, freq: r.get(3)? })) {
                out.extend(rows.flatten());
            }
        }
        *self.lemmas.borrow_mut() = Some(out);
    }

    /// Lemmas taken as known: names, the commonest words for the learner's level, and words
    /// translated correctly three times; minus anything looked up or missed and not yet
    /// back on a review interval of a week or more.
    pub fn known_lemmas(&self) -> HashSet<String> {
        if let Some(k) = self.known.borrow().as_ref() {
            return k.clone();
        }
        self.load_lemmas();
        let cutoff = Store::assumed_rank(self.ability().unwrap_or(crate::learner::START_LEVEL));
        let learned: HashSet<String> = self.uq("SELECT lemma FROM vocab WHERE user_id=?1 AND ok >= 3", vals![]).iter().map(|r| r.s(0)).collect();
        let shaky: HashSet<String> = self.uq("SELECT lemma FROM lemma_state WHERE user_id=?1 AND ivl < 7", vals![]).iter().map(|r| r.s(0)).collect();
        let known: HashSet<String> = self
            .lemmas
            .borrow()
            .as_ref()
            .map(|all| {
                all.iter()
                    .filter(|l| (l.pos == "Ne" || l.pos == "F-" || l.rank <= cutoff || learned.contains(&l.lemma)) && !shaky.contains(&l.lemma))
                    .map(|l| l.lemma.clone())
                    .collect()
            })
            .unwrap_or_default();
        *self.known.borrow_mut() = Some(known.clone());
        known
    }

    pub fn coverage(&self) -> Coverage {
        let known = self.known_lemmas();
        self.load_lemmas();
        let learned: HashSet<String> = self.uq("SELECT lemma FROM vocab WHERE user_id=?1 AND ok >= 3", vals![]).iter().map(|r| r.s(0)).collect();
        let shaky: HashSet<String> = self.uq("SELECT lemma FROM lemma_state WHERE user_id=?1 AND ivl < 7", vals![]).iter().map(|r| r.s(0)).collect();
        let (mut total, mut freq_all, mut freq_known, mut n_known, mut n_shown, mut freq_shown) = (0usize, 0f64, 0f64, 0usize, 0usize, 0f64);
        if let Some(all) = self.lemmas.borrow().as_ref() {
            for l in all {
                total += 1;
                freq_all += l.freq;
                if known.contains(&l.lemma) {
                    n_known += 1;
                    freq_known += l.freq;
                }
                let name = l.pos == "Ne" || l.pos == "F-";
                if (name || learned.contains(&l.lemma)) && !shaky.contains(&l.lemma) {
                    // Names count towards how much of the text is covered, but are not
                    // "words learned": a beginner should not be told they know hundreds.
                    if !name {
                        n_shown += 1;
                    }
                    freq_shown += l.freq;
                }
            }
        }
        let share = |f: f64| if freq_all > 0.0 { f / freq_all } else { 0.0 };
        Coverage { known: n_known, total, of_text: share(freq_known), evidenced: n_shown, evidenced_of_text: share(freq_shown) }
    }

    /// Sentences whose text also appears earlier in the corpus ("et ait illis" occurs many
    /// times). Practice and drills use only the first of each, so a learner is not served
    /// the same words again as if they were new.
    pub fn duplicate_ids(&self) -> HashSet<i64> {
        if let Some(d) = self.duplicates.borrow().as_ref() {
            return d.clone();
        }
        let mut out = HashSet::new();
        if let Ok(mut st) = self.corpus.prepare("SELECT id FROM sentences WHERE id NOT IN (SELECT min(id) FROM sentences GROUP BY text)") {
            if let Ok(rows) = st.query_map([], |r| r.get::<_, i64>(0)) {
                out.extend(rows.flatten());
            }
        }
        *self.duplicates.borrow_mut() = Some(out.clone());
        out
    }

    /// Distinct lemmas of each sentence, for counting unknown words.
    pub fn sentence_lemmas(&self, ids: &[i64]) -> HashMap<i64, Vec<String>> {
        let mut out: HashMap<i64, Vec<String>> = HashMap::new();
        for chunk in ids.chunks(400) {
            let list = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            let sql = format!("SELECT DISTINCT sentence_id, lemma FROM tokens WHERE sentence_id IN ({list})");
            if let Ok(mut st) = self.corpus.prepare(&sql) {
                if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                    for (id, lemma) in rows.flatten() {
                        out.entry(id).or_default().push(lemma);
                    }
                }
            }
        }
        out
    }

    /// Vulgate sentences attempted lately, most recent first; practice avoids repeating them.
    pub fn recent_ids(&self, n: i64) -> Vec<i64> {
        self.uq("SELECT sentence_id FROM attempts WHERE user_id=?1 AND source='v' ORDER BY id DESC LIMIT ?2", vals![n]).iter().map(|r| r.i(0)).collect()
    }

    /// Attempts since the learner's midnight in one mode. For practice only counted attempts
    /// are included, so a second try at a sentence does not add to the day's goal.
    pub fn done_today(&self, mode: &str) -> i64 {
        let counted = if mode == "adaptive" { " AND counted=1" } else { "" };
        self.scalar(&format!("SELECT count(*) FROM attempts WHERE user_id=?1 AND mode=?2 AND ts >= ?3{counted}"), vals![mode, self.day_start()])
    }

    /// Tags (skill ids or contrast names) drilled since the learner's midnight.
    pub fn drilled_today(&self) -> Vec<String> {
        self.uq(
            "SELECT DISTINCT tag FROM attempts WHERE user_id=?1 AND mode IN ('drill','contrast') AND tag IS NOT NULL AND ts >= ?2",
            vals![self.day_start()],
        )
        .iter()
        .map(|r| r.s(0))
        .collect()
    }

    /// The book most recently read, if any.
    pub fn last_book(&self) -> Option<i64> {
        self.pref("last_book").and_then(|v| v.parse().ok())
    }

    pub fn counted_attempts(&self) -> i64 {
        self.scalar("SELECT count(*) FROM attempts WHERE user_id=?1 AND counted=1", vals![])
    }

    pub fn reviews_due(&self) -> Vec<(Source, i64)> {
        self.uq("SELECT source, sentence_id FROM review WHERE user_id=?1 AND due <= ?2 ORDER BY due LIMIT 50", vals![self.day_end()])
            .iter()
            .map(|r| (Source::from_code(&r.s(0)), r.i(1)))
            .collect()
    }

    pub fn lemmas_due(&self) -> Vec<String> {
        self.uq("SELECT lemma FROM lemma_state WHERE user_id=?1 AND due <= ?2 ORDER BY due LIMIT 40", vals![self.day_end()]).iter().map(|r| r.s(0)).collect()
    }

    /// How many sentences and words are due, without the limits the lists above have.
    pub fn due_counts(&self) -> (usize, usize) {
        let n = |table: &str| self.scalar(&format!("SELECT count(*) FROM {table} WHERE user_id=?1 AND due <= ?2"), vals![self.day_end()]) as usize;
        (n("review"), n("lemma_state"))
    }

    pub fn lemmas_tracked(&self) -> i64 {
        self.scalar("SELECT count(*) FROM lemma_state WHERE user_id=?1", vals![])
    }

    /// Every word in the review schedule, soonest due first.
    pub fn tracked_words(&self) -> Vec<TrackedWord> {
        self.uq("SELECT lemma, due, ivl, lapses, last_ts FROM lemma_state WHERE user_id=?1 ORDER BY due, lemma", vals![])
            .iter()
            .map(|r| {
                let lemma = r.s(0);
                TrackedWord { gloss: self.gloss(&lemma), long: self.long(&lemma), lemma, due: r.i(1), ivl: r.i(2), lapses: r.i(3), last_ts: r.i(4) }
            })
            .collect()
    }

    /// Take a word out of the review schedule and count it as known.
    pub fn mark_known(&self, lemma: &str) -> Result<()> {
        self.invalidate();
        self.ux("DELETE FROM lemma_state WHERE user_id=?1 AND lemma=?2", vals![lemma])?;
        self.ux(
            "INSERT INTO vocab(user_id, lemma, seen, ok, last_ts) VALUES(?1,?2,1,3,?3)
             ON CONFLICT(user_id, lemma) DO UPDATE SET ok = CASE WHEN vocab.ok < 3 THEN 3 ELSE vocab.ok END, last_ts = excluded.last_ts",
            vals![lemma, paths::now()],
        )?;
        Ok(())
    }

    /// Called by the learner model whenever word knowledge changes.
    pub fn words_changed(&self) {
        self.invalidate();
    }

    pub fn bookmark(&self, book_id: i64) -> Option<i64> {
        self.uq("SELECT sentence_id FROM bookmarks WHERE user_id=?1 AND book_id=?2", vals![book_id]).first().map(|r| r.i(0))
    }

    pub fn set_bookmark(&self, book_id: i64, sentence_id: i64) -> Result<()> {
        self.ux(
            "INSERT INTO bookmarks(user_id, book_id, sentence_id) VALUES(?1,?2,?3)
             ON CONFLICT(user_id, book_id) DO UPDATE SET sentence_id=excluded.sentence_id",
            vals![book_id, sentence_id],
        )?;
        self.set_pref("last_book", &book_id.to_string())?;
        Ok(())
    }

    pub fn clear_bookmark(&self, book_id: i64) -> Result<()> {
        self.ux("DELETE FROM bookmarks WHERE user_id=?1 AND book_id=?2", vals![book_id])?;
        Ok(())
    }

    // ---- passages to read again ----

    /// Schedule a passage for a second reading in three days.
    pub fn add_reread(&self, book_id: i64, first_id: i64, last_id: i64) -> Result<()> {
        self.ux(
            "INSERT INTO rereads(user_id, book_id, first_id, last_id, due, stage) VALUES(?1,?2,?3,?4,?5,0)
             ON CONFLICT(user_id, book_id, first_id) DO NOTHING",
            vals![book_id, first_id, last_id, paths::now() + 3 * DAY],
        )?;
        Ok(())
    }

    /// The passage most overdue for rereading: (book, first sentence, last sentence).
    pub fn reread_due(&self) -> Option<(i64, i64, i64)> {
        self.uq("SELECT book_id, first_id, last_id FROM rereads WHERE user_id=?1 AND due <= ?2 ORDER BY due LIMIT 1", vals![self.day_end()])
            .first()
            .map(|r| (r.i(0), r.i(1), r.i(2)))
    }

    /// A reread was done: it comes back once more after ten days, then is finished.
    pub fn reread_done(&self, book_id: i64, first_id: i64) -> Result<()> {
        let stage = self.scalar("SELECT stage FROM rereads WHERE user_id=?1 AND book_id=?2 AND first_id=?3", vals![book_id, first_id]);
        if stage >= 1 {
            self.ux("DELETE FROM rereads WHERE user_id=?1 AND book_id=?2 AND first_id=?3", vals![book_id, first_id])?;
        } else {
            self.ux(
                "UPDATE rereads SET stage=1, due=?4 WHERE user_id=?1 AND book_id=?2 AND first_id=?3",
                vals![book_id, first_id, paths::now() + 10 * DAY],
            )?;
        }
        Ok(())
    }

    // ---- history ----

    /// (time, mode, score, counted) of every attempt since `since`.
    pub fn attempts_since(&self, since: i64) -> Vec<(i64, String, f64, bool)> {
        self.uq("SELECT ts, mode, score, counted FROM attempts WHERE user_id=?1 AND ts >= ?2 ORDER BY ts", vals![since])
            .iter()
            .map(|r| (r.i(0), r.s(1), r.f(2), r.i(3) != 0))
            .collect()
    }

    /// Scores of the latest counted attempts, most recent first.
    pub fn recent_scores(&self, n: i64) -> Vec<f64> {
        self.uq("SELECT score FROM attempts WHERE user_id=?1 AND counted=1 ORDER BY id DESC LIMIT ?2", vals![n]).iter().map(|r| r.f(0)).collect()
    }

    /// Passages read for the first time, ever.
    pub fn passages_read(&self) -> i64 {
        self.scalar("SELECT count(*) FROM attempts WHERE user_id=?1 AND mode='reading'", vals![])
    }

    /// Sentences worked on, ever: everything except passages read.
    pub fn sentences_done(&self) -> i64 {
        self.scalar("SELECT count(*) FROM attempts WHERE user_id=?1 AND mode NOT IN ('reading','rereading')", vals![])
    }

    /// Every book with a place kept in it: (book, the last sentence read).
    pub fn bookmarks(&self) -> Vec<(i64, i64)> {
        self.uq("SELECT book_id, sentence_id FROM bookmarks WHERE user_id=?1", vals![]).iter().map(|r| (r.i(0), r.i(1))).collect()
    }

    /// Chapters read to the end in one book, given the last sentence read in it.
    pub fn chapters_read(&self, book_id: i64, mark: i64) -> i64 {
        let chapter: i64 = self.corpus.query_row("SELECT chapter FROM sentences WHERE id=?1 AND book_id=?2", params![mark, book_id], |r| r.get(0)).unwrap_or(0);
        // The chapter the place is in counts only when the place is its last sentence.
        let more: i64 = self.corpus.query_row("SELECT count(*) FROM sentences WHERE book_id=?1 AND chapter=?2 AND id > ?3", params![book_id, chapter, mark], |r| r.get(0)).unwrap_or(0);
        if more == 0 { chapter } else { (chapter - 1).max(0) }
    }

    // ---- the session in progress (web) ----

    pub fn session_state(&self) -> Option<String> {
        self.uq("SELECT state FROM sessions WHERE user_id=?1", vals![]).first().and_then(|r| r.opt_s(0))
    }

    pub fn save_session_state(&self, state: &str) -> Result<()> {
        self.ux(
            "INSERT INTO sessions(user_id, state, updated) VALUES(?1,?2,?3)
             ON CONFLICT(user_id) DO UPDATE SET state=excluded.state, updated=excluded.updated",
            vals![state, paths::now()],
        )?;
        Ok(())
    }
}
