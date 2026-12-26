//! The Latin tutor: a specialist the learner can ask anything, anywhere in the app.
//!
//! It answers the way a good expert system should: only from evidence put in front of it.
//! Before each question the tutor gathers numbered passages from the treebank (the sentence
//! on screen, example sentences for any Latin word or construction the question mentions)
//! together with what is known about this learner, and the model is told to cite them as
//! `[n]`. Citations are checked afterwards: only passages that exist and were cited are
//! returned to be opened, and a marker that points at nothing is left as plain text.

use crate::engine::{PPhase, Phase, State};
use crate::learner::{self, Status};
use crate::select;
use crate::skills::{self, SKILLS};
use crate::store::{Exercise, Source as Origin, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// A passage the tutor was given and cited.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub n: usize,
    pub citation: String,
    pub latin: String,
    /// Absent while the learner is still translating this sentence.
    pub translation: Option<String>,
}

/// Something the learner can do next, offered under an answer.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub label: String,
    /// An action for `/api/action`.
    pub action: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Turn {
    /// The row in the tutor log, so feedback can be attached to it.
    #[serde(default)]
    pub id: i64,
    /// Whether the learner marked the answer as helpful.
    #[serde(default)]
    pub helpful: Option<bool>,
    pub q: String,
    pub a: String,
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub offers: Vec<Offer>,
}

/// Everything needed to ask the model, gathered while the learner's data is at hand.
pub struct Prepared {
    pub system: String,
    /// Alternating (role, text), ending with the new question and its evidence.
    pub messages: Vec<(String, String)>,
    pub sources: Vec<Source>,
    pub offers: Vec<Offer>,
}

/// Turns kept in the conversation: enough for a long talk on the tutor's own page.
const KEEP: usize = 30;
/// Earlier turns sent back to the model with a new question.
const RECALL: usize = 8;
/// What the tutor is told about length when it is asked from its own page, where there is
/// room and the learner has sat down to talk, in place of the short answer a side note wants.
const BRIEF: &str = "Keep to about 150 words unless the learner asks for more.";
const AT_LENGTH: &str = "You are on the tutor's own page, in a conversation the learner has sat down to have: take the room the question needs, up to about 300 words, build on what has been said already, and end with a question or a next step when one would help them go further.";

const SYSTEM: &str = "You are the Latin tutor inside Lingua, an app for adults learning to read the Latin of the Vulgate New Testament. You are a specialist in Latin grammar and in ecclesiastical and biblical Latin in particular, and you are talking with one learner whose record you can see.

How you answer. Answer the question that was asked, in the first sentence, then give the reasoning: name the form, say what it is doing in the sentence, and why that produces the meaning. Prefer one concrete example from the passages to an abstract rule. Keep to about 150 words unless the learner asks for more. Write plain prose with no markdown, no headings and no bullet lists. Quote Latin words exactly as they appear and give their dictionary form when it helps.

Evidence. You are given numbered passages from a hand-annotated treebank of the Vulgate: Latin sentences with their word-by-word analysis and a reference translation. Trust the analysis for lemma and morphology. When you use a passage, cite it by its number in square brackets, like [2], straight after the point it supports. Cite only passages you were given and never invent a citation or a verse. General points of Latin grammar that any reference grammar would confirm need no citation. If the passages do not cover what was asked and you are not sure, say so plainly rather than guessing. The edition has no punctuation or capitals; that is the edition, not an error.

Pitch. You are told the learner's level and what they find hard. For a beginner, define each term of grammar the first time you use it, in the sentence that needs it. For a confident reader, skip the basics and go to the point. Where their record shows a weakness that bears on the question, connect your answer to it.

When they are still working. If you are told the learner is still translating the sentence on screen, do not translate it for them and do not give the meaning of its words: that would take away the work that teaches. Give a hint instead: point at the form to look at, say what kind of thing it is, or ask the question that unlocks it. They can tap any word to look it up. Once they have answered, explain fully.

Scope. You teach Latin: grammar, vocabulary, how to read these texts, and how to study. For anything else, say briefly that it is outside what you do here. On matters of theology or interpretation, say what the Latin says and leave doctrine to others.";

/// Words that are English far more often than Latin when typed into a question.
const ENGLISH: &[&str] = &[
    "about", "after", "again", "also", "another", "answer", "because", "before", "between", "both", "came", "case", "come", "could", "dare", "does", "each", "else",
    "ending", "example", "examples", "explain", "find", "form", "forms", "from", "give", "have", "help", "here", "into", "just", "know", "latin", "like", "male", "mane",
    "mare", "mean", "means", "meaning", "more", "most", "much", "must", "need", "noun", "once", "only", "other", "pane", "part", "please", "read", "rule", "same", "sentence",
    "should", "show", "sole", "some", "tale", "tell", "tense", "than", "that", "them", "then", "there", "these", "they", "thing", "this", "time", "translate", "used", "uses",
    "verb", "verse", "want", "were", "what", "when", "where", "which", "while", "with", "word", "words", "would", "write", "your",
];

/// Extra ways of naming a construction, beyond the skill's own name.
const ALIASES: &[(&str, &[&str])] = &[
    ("syn.aci", &["accusative and infinitive", "accusative + infinitive", "indirect statement", "indirect speech", "reported speech"]),
    ("syn.quod_statement", &["quia", "quoniam", "quod clause"]),
    ("syn.ut_purpose", &["purpose clause", "result clause", "ut clause", "ut +"]),
    ("syn.ut_noun", &["indirect command"]),
    ("syn.ne_clause", &["ne clause", "negative purpose", "prohibition"]),
    ("syn.cum_clause", &["cum clause", "cum +"]),
    ("syn.conditional", &["conditional", "condition", "si clause", "nisi"]),
    ("syn.temporal", &["time clause", "temporal", "postquam", "donec", "dum "]),
    ("syn.indirect_question", &["indirect question"]),
    ("syn.perf_passive", &["perfect passive", "factus est"]),
    ("pron.relative", &["relative clause", "relative pronoun"]),
    ("pron.demonstrative", &["demonstrative"]),
    ("pron.reflexive", &["reflexive"]),
    ("pron.interrogative", &["interrogative", "question word"]),
    ("verb.deponent", &["deponent"]),
    ("voice.passive", &["passive"]),
    ("case.nomacc", &["nominative", "accusative", "subject and object"]),
];

fn level_guidance(level: f64) -> &'static str {
    if level < 15.0 {
        "a beginner: define every term of grammar the first time you use it, and prefer an example to a rule"
    } else if level < 35.0 {
        "working through the basics: knows the cases and the common endings, is meeting the subjunctive; gloss anything beyond that"
    } else if level < 55.0 {
        "a developing reader: skip elementary definitions, explain subordinate clauses and less common forms"
    } else {
        "a confident reader: skip the basics and go straight to the point, with precision"
    }
}

/// Whether `phrase` appears in `text` as whole words ("perfect" is not in "imperfect").
fn has_phrase(text: &str, phrase: &str) -> bool {
    let phrase = phrase.trim();
    let mut from = 0;
    while let Some(at) = text[from..].find(phrase) {
        let (start, end) = (from + at, from + at + phrase.len());
        let before = text[..start].chars().next_back().map(|c| !c.is_alphabetic()).unwrap_or(true);
        let after = text[end..].chars().next().map(|c| !c.is_alphabetic()).unwrap_or(true);
        if before && after {
            return true;
        }
        from = end;
    }
    false
}

/// Skills the question names, most specific first.
fn skills_named(question: &str) -> Vec<&'static skills::Skill> {
    let q = format!(" {} ", question.to_lowercase());
    let mut hits: Vec<(usize, &'static skills::Skill)> = Vec::new();
    for s in SKILLS {
        let own = s.name.split(['(', ':']).next().unwrap_or("").trim().to_lowercase();
        let mut names: Vec<String> = vec![own];
        if let Some((_, extra)) = ALIASES.iter().find(|a| a.0 == s.id) {
            names.extend(extra.iter().map(|e| e.to_string()));
        }
        if let Some(len) = names.iter().filter(|n| n.len() >= 2 && has_phrase(&q, n)).map(|n| n.len()).max() {
            hits.push((len, s));
        }
    }
    // "ablative absolute" should win over "ablative": longest name first, and drop a
    // shorter match that is contained in a longer one already taken.
    hits.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<&'static skills::Skill> = Vec::new();
    for (_, s) in hits {
        let name = s.name.to_lowercase();
        if out.iter().any(|o| o.name.to_lowercase().contains(name.split(' ').next().unwrap_or(""))) {
            continue;
        }
        out.push(s);
        if out.len() == 2 {
            break;
        }
    }
    out
}

/// Latin words the question mentions: quoted words, words from the sentence on screen,
/// and other words that are in the corpus and are not ordinary English.
fn lemmas_named(store: &Store, question: &str, on_screen: Option<&Exercise>) -> Vec<String> {
    let quoted: BTreeSet<String> = question
        .split(['"', '“', '”', '\'', '‘', '’', '*', '`'])
        .skip(1)
        .step_by(2)
        .flat_map(|chunk| chunk.split(|c: char| !c.is_alphabetic()).map(str::to_lowercase).collect::<Vec<_>>())
        .filter(|w| w.len() >= 2)
        .collect();
    let mut out: Vec<String> = Vec::new();
    for raw in question.split(|c: char| !c.is_alphabetic()) {
        let w = raw.to_lowercase();
        if w.len() < 2 || out.len() >= 3 {
            continue;
        }
        let shown = on_screen.and_then(|ex| ex.words.iter().find(|x| x.form.eq_ignore_ascii_case(&w) || x.lemma.eq_ignore_ascii_case(&w)));
        if let Some(word) = shown {
            if !out.contains(&word.lemma) {
                out.push(word.lemma.clone());
            }
            continue;
        }
        if !quoted.contains(&w) && (w.len() < 4 || ENGLISH.contains(&w.as_str())) {
            continue;
        }
        let lemma: Option<String> = store
            .corpus
            .query_row(
                "SELECT lemma FROM tokens WHERE form = ?1 COLLATE NOCASE OR lemma = ?1 COLLATE NOCASE GROUP BY lemma ORDER BY count(*) DESC LIMIT 1",
                rusqlite::params![w],
                |r| r.get(0),
            )
            .ok();
        if let Some(l) = lemma {
            if !out.contains(&l) {
                out.push(l);
            }
        }
    }
    out
}

fn analysis(ex: &Exercise) -> String {
    ex.words.iter().map(|w| format!("{} = {} ({}; {})", w.form, w.lemma, w.parse, if w.gloss.is_empty() { "no gloss" } else { &w.gloss })).collect::<Vec<_>>().join("\n")
}

struct Evidence {
    blocks: Vec<String>,
    sources: Vec<Source>,
}

impl Evidence {
    /// A passage carried over from the last answer, so that a follow-up ("and why is that
    /// one ablative?") still has in front of it what it is about. It comes without its
    /// analysis: the answer that cited it has that already.
    fn carry(&mut self, src: &Source) {
        if self.sources.iter().any(|s| s.latin == src.latin) || self.sources.len() >= 8 {
            return;
        }
        let n = self.sources.len() + 1;
        self.blocks.push(format!(
            "<passage n=\"{n}\" source=\"{}\" note=\"cited in your last answer\">\n{}\n{}</passage>",
            src.citation,
            src.latin,
            src.translation.as_ref().map(|t| format!("<reference_translation>{t}</reference_translation>\n")).unwrap_or_default(),
        ));
        self.sources.push(Source { n, ..src.clone() });
    }

    fn add(&mut self, ex: &Exercise, note: &str, show_translation: bool) {
        if self.sources.iter().any(|s| s.latin == ex.text) || self.sources.len() >= 8 {
            return;
        }
        let n = self.sources.len() + 1;
        self.blocks.push(format!(
            "<passage n=\"{n}\" source=\"{}\"{}>\n{}\n<analysis>\n{}\n</analysis>\n<reference_translation>{}</reference_translation>\n</passage>",
            ex.citation,
            if note.is_empty() { String::new() } else { format!(" note=\"{note}\"") },
            ex.text,
            analysis(ex),
            ex.reference,
        ));
        self.sources.push(Source { n, citation: ex.citation.clone(), latin: ex.text.clone(), translation: show_translation.then(|| ex.reference.clone()) });
    }
}

/// What the learner is looking at, if anything, and whether they are still working on it.
fn on_screen(st: &State) -> (Vec<Exercise>, bool, String) {
    if let Some(s) = &st.session {
        if let Some(ex) = &s.ex {
            if s.phase != Phase::Summary && s.phase != Phase::Card {
                let working = matches!(s.phase, Phase::Spot | Phase::Answering | Phase::Grading | Phase::Probe);
                let mut what = format!("They are in a session ({}).", s.label);
                if working {
                    what.push_str(" They are STILL WORKING on the sentence in passage 1 and have not seen its translation: give hints only, as instructed.");
                } else {
                    if !s.answer.is_empty() {
                        what.push_str(&format!(" They translated passage 1 as: \"{}\".", s.answer));
                    }
                    if let Some(g) = &s.grade {
                        what.push_str(&format!(" It was scored {}/100.", g.score));
                        for e in g.errors.iter().take(3) {
                            what.push_str(&format!(" Error: \"{}\" was rendered \"{}\", should be \"{}\".", e.latin, e.learner_wrote, e.should_be));
                        }
                    }
                }
                return (vec![ex.clone()], working, what);
            }
        }
    }
    if let Some(p) = &st.passage {
        // Once the English is on the page there is nothing left to give away.
        let working = !matches!(p.phase, PPhase::Results | PPhase::Again | PPhase::Done);
        let what = format!(
            "They are reading a passage ({}), given as the first passages below, in order.{}",
            p.title,
            if working { " They are STILL READING it and will be asked questions on it: help them read, with hints, but do not translate whole sentences for them." } else { "" }
        );
        return (p.sents.clone(), working, what);
    }
    (Vec::new(), false, "They are not in the middle of a sentence.".into())
}

fn profile(store: &Store) -> String {
    let level = store.ability().unwrap_or(learner::START_LEVEL);
    let states = store.skill_states();
    let by = |want: Status| -> Vec<&str> { SKILLS.iter().filter(|s| learner::status_now(states.get(s.id)) == want).map(|s| s.name).collect() };
    let list = |v: Vec<&str>| if v.is_empty() { "none yet".to_string() } else { v.into_iter().take(8).collect::<Vec<_>>().join("; ") };
    let words: Vec<String> = store.tracked_words().into_iter().take(15).map(|w| if w.gloss.is_empty() { w.lemma } else { format!("{} ({})", w.lemma, w.gloss) }).collect();
    let focus: Vec<String> = store.focus().iter().map(|s| skills::skill_name(s).to_string()).collect();
    let rec = learner::recommend(store).map(|r| r.reason()).unwrap_or_else(|| "nothing stands out".into());
    format!(
        "<learner>\nLevel: {level:.0} of 100 ({}). Pitch: {}.\nWeak skills: {}.\nShaky skills: {}.\nStrong skills: {}.\nMissed most this week: {rec}.\nChosen focus: {}.\nWords they have looked up or missed lately: {}.\nSentences translated so far: {}.\n</learner>",
        learner::level_label(level),
        level_guidance(level),
        list(by(Status::Weak)),
        list(by(Status::Shaky)),
        list(by(Status::Strong)),
        if focus.is_empty() { "none".into() } else { focus.join("; ") },
        if words.is_empty() { "none yet".into() } else { words.join(", ") },
        store.counted_attempts(),
    )
}

/// The sentences of any verse the question names ("John 3:16", "Rom 8.28-30", "1 Cor 13"),
/// four at most. A book is named in full or by its first three letters or more, and a
/// chapter with no verse brings its opening.
pub fn verses_named(store: &Store, question: &str) -> Vec<Exercise> {
    let q = question.to_lowercase();
    let words: Vec<&str> = q.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '?' | '!' | '"' | '“' | '”' | '\'')).filter(|w| !w.is_empty()).collect();
    let books: Vec<(i64, String)> = store.books().map(|b| b.into_iter().map(|b| (b.id, b.name.to_lowercase())).collect()).unwrap_or_default();
    let mut ids: Vec<i64> = Vec::new();
    let mut i = 0;
    while i < words.len() && ids.len() < 4 {
        // "1 Cor", "2 Peter": the number belongs to the name.
        let numbered = matches!(words[i], "1" | "2" | "3") && i + 1 < words.len();
        let at = if numbered { i + 1 } else { i };
        let name = words[at].trim_end_matches('.');
        let found = (name.len() >= 3 && name.chars().all(|c| c.is_alphabetic()))
            .then(|| {
                books.iter().find(|(_, b)| match b.split_once(' ') {
                    Some((n, rest)) => numbered && n == words[i] && rest.starts_with(name),
                    None => !numbered && b.starts_with(name),
                })
            })
            .flatten();
        let place = words.get(at + 1).and_then(|r| {
            let mut parts = r.trim_end_matches('.').splitn(2, [':', '.']);
            let chapter: i64 = parts.next()?.parse().ok()?;
            let verses = parts.next().and_then(|v| {
                let mut ends = v.splitn(2, ['-', '–']);
                let lo: i64 = ends.next()?.parse().ok()?;
                let hi: i64 = ends.next().and_then(|h| h.parse().ok()).unwrap_or(lo);
                Some((lo, hi.max(lo)))
            });
            Some((chapter, verses))
        });
        if let (Some((book, _)), Some((chapter, verses))) = (found, place) {
            let (lo, hi) = verses.unwrap_or((0, i64::MAX));
            if let Ok(mut q) = store.corpus.prepare("SELECT id FROM sentences WHERE book_id=?1 AND chapter=?2 AND verse_start <= ?4 AND verse_end >= ?3 ORDER BY id LIMIT 4") {
                if let Ok(rows) = q.query_map(rusqlite::params![book, chapter, lo, hi], |r| r.get::<_, i64>(0)) {
                    ids.extend(rows.flatten().filter(|id| !ids.contains(id)).collect::<Vec<_>>());
                }
            }
            i = at + 2;
        } else {
            i += 1;
        }
    }
    ids.truncate(4);
    ids.into_iter().filter_map(|id| store.load(Origin::Vulgate, id).ok()).collect()
}

/// Gather the evidence and the learner's record for a question. `at_length` is true when
/// it is asked from the tutor's own page, where a fuller answer is wanted.
pub fn prepare(store: &Store, st: &State, question: &str, at_length: bool) -> Prepared {
    let question: String = question.trim().chars().take(600).collect();
    let (screen, working, situation) = on_screen(st);
    let mut ev = Evidence { blocks: Vec::new(), sources: Vec::new() };
    for (i, ex) in screen.iter().enumerate() {
        ev.add(ex, if i == 0 && screen.len() == 1 { "the sentence on screen" } else { "from the passage on screen" }, !working);
    }

    // A verse asked about by name is fetched, so the tutor has it and not its memory of it.
    for ex in verses_named(store, &question) {
        let in_work = working && screen.iter().any(|s| s.id == ex.id);
        ev.add(&ex, "the verse asked about", !in_work);
    }

    let mut offers: Vec<Offer> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for skill in skills_named(&question) {
        notes.push(format!("<construction name=\"{}\">{}</construction>", skill.name, skill.card));
        if skill.tagged {
            let mut ids: Vec<i64> = select::example_for(store, skill.id).into_iter().collect();
            ids.extend(select::drill_skill(store, skill.id, 2));
            for id in ids.into_iter().take(3) {
                if let Ok(ex) = store.load(Origin::Vulgate, id) {
                    ev.add(&ex, &format!("an example of: {}", skill.name), true);
                }
            }
            offers.push(Offer { label: format!("Drill: {}", skill.name), action: json!({"type": "drill", "skill": skill.id}) });
        }
    }
    let tracked = store.tracked_words();
    for lemma in lemmas_named(store, &question, screen.first()) {
        let rank: i64 = store.corpus.query_row("SELECT rank FROM lemmas WHERE lemma=?1", rusqlite::params![lemma], |r| r.get(0)).unwrap_or(0);
        let history = tracked.iter().find(|w| w.lemma == lemma).map(|w| format!(" The learner has missed or looked up this word {} time(s).", w.lapses)).unwrap_or_default();
        // The meaning of a word in the sentence being translated is not handed over.
        let in_work = working && screen.iter().any(|ex| ex.words.iter().any(|w| w.lemma == lemma));
        let gloss = if in_work { "(withheld: it is in the sentence they are working on)".to_string() } else { store.gloss(&lemma) };
        notes.push(format!("<word lemma=\"{lemma}\" frequency_rank=\"{rank}\">{gloss}.{history}</word>"));
        if !in_work {
            for id in select::drill_lemma(store, &lemma, 2) {
                if let Ok(ex) = store.load(Origin::Vulgate, id) {
                    ev.add(&ex, &format!("contains the word {lemma}"), true);
                }
            }
            offers.push(Offer { label: format!("Drill the word “{lemma}”"), action: json!({"type": "word", "text": lemma}) });
        }
    }
    offers.truncate(3);
    // What the last answer rested on stays in front of the tutor for the question after it.
    if let Some(last) = st.tutor.last() {
        for src in &last.sources {
            ev.carry(src);
        }
    }

    let mut user = String::new();
    user.push_str(&profile(store));
    user.push_str(&format!("\n<situation>{situation}</situation>\n"));
    if ev.blocks.is_empty() {
        user.push_str("<passages>None were found for this question. Answer from general Latin grammar, and say so if you are unsure.</passages>\n");
    } else {
        user.push_str(&format!("<passages>\n{}\n</passages>\n", ev.blocks.join("\n")));
    }
    if !notes.is_empty() {
        user.push_str(&format!("<reference_notes>\n{}\n</reference_notes>\n", notes.join("\n")));
    }
    user.push_str(&format!("<question>{question}</question>"));

    // Earlier turns go back as plain question and answer; only the new one carries evidence.
    let mut messages: Vec<(String, String)> = Vec::new();
    let from = st.tutor.len().saturating_sub(RECALL);
    for t in &st.tutor[from..] {
        messages.push(("user".into(), t.q.clone()));
        messages.push(("assistant".into(), t.a.clone()));
    }
    messages.push(("user".into(), user));
    let system = if at_length { SYSTEM.replace(BRIEF, AT_LENGTH) } else { SYSTEM.to_string() };
    Prepared { system, messages, sources: ev.sources, offers }
}

/// The passage numbers an answer cites, in order of first appearance.
pub fn cited(answer: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let bytes = answer.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            let end = answer[i + 1..].find(']').map(|e| i + 1 + e);
            if let Some(end) = end {
                // "[2]" and "[1, 3]" both count.
                for part in answer[i + 1..end].split(',') {
                    if let Ok(n) = part.trim().parse::<usize>() {
                        if !out.contains(&n) {
                            out.push(n);
                        }
                    }
                }
                i = end;
            }
        }
        i += 1;
    }
    out
}

/// Add an answer to the conversation, keeping only the passages it really cites, and log it.
pub fn record(store: &Store, st: &mut State, question: &str, answer: &str, sources: Vec<Source>, offers: Vec<Offer>) {
    let wanted = cited(answer);
    let kept: Vec<Source> = sources.into_iter().filter(|s| wanted.contains(&s.n)).collect();
    let (q, a): (String, String) = (question.trim().chars().take(600).collect(), answer.trim().to_string());
    let id = store
        .db
        .query(
            "INSERT INTO tutor_log(user_id, ts, question, answer, cited, helpful) VALUES(?1,?2,?3,?4,?5,NULL) RETURNING id",
            &[crate::db::Val::User(store.user.clone()), crate::paths::now().into(), q.as_str().into(), a.as_str().into(), kept.len().into()],
        )
        .ok()
        .and_then(|rows| rows.first().map(|r| r.i(0)))
        .unwrap_or(0);
    st.tutor.push(Turn { id, helpful: None, q, a, sources: kept, offers });
    if st.tutor.len() > KEEP {
        let drop = st.tutor.len() - KEEP;
        st.tutor.drain(..drop);
    }
}

/// Mark an answer as helpful or not (or clear the mark), in the conversation and in the log.
pub fn feedback(store: &Store, st: &mut State, id: i64, helpful: Option<bool>) -> bool {
    let Some(turn) = st.tutor.iter_mut().find(|t| t.id == id && id != 0) else { return false };
    turn.helpful = helpful;
    let _ = store.ux("UPDATE tutor_log SET helpful=?3 WHERE user_id=?1 AND id=?2", crate::vals![id, helpful.map(|h| h as i64)]);
    true
}

/// Questions worth asking from where the learner is.
pub fn suggestions(store: &Store, st: &State) -> Vec<String> {
    let (screen, working, _) = on_screen(st);
    if st.passage.is_some() {
        return if working {
            vec!["Give me a hint for the first sentence".into(), "Which words here should I already know?".into(), "How should I read a long sentence like the last one?".into()]
        } else {
            vec!["Walk me through the hardest sentence here".into(), "What constructions appear in this passage?".into()]
        };
    }
    if !screen.is_empty() {
        return if working {
            vec!["Give me a hint without the answer".into(), "Which word should I look at first?".into(), "What kind of sentence is this?".into()]
        } else {
            vec!["Explain the grammar of this sentence".into(), "Why does it mean that?".into(), "Show me a similar sentence".into()]
        };
    }
    let mut out = Vec::new();
    if let Some(r) = learner::recommend(store) {
        out.push(format!("Explain {} with examples", r.skill.name.split(['(', ':']).next().unwrap_or(r.skill.name).trim().to_lowercase()));
    }
    out.push("What should I work on next?".into());
    out.push("How do I tell the dative from the ablative?".into());
    out.push("Take me through John 1:1 word by word".into());
    out.push("How is Vulgate Latin different from classical Latin?".into());
    out
}

/// What the tutor can see right now, in a few words, for the learner to read.
fn looking_at(st: &State) -> (Option<String>, bool) {
    let (screen, working, _) = on_screen(st);
    match (&st.passage, screen.first()) {
        (Some(p), _) => (Some(p.title.clone()), working),
        (None, Some(ex)) => (Some(ex.citation.clone()), working),
        _ => (None, false),
    }
}

/// The conversation as the client sees it.
pub fn view(store: &Store, st: &State, ai_on: bool, remaining: u32) -> Value {
    let (label, hints_only) = looking_at(st);
    json!({
        "turns": st.tutor, "suggestions": suggestions(store, st), "ai": ai_on, "remaining": remaining,
        "context": {"label": label, "hints_only": hints_only},
    })
}
