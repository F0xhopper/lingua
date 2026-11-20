//! The learner model: overall level, per-skill evidence, known vocabulary, words to review
//! and the sentence review queue.

use crate::paths::{self, DAY};
use crate::skills::{self, Skill};
use crate::store::{Exercise, SkillState, Source, Store};
use crate::vals;
use anyhow::Result;
pub use rs_fsrs::Rating;

/// Probability-like expectation of success for a learner at `ability` on a sentence of `difficulty`.
pub fn expected(ability: f64, difficulty: f64) -> f64 {
    1.0 / (1.0 + (-(ability - difficulty) / 15.0).exp())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Untested,
    Weak,
    Shaky,
    /// Was strong, but has not been practised for long enough that it needs checking again.
    Rusty,
    Strong,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Untested => "untested",
            Status::Weak => "weak",
            Status::Shaky => "shaky",
            Status::Rusty => "rusty",
            Status::Strong => "strong",
        }
    }
}

/// The estimated chance of handling a skill, and how sure that estimate is: the mean of a
/// Beta posterior with a weak even prior, and one standard deviation either side of it.
fn estimate(ok: f64, bad: f64) -> (f64, f64, f64) {
    let n = ok + bad;
    let m = (ok + 1.0) / (n + 2.0);
    let sd = (m * (1.0 - m) / (n + 3.0)).sqrt();
    (m, m - sd, m + sd)
}

/// Classify a skill from its success and failure evidence alone. A skill is called strong
/// only when even the cautious end of the estimate is high, and weak only when even the
/// generous end is low; in between, or on thin evidence, it is shaky.
pub fn status(ok: f64, bad: f64) -> Status {
    let n = ok + bad;
    if n < 2.0 {
        return Status::Untested;
    }
    let (m, low, high) = estimate(ok, bad);
    if high < 0.62 || m < 0.45 {
        Status::Weak
    } else if low >= 0.72 {
        Status::Strong
    } else {
        Status::Shaky
    }
}

/// A skill's score from 0 to 100, for showing and ranking: the cautious end of the estimate,
/// so a few lucky answers do not read as mastery, eased down once it has gone unpractised.
/// None until there is any evidence at all.
pub fn mastery(st: Option<&SkillState>, now: i64) -> Option<f64> {
    let st = st?;
    // The same threshold as for a status: below it a skill is simply untested.
    if st.ok + st.bad < 2.0 {
        return None;
    }
    let (m, low, _) = estimate(st.ok, st.bad);
    // Halfway between the mean and its cautious end: honest about thin evidence without
    // being so harsh that a perfect record of ten reads as 70.
    let mut score = (m + low) / 2.0;
    let idle = (now - st.last_ts) as f64 / DAY as f64;
    let stable = stable_days(st);
    if idle > stable {
        // Past its stable period a skill fades towards an even chance, halving every stable period.
        let fade = 0.5f64.powf((idle - stable) / stable);
        score = 0.5 + (score - 0.5) * fade;
    }
    Some((score * 100.0).clamp(0.0, 100.0))
}

/// Skill evidence from an attempt that gives only an overall result (a self-rating, or a
/// sentence given up on), where there is no telling which skill went wrong.
///
/// The part of the sentence that was understood counts for every skill in it. The part
/// that was not is shared out among the skills by how likely each is to have been the
/// cause: skills the learner is weaker at, and harder constructions, take more of it. When
/// unknown words were involved, half the blame is put down to vocabulary and not to grammar.
///
/// Returns (skill, credit, weight) as `record_skill` takes them.
pub fn attribute(store: &Store, skills: &[String], score: f64, vocab_missed: bool) -> Vec<(String, f64, f64)> {
    if skills.is_empty() {
        return Vec::new();
    }
    let states = store.skill_states();
    let score = score.clamp(0.0, 1.0);
    // Self-assessment is weaker evidence than a graded answer, so it carries half weight.
    let ok_each = 0.5 * score;
    let blame_total = 0.5 * (1.0 - score) * if vocab_missed { 0.5 } else { 1.0 };
    let suspicion: Vec<f64> = skills
        .iter()
        .map(|id| {
            let p = states.get(id).map(|st| estimate(st.ok, st.bad).0).unwrap_or(0.5);
            let hardness = skills::skill(id).map(|s| s.weight as f64).unwrap_or(1.0);
            (1.0 - p).max(0.05) * (0.5 + hardness / 3.5)
        })
        .collect();
    let total: f64 = suspicion.iter().sum();
    skills
        .iter()
        .zip(&suspicion)
        .filter_map(|(id, s)| {
            let bad = blame_total * s / total;
            let weight = ok_each + bad;
            (weight > 1e-6).then(|| (id.clone(), ok_each / weight, weight))
        })
        .collect()
}

/// Days a strong skill can go unpractised before it counts as rusty. The more evidence
/// behind it, the longer it lasts, so re-tests come at growing intervals.
pub fn stable_days(st: &SkillState) -> f64 {
    10.0 + 4.0 * (st.ok + st.bad).min(30.0)
}

/// Status allowing for forgetting: a strong skill left alone too long becomes rusty.
pub fn status_at(st: &SkillState, now: i64) -> Status {
    let s = status(st.ok, st.bad);
    if s == Status::Strong && (now - st.last_ts) as f64 / DAY as f64 > stable_days(st) {
        return Status::Rusty;
    }
    s
}

pub fn status_now(st: Option<&SkillState>) -> Status {
    match st {
        Some(st) => status_at(st, paths::now()),
        None => Status::Untested,
    }
}

/// The name of the band a level falls in, going by the level alone. One set of names serves
/// for the level and the band, so that "Beginner" means one thing everywhere.
pub fn level_label(a: f64) -> &'static str {
    band_for(a).1
}

/// (band, name) for a level, going by the level alone: how hard the sentences are, whatever
/// the vocabulary and grammar have yet to show.
pub fn band_for(a: f64) -> (&'static str, &'static str) {
    BANDS.iter().rev().find(|b| a >= b.2).map(|b| (b.0, b.1)).unwrap_or((BANDS[0].0, BANDS[0].1))
}

// ---------- a CEFR-style reading level ----------

/// Where every learner begins: the bottom of A1, with the shortest and commonest sentences.
/// Nobody has to be placed; the level climbs quickly at first for anyone who knows more,
/// and a starting point or a short placement check is offered to those who want one.
pub const START_LEVEL: f64 = 8.0;

/// (band, name, the level at which it starts).
const BANDS: [(&str, &str, f64); 5] =
    [("Pre-A1", "Starting out", 0.0), ("A1", "Beginner", 8.0), ("A2", "Elementary", 22.0), ("B1", "Intermediate", 42.0), ("B2", "Upper intermediate", 68.0)];

/// Share of the running words of the text that must be known for each band.
const COVERAGE_NEEDED: [f64; 5] = [0.0, 0.0, 0.70, 0.82, 0.90];

/// The grammar a B1 reader has under control: the cases, the main tenses and verb forms.
const CORE: &[&str] = &[
    "case.gen", "case.dat", "case.abl", "tense.imperfect", "tense.future", "tense.perfect", "mood.subjunctive", "mood.infinitive", "mood.participle",
    "voice.passive", "pron.relative",
];
/// The constructions a B2 reader takes in their stride.
const ADVANCED: &[&str] = &[
    "syn.abl_absolute", "syn.aci", "syn.quod_statement", "syn.ut_purpose", "syn.cum_clause", "syn.conditional", "syn.indirect_question", "verb.deponent",
    "tense.pluperfect",
];

/// Where the learner stands on a CEFR-style scale for *reading the Vulgate New Testament*.
///
/// CEFR is not officially defined for Latin and covers speaking and writing too, so this is
/// an estimate for reading only. A band is reached when three things are all true: sentences
/// of that difficulty are being translated successfully (the level), enough of the running
/// vocabulary is known, and the grammar that band depends on is not weak. The text itself
/// tops out around B2: nothing in it can show C1 or C2.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Cefr {
    pub band: &'static str,
    pub name: &'static str,
    /// True until there is enough work to trust it.
    pub provisional: bool,
    /// How far through the band the level is, 0 to 1.
    pub progress: f64,
    pub next: Option<&'static str>,
    /// What is still missing for the next band, in plain words.
    pub needs: Vec<String>,
    /// True when the level alone would give a higher band, but vocabulary or grammar holds it back.
    pub held: bool,
}

/// What a set of skills still lacks: any that are weak, and too few of them tested.
fn grammar_gaps(states: &std::collections::HashMap<String, SkillState>, set: &[&str], strong_needed: usize, now: i64) -> Vec<String> {
    let name = |id: &str| skills::skill_name(id).split(['(', ':']).next().unwrap_or("").trim().to_lowercase();
    let status_of = |id: &&str| states.get(*id).map(|st| status_at(st, now)).unwrap_or(Status::Untested);
    let mut gaps = Vec::new();
    let weak: Vec<String> = set.iter().filter(|id| status_of(id) == Status::Weak).map(|id| name(id)).collect();
    if !weak.is_empty() {
        gaps.push(format!("These are still weak: {}", weak.join(", ")));
    }
    let untested: Vec<String> = set.iter().filter(|id| status_of(id) == Status::Untested).map(|id| name(id)).collect();
    if set.len() - untested.len() < 6 {
        gaps.push(format!("Not enough evidence yet on: {}", untested.iter().take(4).cloned().collect::<Vec<_>>().join(", ")));
    }
    let strong = set.iter().filter(|id| status_of(id) == Status::Strong).count();
    if strong < strong_needed && gaps.is_empty() {
        gaps.push(format!("{strong} of these are secure so far; {strong_needed} are needed"));
    }
    gaps
}

pub fn cefr(store: &Store) -> Cefr {
    let level = store.ability().unwrap_or(START_LEVEL);
    // Words the learner has actually shown they know, not those assumed from the level.
    let coverage = store.coverage().evidenced_of_text;
    let states = store.skill_states();
    let now = paths::now();
    let gaps = |band: usize| -> Vec<String> {
        let mut out = Vec::new();
        if coverage < COVERAGE_NEEDED[band] {
            out.push(format!(
                "Vocabulary: words you have shown you know cover {:.0}% of the text; {} needs {:.0}%",
                coverage * 100.0,
                BANDS[band].0,
                COVERAGE_NEEDED[band] * 100.0
            ));
        }
        match band {
            3 => out.extend(grammar_gaps(&states, CORE, 0, now)),
            4 => out.extend(grammar_gaps(&states, ADVANCED, 4, now)),
            _ => {}
        }
        out
    };
    let by_level = BANDS.iter().rposition(|b| level >= b.2).unwrap_or(0);
    // Each band's conditions must hold, and those of every band below it.
    let mut reached = 0;
    while reached < by_level && gaps(reached + 1).is_empty() {
        reached += 1;
    }
    let ceiling = BANDS.get(reached + 1).map(|b| b.2).unwrap_or(100.0);
    let mut needs = Vec::new();
    if reached + 1 < BANDS.len() {
        if level < ceiling {
            needs.push(format!("Level: you are at {level:.0}; {} starts at {ceiling:.0}", BANDS[reached + 1].0));
        }
        needs.extend(gaps(reached + 1));
    }
    Cefr {
        band: BANDS[reached].0,
        name: BANDS[reached].1,
        provisional: store.counted_attempts() < 30,
        progress: ((level - BANDS[reached].2) / (ceiling - BANDS[reached].2)).clamp(0.0, 1.0),
        next: BANDS.get(reached + 1).map(|b| b.0),
        needs,
        held: reached < by_level,
    }
}

/// Whether a construction of this difficulty is taken as already met by a learner who
/// starts at this level, before there is any evidence either way. It mirrors what is done
/// for vocabulary, where the commonest words are assumed from the level: someone placed at
/// A2 is not treated as new to the genitive, nor someone at B1 to the subjunctive.
pub fn assumed_grammar(ability: f64, weight: f32) -> bool {
    match ability {
        a if a >= 68.0 => true,
        a if a >= 42.0 => weight <= 2.0,
        a if a >= 22.0 => weight <= 1.0,
        _ => false,
    }
}

/// Result of one attempt, ready to be applied to the learner model.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// 0..1.
    pub score: f64,
    /// False for retries and composed sentences: the level is left alone.
    pub counted: bool,
    /// (skill id, credit 0..1, weight of the evidence).
    pub skills: Vec<(String, f64, f64)>,
    /// Lemmas the learner looked up or got wrong.
    pub missed: Vec<String>,
    pub hints: usize,
    /// How much a success says about the words in the sentence: 1 for a graded answer, less for self-rating.
    pub evidence: f64,
    /// What a drill was about (skill id or contrast name).
    pub tag: Option<String>,
    /// A second try at a sentence whose answer has already been seen. It is recorded, but
    /// says nothing new about what the learner knows.
    pub retry: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Applied {
    pub before: f64,
    pub after: f64,
    /// Words that became known through this attempt.
    pub learned: Vec<String>,
}

pub fn record_skill(store: &Store, skill: &str, credit: f64, weight: f64) -> Result<()> {
    // Older evidence fades so that recent work counts for more.
    store.ux(
        "INSERT INTO skill_state(user_id, skill, ok, bad, last_ts) VALUES(?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(user_id, skill) DO UPDATE SET ok = skill_state.ok*0.96 + excluded.ok, bad = skill_state.bad*0.96 + excluded.bad, last_ts = excluded.last_ts",
        vals![skill, credit * weight, (1.0 - credit) * weight, paths::now()],
    )?;
    // Only firm evidence goes into the history used to spot repeated errors: a graded
    // result, a clean success, or a clear share of the blame for a miss.
    if weight >= 0.5 || (1.0 - credit) * weight >= 0.2 {
        store.ux("INSERT INTO skill_events(user_id, ts, skill, credit) VALUES(?1, ?2, ?3, ?4)", vals![paths::now(), skill, credit])?;
    }
    Ok(())
}

// ---------- spaced review (FSRS) ----------

/// Where an item (a word or a sentence) stands in the review schedule.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sched {
    pub due: i64,
    /// Days between the last review and the next.
    pub ivl: i64,
    pub lapses: i64,
    pub reps: i64,
    pub state: i64,
    pub stability: f64,
    pub difficulty: f64,
    pub last_ts: i64,
}

fn at(ts: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp(ts, 0).unwrap_or_default()
}

/// The schedule after one review, by the FSRS algorithm (the scheduler Anki uses) with its
/// default parameters and whole-day intervals.
pub fn schedule(prev: Option<&Sched>, rating: Rating, now: i64) -> Sched {
    let fsrs = rs_fsrs::FSRS::new(rs_fsrs::Parameters { enable_short_term: false, ..Default::default() });
    let card = match prev {
        Some(p) => rs_fsrs::Card {
            due: at(p.due),
            stability: p.stability,
            difficulty: p.difficulty,
            elapsed_days: 0,
            scheduled_days: p.ivl,
            reps: p.reps as i32,
            lapses: p.lapses as i32,
            state: match p.state {
                1 => rs_fsrs::State::Learning,
                2 => rs_fsrs::State::Review,
                3 => rs_fsrs::State::Relearning,
                _ => rs_fsrs::State::New,
            },
            last_review: at(p.last_ts),
        },
        None => rs_fsrs::Card { due: at(now), last_review: at(now), ..Default::default() },
    };
    let next = fsrs.next(card, at(now), rating).card;
    let ivl = next.scheduled_days.max(1);
    Sched {
        due: now + ivl * DAY,
        ivl,
        lapses: next.lapses as i64,
        reps: next.reps as i64,
        state: next.state as i64,
        stability: next.stability,
        difficulty: next.difficulty,
        last_ts: now,
    }
}

fn lemma_sched(store: &Store, lemma: &str) -> Option<Sched> {
    store
        .uq("SELECT due, ivl, lapses, reps, state, stability, difficulty, last_ts FROM lemma_state WHERE user_id=?1 AND lemma=?2", vals![lemma])
        .first()
        .map(|r| Sched { due: r.i(0), ivl: r.i(1), lapses: r.i(2), reps: r.i(3), state: r.i(4), stability: r.f(5), difficulty: r.f(6), last_ts: r.i(7) })
}

fn save_lemma_sched(store: &Store, lemma: &str, s: &Sched) -> Result<()> {
    store.ux(
        "INSERT INTO lemma_state(user_id, lemma, due, ivl, lapses, reps, state, stability, difficulty, last_ts) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
         ON CONFLICT(user_id, lemma) DO UPDATE SET due=excluded.due, ivl=excluded.ivl, lapses=excluded.lapses, reps=excluded.reps,
             state=excluded.state, stability=excluded.stability, difficulty=excluded.difficulty, last_ts=excluded.last_ts",
        vals![lemma, s.due, s.ivl, s.lapses, s.reps, s.state, s.stability, s.difficulty, s.last_ts],
    )?;
    store.words_changed();
    Ok(())
}

/// A word was looked up, marked as unsure or missed: it is no longer known and comes back for review tomorrow.
pub fn lapse_lemma(store: &Store, lemma: &str) -> Result<()> {
    // A word met once or twice in the whole text is not worth reviewing: it is glossed
    // wherever it turns up instead.
    if store.rare(lemma) {
        return Ok(());
    }
    let now = paths::now();
    let prev = lemma_sched(store, lemma);
    let mut next = schedule(prev.as_ref(), Rating::Again, now);
    // The first time a word is tracked counts as a lapse too: it was not known when met.
    next.lapses = prev.map(|p| p.lapses).unwrap_or(0) + 1;
    save_lemma_sched(store, lemma, &next)?;
    store.ux(
        "INSERT INTO vocab(user_id, lemma, seen, ok, last_ts) VALUES(?1, ?2, 1, 0, ?3)
         ON CONFLICT(user_id, lemma) DO UPDATE SET seen = vocab.seen + 1, ok = 0, last_ts = excluded.last_ts",
        vals![lemma, now],
    )?;
    Ok(())
}

/// A tracked word that was due has been read correctly: its next review moves further off.
fn promote_lemma(store: &Store, lemma: &str) -> Result<()> {
    let now = paths::now();
    if let Some(prev) = lemma_sched(store, lemma) {
        // Anything due by the end of the learner's day counts as due.
        if prev.due <= store.day_end() {
            save_lemma_sched(store, lemma, &schedule(Some(&prev), Rating::Good, now))?;
        }
    }
    Ok(())
}

/// A word was met in a sentence the learner understood. Weak evidence (a passage marked
/// as followed, or read a second time) adds a little credit but does not move a due word
/// along its review schedule: only a sentence actually translated or answered on does.
pub fn credit_lemma(store: &Store, lemma: &str, amount: f64) -> Result<()> {
    store.ux(
        "INSERT INTO vocab(user_id, lemma, seen, ok, last_ts) VALUES(?1, ?2, 1, ?3, ?4)
         ON CONFLICT(user_id, lemma) DO UPDATE SET seen = vocab.seen + 1, ok = vocab.ok + excluded.ok, last_ts = excluded.last_ts",
        vals![lemma, amount, paths::now()],
    )?;
    store.words_changed();
    if amount >= 0.5 {
        promote_lemma(store, lemma)?;
    }
    Ok(())
}

fn distinct_lemmas(ex: &Exercise) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in &ex.words {
        if !w.lemma.is_empty() && !out.contains(&w.lemma) {
            out.push(w.lemma.clone());
        }
    }
    out
}

/// How a translation score reads as a review rating.
pub fn rating_for(score: f64, hints: usize) -> Rating {
    if score < 0.6 {
        Rating::Again
    } else if score < 0.75 {
        Rating::Hard
    } else if score < 0.95 || hints > 0 {
        Rating::Good
    } else {
        Rating::Easy
    }
}

/// Sentence review queue. A sentence enters it when it was missed or needed a hint; once
/// in, it stays and returns at growing intervals. A sentence read "mostly" right without
/// help does not enter: queueing those made the daily review grow without limit.
fn review_sentence(store: &Store, ex: &Exercise, mode: &str, out: &Outcome) -> Result<()> {
    let now = paths::now();
    let prev = store
        .uq(
            "SELECT due, ivl, lapses, reps, state, stability, difficulty, last_ts FROM review WHERE user_id=?1 AND source=?2 AND sentence_id=?3",
            vals![ex.source.code(), ex.id],
        )
        .first()
        .map(|r| Sched { due: r.i(0), ivl: r.i(1), lapses: r.i(2), reps: r.i(3), state: r.i(4), stability: r.f(5), difficulty: r.f(6), last_ts: r.i(7) });
    let rating = rating_for(out.score, out.hints);
    let enters = out.score < 0.6 || out.hints > 0;
    match &prev {
        None if !enters => return Ok(()),
        // Meeting a queued sentence early and getting it right is not a review.
        Some(p) if rating != Rating::Again && p.due > store.day_end() && mode != "review" => return Ok(()),
        _ => {}
    }
    let s = schedule(prev.as_ref(), rating, now);
    store.ux(
        "INSERT INTO review(user_id, source, sentence_id, due, ivl, lapses, reps, state, stability, difficulty, last_ts) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(user_id, source, sentence_id) DO UPDATE SET due=excluded.due, ivl=excluded.ivl, lapses=excluded.lapses, reps=excluded.reps,
             state=excluded.state, stability=excluded.stability, difficulty=excluded.difficulty, last_ts=excluded.last_ts",
        vals![ex.source.code(), ex.id, s.due, s.ivl, s.lapses, s.reps, s.state, s.stability, s.difficulty, s.last_ts],
    )?;
    Ok(())
}

/// Apply an attempt: store it, move the level, update skills, words and the review queue.
pub fn apply(store: &Store, ex: &Exercise, mode: &str, answer: &str, detail: &str, out: &Outcome) -> Result<Applied> {
    store.transaction(|| apply_inner(store, ex, mode, answer, detail, out))
}

fn apply_inner(store: &Store, ex: &Exercise, mode: &str, answer: &str, detail: &str, out: &Outcome) -> Result<Applied> {
    let before = store.ability().unwrap_or(START_LEVEL);
    if out.retry {
        store.ux(
            "INSERT INTO attempts(user_id, ts, source, sentence_id, mode, answer, score, counted, hints, detail, tag) VALUES(?1,?2,?3,?4,?5,?6,?7,0,?8,?9,?10)",
            vals![paths::now(), ex.source.code(), ex.id, mode, answer, out.score, out.hints, detail, out.tag.clone()],
        )?;
        return Ok(Applied { before, after: before, learned: Vec::new() });
    }
    let known_before = store.known_lemmas();
    let mut after = before;
    if out.counted {
        // The level moves fast at first and settles; a graded answer moves it more than a
        // self-rating or a sentence given up on, which say less about what was understood.
        let k = if store.counted_attempts() < 30 { 6.0 } else { 3.0 } * if out.evidence >= 1.0 { 1.0 } else { 0.6 };
        after = (before + k * (out.score - expected(before, ex.difficulty))).clamp(0.0, 100.0);
        store.set_ability(after)?;
    }
    store.ux(
        "INSERT INTO attempts(user_id, ts, source, sentence_id, mode, answer, score, counted, hints, detail, tag) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        vals![paths::now(), ex.source.code(), ex.id, mode, answer, out.score, out.counted, out.hints, detail, out.tag.clone()],
    )?;
    for (skill, credit, weight) in &out.skills {
        record_skill(store, skill, *credit, *weight)?;
    }
    for l in &out.missed {
        lapse_lemma(store, l)?;
    }
    let lemmas = distinct_lemmas(ex);
    let mut learned = Vec::new();
    if out.score >= 0.7 && ex.source == Source::Vulgate {
        for l in lemmas.iter().filter(|l| !out.missed.contains(l)) {
            credit_lemma(store, l, out.evidence)?;
        }
        let known_after = store.known_lemmas();
        learned = lemmas.iter().filter(|l| !known_before.contains(*l) && known_after.contains(*l)).cloned().collect();
    }
    review_sentence(store, ex, mode, out)?;
    Ok(Applied { before, after, learned })
}

/// A practice sentence was skipped without an attempt. That says something: sentences
/// that look too hard get skipped. The level eases down by a quarter of what a miss
/// would cost, so skipping the hard ones cannot hold a level up.
pub fn skipped(store: &Store, ex: &Exercise) -> Result<()> {
    let before = store.ability().unwrap_or(START_LEVEL);
    let k = if store.counted_attempts() < 30 { 6.0 } else { 3.0 };
    store.set_ability(before - 0.25 * k * expected(before, ex.difficulty))
}

/// A passage was read: recorded so the day's work and the activity chart include it.
/// A passage was read. `asked` is how many questions were put about it and `right` how many
/// were answered correctly; both are zero when there were none (the learner marked it
/// themselves, read it again, or read on without questions).
pub fn record_reading(store: &Store, first_id: i64, sentences: usize, followed: usize, again: bool, asked: usize, right: usize) -> Result<()> {
    let score = if sentences == 0 { 0.0 } else { followed as f64 / sentences as f64 };
    let detail = if asked > 0 { format!("{{\"asked\":{asked},\"right\":{right}}}") } else { String::new() };
    store.ux(
        "INSERT INTO attempts(user_id, ts, source, sentence_id, mode, answer, score, counted, hints, detail, tag) VALUES(?1,?2,'p',?3,?4,'',?5,0,?6,?7,NULL)",
        vals![paths::now(), first_id, if again { "rereading" } else { "reading" }, score, sentences, detail],
    )?;
    Ok(())
}

/// The share of a passage's sentences to ask about. It starts at three in four and falls as
/// the questions keep being answered correctly, so that a reader who is following the text
/// is checked less and reads more. One slip in the recent passages brings it back up.
pub fn question_share(store: &Store) -> f64 {
    let rows = store.uq("SELECT detail FROM attempts WHERE user_id=?1 AND mode='reading' AND detail != '' ORDER BY ts DESC, id DESC LIMIT 5", vals![]);
    let (mut asked, mut right) = (0i64, 0i64);
    for r in &rows {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&r.s(0)) {
            asked += v["asked"].as_i64().unwrap_or(0);
            right += v["right"].as_i64().unwrap_or(0);
        }
    }
    if rows.len() < 3 || asked < 6 {
        return 0.75;
    }
    match right as f64 / asked as f64 {
        r if r >= 0.9 => 1.0 / 3.0,
        r if r >= 0.75 => 0.5,
        _ => 0.75,
    }
}

pub fn record_probe(store: &Store, skill: &str, correct: bool) -> Result<()> {
    store.ux("INSERT INTO probes(user_id, ts, skill, correct) VALUES(?1,?2,?3,?4)", vals![paths::now(), skill, correct])?;
    record_skill(store, skill, if correct { 1.0 } else { 0.0 }, 1.0)
}

/// Pairs of skills that learners confuse, offered as mixed drills.
pub struct Contrast {
    pub id: &'static str,
    pub name: &'static str,
    pub a: &'static str,
    pub b: &'static str,
    pub card: &'static str,
}

pub const CONTRASTS: &[Contrast] = &[
    Contrast { id: "perfect-imperfect", name: "Perfect or imperfect?", a: "tense.perfect", b: "tense.imperfect",
        card: "Both are past. The perfect (dixit) is a completed act: he said. The imperfect (dicebat) is ongoing or repeated: he was saying, he used to say. Look for -ba- in the imperfect, and for the changed stem (dic- to dix-) in the perfect." },
    Contrast { id: "perfect-pluperfect", name: "Perfect or pluperfect?", a: "tense.perfect", b: "tense.pluperfect",
        card: "Dixit, he said; dixerat, he had said. The pluperfect adds -era- (or -isse- in the subjunctive) to the perfect stem and steps one stage further back in time." },
    Contrast { id: "future-futperf", name: "Future or future perfect?", a: "tense.future", b: "tense.futperf",
        card: "Dicet, he will say; dixerit, he will have said. The future perfect is built on the perfect stem with -eri-, and after si or cum English usually renders it as a plain present." },
    Contrast { id: "passive-deponent", name: "Passive or deponent?", a: "voice.passive", b: "verb.deponent",
        card: "Both end in -tur, -ntur. A passive has an active form elsewhere (dicitur, it is said, from dico). A deponent has no active form and means something active (loquitur, he speaks). You have to know which verbs are deponent." },
    Contrast { id: "dative-ablative", name: "Dative or ablative?", a: "case.dat", b: "case.abl",
        card: "In the plural, and in the second declension singular, the two look alike (-is, -o). The dative is 'to' or 'for' a person and has no preposition. The ablative usually follows a preposition or gives means, manner or time." },
    Contrast { id: "genitive-dative", name: "Genitive or dative?", a: "case.gen", b: "case.dat",
        card: "First-declension -ae and fifth-declension -ei can be either. The genitive hangs on a noun ('of'); the dative goes with the verb ('to, for')." },
    Contrast { id: "ut-purpose-noun", name: "ut: purpose, or the thing asked?", a: "syn.ut_purpose", b: "syn.ut_noun",
        card: "Ut + subjunctive after a verb of motion or action gives its purpose or result: he came in order to see. After a verb of asking, ordering or bringing about, it is the content of the request: he asked them to stay." },
    Contrast { id: "aci-quod", name: "Two ways to report speech", a: "syn.aci", b: "syn.quod_statement",
        card: "Classical style: accusative and infinitive (dicunt eum venisse). Vulgate style: quia, quod or quoniam with a finite verb (dicunt quia venit). Both mean 'they say that he has come'." },
    Contrast { id: "participle-ablabs", name: "Participle or ablative absolute?", a: "mood.participle", b: "syn.abl_absolute",
        card: "A participle normally agrees with a noun in the main clause: respondens Iesus dixit, Jesus answering said. In an ablative absolute the noun and participle are both ablative and stand apart from the main clause: his dictis, when this had been said." },
    Contrast { id: "cum-clause-temporal", name: "cum with subjunctive, or a time clause?", a: "syn.cum_clause", b: "syn.temporal",
        card: "Cum + subjunctive: when, since or although, colouring the main action. Dum, donec, postquam and cum + indicative simply fix the time." },
];

pub fn contrast(id: &str) -> Option<&'static Contrast> {
    CONTRASTS.iter().find(|c| c.id == id)
}

/// A suggestion for what to drill, with the evidence behind it.
#[derive(Clone)]
pub struct Recommendation {
    pub skill: &'static Skill,
    pub misses: i64,
    pub total: i64,
    /// A contrast drill to use in place of the plain drill, when the partner skill is also slipping.
    pub contrast: Option<&'static Contrast>,
}

impl Recommendation {
    pub fn title(&self) -> String {
        match self.contrast {
            Some(c) => format!("Drill: {}", c.name),
            None => format!("Drill: {}", self.skill.name),
        }
    }
    pub fn reason(&self) -> String {
        if self.total > 0 {
            format!("{} missed {} of {} times this week", self.skill.name, self.misses, self.total)
        } else {
            format!("{} is marked weak", self.skill.name)
        }
    }
    pub fn tag(&self) -> &'static str {
        self.contrast.map(|c| c.id).unwrap_or(self.skill.id)
    }
}

/// The skill most worth drilling: the one missed most often in the last week, or failing that a weak one.
/// Skills already drilled today, on the avoid list, or absent from the chosen sources are passed over.
pub fn recommend(store: &Store) -> Option<Recommendation> {
    let drilled = store.drilled_today();
    let avoid = store.avoid();
    let counts = store.skill_counts(&store.scope());
    let usable = |id: &str| {
        skills::skill(id).filter(|s| s.tagged && !avoid.iter().any(|a| a == id) && counts.get(id).copied().unwrap_or(0) >= 5)
    };
    let mut misses: Vec<(String, i64, i64)> = store
        .uq(
            "SELECT skill, CAST(sum(CASE WHEN credit < 0.5 THEN 1 ELSE 0 END) AS BIGINT), count(*) FROM skill_events
             WHERE user_id=?1 AND ts >= ?2 GROUP BY skill",
            vals![paths::now() - 7 * DAY],
        )
        .iter()
        .map(|r| (r.s(0), r.i(1), r.i(2)))
        .filter(|m| m.1 >= 2)
        .collect();
    // Worst miss rate first, then most misses; the name breaks ties so the order is stable.
    misses.sort_by(|a, b| {
        let (ra, rb) = (a.1 as f64 / a.2 as f64, b.1 as f64 / b.2 as f64);
        rb.partial_cmp(&ra).unwrap().then(b.1.cmp(&a.1)).then(a.0.cmp(&b.0))
    });
    let missed_ids: Vec<&str> = misses.iter().map(|m| m.0.as_str()).collect();
    for (id, m, total) in &misses {
        let Some(skill) = usable(id) else { continue };
        // Prefer a contrast drill when the skill it is confused with is slipping too.
        let pair = CONTRASTS.iter().find(|c| (c.a == id && missed_ids.contains(&c.b)) || (c.b == id && missed_ids.contains(&c.a)));
        let rec = Recommendation { skill, misses: *m, total: *total, contrast: pair };
        if drilled.iter().any(|d| d == rec.tag() || d == skill.id) {
            continue;
        }
        return Some(rec);
    }
    let states = store.skill_states();
    let mut weak: Vec<(&str, f64)> = states
        .iter()
        .filter(|(_, st)| status(st.ok, st.bad) == Status::Weak)
        .map(|(id, st)| (id.as_str(), (st.ok + 1.0) / (st.ok + st.bad + 2.0)))
        .collect();
    weak.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    for (id, _) in weak {
        if let Some(skill) = usable(id) {
            if !drilled.iter().any(|d| d == skill.id) {
                return Some(Recommendation { skill, misses: 0, total: 0, contrast: None });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expectation_is_monotonic() {
        assert!(expected(50.0, 30.0) > expected(50.0, 50.0));
        assert!((expected(40.0, 40.0) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn strong_needs_enough_evidence_and_mastery_is_cautious() {
        assert_eq!(status(4.0, 0.0), Status::Shaky, "four right answers are not yet mastery");
        assert_eq!(status(5.0, 0.0), Status::Strong);
        assert_eq!(status(2.0, 2.0), Status::Shaky, "an even record is not called weak on four answers");
        assert_eq!(status(2.0, 6.0), Status::Weak);
        let now = 1_000 * DAY;
        let at = |ok, bad, days: i64| mastery(Some(&SkillState { ok, bad, last_ts: now - days * DAY }), now);
        assert_eq!(mastery(None, now), None);
        assert_eq!(at(0.3, 0.2, 0), None, "no score on almost no evidence");
        let (few, many) = (at(3.0, 0.0, 0).unwrap(), at(20.0, 0.0, 0).unwrap());
        assert!(few < many && few < 80.0 && many > 90.0, "{few} {many}");
        assert!(at(5.0, 5.0, 0).unwrap() < 50.0 && at(1.0, 9.0, 0).unwrap() < 20.0);
        // Left alone long enough, a good score eases back towards the middle.
        let (fresh, stale) = (at(10.0, 0.0, 1).unwrap(), at(10.0, 0.0, 200).unwrap());
        assert!(stale < fresh - 10.0 && stale > 50.0, "{fresh} {stale}");
    }

    #[test]
    fn status_bands() {
        assert_eq!(status(0.0, 0.0), Status::Untested);
        assert_eq!(status(1.0, 4.0), Status::Weak);
        assert_eq!(status(3.0, 2.0), Status::Shaky);
        assert_eq!(status(9.0, 1.0), Status::Strong);
    }

    #[test]
    fn strong_skills_go_rusty_and_more_evidence_lasts_longer() {
        let now = 1_000 * DAY;
        let little = SkillState { ok: 5.0, bad: 0.0, last_ts: now - 35 * DAY };
        let lots = SkillState { ok: 20.0, bad: 1.0, last_ts: now - 35 * DAY };
        assert_eq!(status_at(&little, now), Status::Rusty);
        assert_eq!(status_at(&lots, now), Status::Strong);
        assert_eq!(status_at(&SkillState { last_ts: now - 200 * DAY, ..lots }, now), Status::Rusty);
        // Weak skills stay weak however old the evidence.
        assert_eq!(status_at(&SkillState { ok: 1.0, bad: 4.0, last_ts: 0 }, now), Status::Weak);
    }

    #[test]
    fn contrasts_refer_to_real_tagged_skills() {
        for c in CONTRASTS {
            for id in [c.a, c.b] {
                assert!(skills::skill(id).map(|s| s.tagged).unwrap_or(false), "{id}");
            }
        }
    }
}
