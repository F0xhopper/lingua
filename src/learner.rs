//! The learner model: overall level, per-skill evidence, known vocabulary, words to review
//! and the sentence review queue.

use crate::paths::{self, DAY};
use crate::skills::{self, Skill};
use crate::store::{Exercise, SkillState, Source, Store};
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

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

/// Classify a skill from its success and failure evidence alone.
pub fn status(ok: f64, bad: f64) -> Status {
    let n = ok + bad;
    if n < 2.0 {
        return Status::Untested;
    }
    let m = (ok + 1.0) / (n + 2.0);
    if m < 0.55 {
        Status::Weak
    } else if m < 0.8 || n < 4.0 {
        Status::Shaky
    } else {
        Status::Strong
    }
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

pub fn level_label(a: f64) -> &'static str {
    match a as i64 {
        i64::MIN..=14 => "Beginner",
        15..=34 => "Primer",
        35..=54 => "Developing reader",
        55..=74 => "Confident reader",
        _ => "Fluent reader",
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
}

#[derive(Debug, Clone, Default)]
pub struct Applied {
    pub before: f64,
    pub after: f64,
    /// Words that became known through this attempt.
    pub learned: Vec<String>,
}

pub fn record_skill(store: &Store, skill: &str, credit: f64, weight: f64) -> Result<()> {
    // Older evidence fades so that recent work counts for more.
    store.db.execute(
        "INSERT INTO skill_state(skill, ok, bad, last_ts) VALUES(?1, ?2, ?3, ?4)
         ON CONFLICT(skill) DO UPDATE SET ok = ok*0.96 + excluded.ok, bad = bad*0.96 + excluded.bad, last_ts = excluded.last_ts",
        params![skill, credit * weight, (1.0 - credit) * weight, paths::now()],
    )?;
    // Only firm evidence goes into the history used to spot repeated errors.
    if weight >= 0.5 {
        store.db.execute("INSERT INTO skill_events(ts, skill, credit) VALUES(?1, ?2, ?3)", params![paths::now(), skill, credit])?;
    }
    Ok(())
}

const BOX_DAYS: [i64; 6] = [1, 3, 7, 16, 35, 90];

/// A word was looked up or missed: it is no longer known and comes back for review tomorrow.
pub fn lapse_lemma(store: &Store, lemma: &str) -> Result<()> {
    let now = paths::now();
    store.db.execute(
        "INSERT INTO lemma_state(lemma, box, due, lapses, last_ts) VALUES(?1, 0, ?2, 1, ?3)
         ON CONFLICT(lemma) DO UPDATE SET box = 0, due = excluded.due, lapses = lapses + 1, last_ts = excluded.last_ts",
        params![lemma, now + DAY, now],
    )?;
    store.db.execute(
        "INSERT INTO vocab(lemma, seen, ok, last_ts) VALUES(?1, 1, 0, ?2)
         ON CONFLICT(lemma) DO UPDATE SET seen = seen + 1, ok = 0, last_ts = excluded.last_ts",
        params![lemma, now],
    )?;
    Ok(())
}

fn promote_lemma(store: &Store, lemma: &str) -> Result<()> {
    let now = paths::now();
    let row: Option<i64> = store.db.query_row("SELECT box FROM lemma_state WHERE lemma=?1 AND due <= ?2", params![lemma, now], |r| r.get(0)).optional()?;
    if let Some(b) = row {
        let nb = (b + 1).min(BOX_DAYS.len() as i64 - 1);
        store.db.execute(
            "UPDATE lemma_state SET box=?2, due=?3, last_ts=?4 WHERE lemma=?1",
            params![lemma, nb, now + BOX_DAYS[nb as usize] * DAY, now],
        )?;
    }
    Ok(())
}

/// A word was met in a sentence the learner understood.
pub fn credit_lemma(store: &Store, lemma: &str, amount: f64) -> Result<()> {
    store.db.execute(
        "INSERT INTO vocab(lemma, seen, ok, last_ts) VALUES(?1, 1, ?2, ?3)
         ON CONFLICT(lemma) DO UPDATE SET seen = seen + 1, ok = ok + excluded.ok, last_ts = excluded.last_ts",
        params![lemma, amount, paths::now()],
    )?;
    promote_lemma(store, lemma)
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

/// Apply an attempt: store it, move the level, update skills, words and the review queue.
pub fn apply(store: &Store, ex: &Exercise, mode: &str, answer: &str, detail: &str, out: &Outcome) -> Result<Applied> {
    let before = store.ability().unwrap_or(20.0);
    let known_before = store.known_lemmas();
    let mut after = before;
    if out.counted {
        let k = if store.counted_attempts() < 30 { 6.0 } else { 3.0 };
        after = (before + k * (out.score - expected(before, ex.difficulty))).clamp(0.0, 100.0);
        store.set_ability(after)?;
    }
    store.db.execute(
        "INSERT INTO attempts(ts, source, sentence_id, mode, answer, score, counted, hints, detail, tag) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![paths::now(), ex.source.code(), ex.id, mode, answer, out.score, out.counted as i64, out.hints as i64, detail, out.tag],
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
    // Sentence review queue: failures come back tomorrow, successes at growing intervals.
    let now = paths::now();
    let existing: Option<i64> = store
        .db
        .query_row("SELECT interval FROM review WHERE source=?1 AND sentence_id=?2", params![ex.source.code(), ex.id], |r| r.get(0))
        .optional()?;
    if out.score < 0.6 {
        store.db.execute("INSERT OR REPLACE INTO review VALUES(?1,?2,?3,1)", params![ex.source.code(), ex.id, now + DAY])?;
    } else if let Some(iv) = existing {
        let next = iv * 3;
        if next > 30 {
            store.db.execute("DELETE FROM review WHERE source=?1 AND sentence_id=?2", params![ex.source.code(), ex.id])?;
        } else {
            store.db.execute(
                "UPDATE review SET due=?3, interval=?4 WHERE source=?1 AND sentence_id=?2",
                params![ex.source.code(), ex.id, now + next * DAY, next],
            )?;
        }
    }
    Ok(Applied { before, after, learned })
}

pub fn record_probe(store: &Store, skill: &str, correct: bool) -> Result<()> {
    store.db.execute("INSERT INTO probes(ts, skill, correct) VALUES(?1,?2,?3)", params![paths::now(), skill, correct as i64])?;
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
    let mut misses: Vec<(String, i64, i64)> = Vec::new();
    if let Ok(mut st) = store.db.prepare(
        "SELECT skill, sum(credit < 0.5), count(*) FROM skill_events WHERE ts >= ?1 GROUP BY skill
         HAVING sum(credit < 0.5) >= 2 ORDER BY sum(credit < 0.5) * 1.0 / count(*) DESC, sum(credit < 0.5) DESC",
    ) {
        if let Ok(rows) = st.query_map(params![paths::now() - 7 * DAY], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))) {
            misses.extend(rows.flatten());
        }
    }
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
