//! Database access: the read-only corpus (attached as `c`) and the learner's own data.

use crate::paths;
use crate::skills;
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Source {
    /// Authentic text from the Vulgate treebank.
    Vulgate,
    /// A practice sentence composed by the model. Never presented as Scripture.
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
}

#[derive(Clone, Debug)]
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
}

#[derive(Clone, Debug)]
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

pub struct Store {
    pub db: Connection,
}

const USER_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS prefs(key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS attempts(id INTEGER PRIMARY KEY, ts INTEGER, source TEXT, sentence_id INTEGER, mode TEXT,
    answer TEXT, score REAL, counted INTEGER, hints INTEGER, detail TEXT);
CREATE TABLE IF NOT EXISTS skill_state(skill TEXT PRIMARY KEY, ok REAL, bad REAL, last_ts INTEGER);
CREATE TABLE IF NOT EXISTS lemma_state(lemma TEXT PRIMARY KEY, box INTEGER, due INTEGER, lapses INTEGER, last_ts INTEGER);
CREATE TABLE IF NOT EXISTS review(source TEXT, sentence_id INTEGER, due INTEGER, interval INTEGER, PRIMARY KEY(source, sentence_id));
CREATE TABLE IF NOT EXISTS generated(id INTEGER PRIMARY KEY, ts INTEGER, topic TEXT, text TEXT, translation TEXT, note TEXT,
    skills TEXT, tokens TEXT, difficulty REAL);
CREATE TABLE IF NOT EXISTS bookmarks(book_id INTEGER PRIMARY KEY, sentence_id INTEGER);
CREATE TABLE IF NOT EXISTS gloss_cache(lemma TEXT PRIMARY KEY, gloss TEXT);
CREATE TABLE IF NOT EXISTS probes(id INTEGER PRIMARY KEY, ts INTEGER, skill TEXT, correct INTEGER);
CREATE TABLE IF NOT EXISTS vocab(lemma TEXT PRIMARY KEY, seen INTEGER, ok REAL, last_ts INTEGER);
CREATE TABLE IF NOT EXISTS skill_events(id INTEGER PRIMARY KEY, ts INTEGER, skill TEXT, credit REAL);
";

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
}

impl Store {
    pub fn open() -> Result<Store> {
        Store::open_at(&paths::corpus_db(), &paths::user_db())
    }

    pub fn open_at(corpus: &Path, user: &Path) -> Result<Store> {
        if !corpus.exists() {
            bail!("No corpus found at {}. Run `interpres build-corpus` first.", corpus.display());
        }
        let db = if user.as_os_str() == ":memory:" { Connection::open_in_memory()? } else { Connection::open(user)? };
        db.execute_batch(USER_SCHEMA)?;
        // Added after the first release: what a drill or passage attempt was about.
        let has_tag = db.prepare("SELECT 1 FROM pragma_table_info('attempts') WHERE name='tag'")?.exists([])?;
        if !has_tag {
            db.execute_batch("ALTER TABLE attempts ADD COLUMN tag TEXT")?;
        }
        db.execute("ATTACH DATABASE ?1 AS c", params![corpus.to_string_lossy()]).context("attaching corpus")?;
        Ok(Store { db })
    }

    // ---- preferences ----

    pub fn pref(&self, key: &str) -> Option<String> {
        self.db.query_row("SELECT value FROM prefs WHERE key=?1", params![key], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_pref(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute("INSERT INTO prefs VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        Ok(())
    }

    pub fn ability(&self) -> Option<f64> {
        self.pref("ability").and_then(|v| v.parse().ok())
    }

    pub fn set_ability(&self, a: f64) -> Result<()> {
        self.set_pref("ability", &format!("{:.3}", a.clamp(0.0, 100.0)))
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
        let mut st = self.db.prepare("SELECT id, name, chapters, sentences FROM c.books WHERE sentences > 0 ORDER BY id")?;
        let rows = st.query_map([], |r| Ok(Book { id: r.get(0)?, name: r.get(1)?, chapters: r.get(2)?, sentences: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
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
        self.db.query_row(&format!("SELECT count(*) FROM c.sentences s WHERE {}", scope.sql()), [], |r| r.get(0)).unwrap_or(0)
    }

    /// Number of sentences per skill within a scope.
    pub fn skill_counts(&self, scope: &Scope) -> HashMap<String, i64> {
        let sql = format!(
            "SELECT k.skill, count(*) FROM c.sentence_skills k JOIN c.sentences s ON s.id=k.sentence_id WHERE {} GROUP BY k.skill",
            scope.sql()
        );
        let mut out = HashMap::new();
        if let Ok(mut st) = self.db.prepare(&sql) {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                for r in rows.flatten() {
                    out.insert(r.0, r.1);
                }
            }
        }
        out
    }

    pub fn gloss(&self, lemma: &str) -> String {
        let g: Option<String> =
            self.db.query_row("SELECT gloss FROM c.lemmas WHERE lemma=?1", params![lemma], |r| r.get(0)).optional().ok().flatten();
        match g {
            Some(g) if !g.is_empty() => g,
            _ => self
                .db
                .query_row("SELECT gloss FROM gloss_cache WHERE lemma=?1", params![lemma], |r| r.get(0))
                .optional()
                .ok()
                .flatten()
                .unwrap_or_default(),
        }
    }

    pub fn cache_gloss(&self, lemma: &str, gloss: &str) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO gloss_cache VALUES(?1,?2)", params![lemma, gloss])?;
        Ok(())
    }

    /// The most frequent lemmas, used to keep composed sentences within known vocabulary.
    pub fn top_lemmas(&self, n: i64) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare("SELECT lemma FROM c.lemmas WHERE pos NOT IN ('Ne','F-') ORDER BY rank LIMIT ?1") {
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

    fn load_vulgate(&self, id: i64) -> Result<Exercise> {
        let (book_id, chapter, citation, text, reference, difficulty): (i64, i64, String, String, String, f64) = self
            .db
            .query_row(
                "SELECT book_id, chapter, citation, text, reference, difficulty FROM c.sentences WHERE id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .with_context(|| format!("sentence {id} not found"))?;
        let mut st = self.db.prepare("SELECT form, lemma, pos, morph, after FROM c.tokens WHERE sentence_id=?1 ORDER BY idx")?;
        let rows = st.query_map(params![id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?))
        })?;
        let mut words = Vec::new();
        for r in rows {
            let (form, lemma, pos, morph, after) = r?;
            let parse = skills::describe(&pos, &morph);
            let gloss = self.gloss(&lemma);
            words.push(Word { form, lemma, pos, morph, parse, gloss, glue: after.is_empty() });
        }
        if let Some(last) = words.last_mut() {
            last.glue = false;
        }
        let mut st = self.db.prepare("SELECT skill FROM c.sentence_skills WHERE sentence_id=?1")?;
        let skills: Vec<String> = st.query_map(params![id], |r| r.get(0))?.flatten().collect();
        let context: Option<String> = self
            .db
            .query_row("SELECT text FROM c.sentences WHERE id=?1 AND book_id=?2 AND chapter=?3", params![id - 1, book_id, chapter], |r| r.get(0))
            .optional()?;
        Ok(Exercise { source: Source::Vulgate, id, citation, text, reference, words, skills, difficulty, context, book_id })
    }

    fn load_generated(&self, id: i64) -> Result<Exercise> {
        let (topic, text, translation, skills, tokens, difficulty): (String, String, String, String, String, f64) = self
            .db
            .query_row("SELECT topic, text, translation, skills, tokens, difficulty FROM generated WHERE id=?1", params![id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .with_context(|| format!("composed sentence {id} not found"))?;
        let words: Vec<Word> = serde_json::from_str(&tokens).unwrap_or_default();
        let skills: Vec<String> = serde_json::from_str(&skills).unwrap_or_default();
        let citation = if topic.is_empty() { "Composed practice sentence".to_string() } else { format!("Composed practice sentence: {topic}") };
        Ok(Exercise { source: Source::Generated, id, citation, text, reference: translation, words, skills, difficulty, context: None, book_id: 0 })
    }

    pub fn save_generated(&self, topic: &str, text: &str, translation: &str, note: &str, skills: &[String], words: &[Word], difficulty: f64) -> Result<i64> {
        self.db.execute(
            "INSERT INTO generated(ts, topic, text, translation, note, skills, tokens, difficulty) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![paths::now(), topic, text, translation, note, serde_json::to_string(skills)?, serde_json::to_string(words)?, difficulty],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    // ---- learner state ----

    pub fn skill_states(&self) -> HashMap<String, SkillState> {
        let mut out = HashMap::new();
        if let Ok(mut st) = self.db.prepare("SELECT skill, ok, bad, last_ts FROM skill_state") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, SkillState { ok: r.get(1)?, bad: r.get(2)?, last_ts: r.get(3)? }))) {
                for r in rows.flatten() {
                    out.insert(r.0, r.1);
                }
            }
        }
        out
    }

    // ---- vocabulary ----

    /// How far down the frequency list words are assumed known at a given level.
    pub fn assumed_rank(level: f64) -> i64 {
        (80.0 + 14.0 * level) as i64
    }

    /// Lemmas taken as known: names, the commonest words for the learner's level, and words
    /// translated correctly three times; minus anything recently looked up or missed.
    pub fn known_lemmas(&self) -> HashSet<String> {
        let cutoff = Store::assumed_rank(self.ability().unwrap_or(20.0));
        let mut known = HashSet::new();
        if let Ok(mut st) = self.db.prepare(
            "SELECT l.lemma FROM c.lemmas l LEFT JOIN vocab v ON v.lemma = l.lemma
             WHERE (l.pos IN ('Ne','F-') OR l.rank <= ?1 OR ifnull(v.ok, 0) >= 3)
               AND l.lemma NOT IN (SELECT lemma FROM lemma_state WHERE box <= 1)",
        ) {
            if let Ok(rows) = st.query_map(params![cutoff], |r| r.get::<_, String>(0)) {
                known.extend(rows.flatten());
            }
        }
        known
    }

    pub fn coverage(&self) -> Coverage {
        let known = self.known_lemmas();
        let (mut total, mut freq_all, mut freq_known, mut n_known) = (0usize, 0f64, 0f64, 0usize);
        if let Ok(mut st) = self.db.prepare("SELECT lemma, freq FROM c.lemmas") {
            if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))) {
                for (lemma, f) in rows.flatten() {
                    total += 1;
                    freq_all += f;
                    if known.contains(&lemma) {
                        n_known += 1;
                        freq_known += f;
                    }
                }
            }
        }
        Coverage { known: n_known, total, of_text: if freq_all > 0.0 { freq_known / freq_all } else { 0.0 } }
    }

    /// Distinct lemmas of each sentence, for counting unknown words.
    pub fn sentence_lemmas(&self, ids: &[i64]) -> HashMap<i64, Vec<String>> {
        let mut out: HashMap<i64, Vec<String>> = HashMap::new();
        for chunk in ids.chunks(400) {
            let list = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            let sql = format!("SELECT DISTINCT sentence_id, lemma FROM c.tokens WHERE sentence_id IN ({list})");
            if let Ok(mut st) = self.db.prepare(&sql) {
                if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                    for (id, lemma) in rows.flatten() {
                        out.entry(id).or_default().push(lemma);
                    }
                }
            }
        }
        out
    }

    /// Counted attempts since local midnight in one mode.
    pub fn done_today(&self, mode: &str) -> i64 {
        self.db
            .query_row("SELECT count(*) FROM attempts WHERE mode = ?1 AND ts >= ?2", params![mode, paths::day_start()], |r| r.get(0))
            .unwrap_or(0)
    }

    /// Tags (skill ids or contrast names) drilled since local midnight.
    pub fn drilled_today(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare("SELECT DISTINCT tag FROM attempts WHERE mode IN ('drill','contrast') AND tag IS NOT NULL AND ts >= ?1") {
            if let Ok(rows) = st.query_map(params![paths::day_start()], |r| r.get::<_, String>(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    /// The book most recently read, if any.
    pub fn last_book(&self) -> Option<i64> {
        self.pref("last_book").and_then(|v| v.parse().ok())
    }

    pub fn counted_attempts(&self) -> i64 {
        self.db.query_row("SELECT count(*) FROM attempts WHERE counted=1", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn reviews_due(&self) -> Vec<(Source, i64)> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare("SELECT source, sentence_id FROM review WHERE due <= ?1 ORDER BY due LIMIT 50") {
            if let Ok(rows) = st.query_map(params![paths::now()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))) {
                for r in rows.flatten() {
                    out.push((Source::from_code(&r.0), r.1));
                }
            }
        }
        out
    }

    pub fn lemmas_due(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut st) = self.db.prepare("SELECT lemma FROM lemma_state WHERE due <= ?1 ORDER BY due LIMIT 40") {
            if let Ok(rows) = st.query_map(params![paths::now()], |r| r.get::<_, String>(0)) {
                out.extend(rows.flatten());
            }
        }
        out
    }

    pub fn lemmas_tracked(&self) -> i64 {
        self.db.query_row("SELECT count(*) FROM lemma_state", [], |r| r.get(0)).unwrap_or(0)
    }

    pub fn bookmark(&self, book_id: i64) -> Option<i64> {
        self.db.query_row("SELECT sentence_id FROM bookmarks WHERE book_id=?1", params![book_id], |r| r.get(0)).optional().ok().flatten()
    }

    pub fn set_bookmark(&self, book_id: i64, sentence_id: i64) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO bookmarks VALUES(?1,?2)", params![book_id, sentence_id])?;
        self.set_pref("last_book", &book_id.to_string())?;
        Ok(())
    }
}
