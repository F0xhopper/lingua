//! The learner model: overall level, per-skill evidence, words to review and the sentence review queue.

use crate::paths::{self, DAY};
use crate::store::{Exercise, Store};
use anyhow::Result;
use rusqlite::params;

/// Probability-like expectation of success for a learner at `ability` on a sentence of `difficulty`.
pub fn expected(ability: f64, difficulty: f64) -> f64 {
    1.0 / (1.0 + (-(ability - difficulty) / 15.0).exp())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Untested,
    Weak,
    Shaky,
    Strong,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Untested => "untested",
            Status::Weak => "weak",
            Status::Shaky => "shaky",
            Status::Strong => "strong",
        }
    }
}

/// Classify a skill from its success and failure evidence.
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
    /// False for retries, give-ups shown the answer and skipped work: the level is left alone.
    pub counted: bool,
    /// (skill id, credit 0..1, weight of the evidence).
    pub skills: Vec<(String, f64, f64)>,
    /// Lemmas the learner looked up or got wrong.
    pub missed: Vec<String>,
    pub hints: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Applied {
    pub before: f64,
    pub after: f64,
}

pub fn record_skill(store: &Store, skill: &str, credit: f64, weight: f64) -> Result<()> {
    // Older evidence fades so that recent work counts for more.
    store.db.execute(
        "INSERT INTO skill_state(skill, ok, bad, last_ts) VALUES(?1, ?2, ?3, ?4)
         ON CONFLICT(skill) DO UPDATE SET ok = ok*0.96 + excluded.ok, bad = bad*0.96 + excluded.bad, last_ts = excluded.last_ts",
        params![skill, credit * weight, (1.0 - credit) * weight, paths::now()],
    )?;
    Ok(())
}

const BOX_DAYS: [i64; 6] = [1, 3, 7, 16, 35, 90];

fn lapse_lemma(store: &Store, lemma: &str) -> Result<()> {
    let now = paths::now();
    store.db.execute(
        "INSERT INTO lemma_state(lemma, box, due, lapses, last_ts) VALUES(?1, 0, ?2, 1, ?3)
         ON CONFLICT(lemma) DO UPDATE SET box = 0, due = excluded.due, lapses = lapses + 1, last_ts = excluded.last_ts",
        params![lemma, now + DAY, now],
    )?;
    Ok(())
}

fn promote_lemma(store: &Store, lemma: &str) -> Result<()> {
    let now = paths::now();
    let row: Option<i64> = {
        use rusqlite::OptionalExtension;
        store.db.query_row("SELECT box FROM lemma_state WHERE lemma=?1 AND due <= ?2", params![lemma, now], |r| r.get(0)).optional()?
    };
    if let Some(b) = row {
        let nb = (b + 1).min(BOX_DAYS.len() as i64 - 1);
        store.db.execute(
            "UPDATE lemma_state SET box=?2, due=?3, last_ts=?4 WHERE lemma=?1",
            params![lemma, nb, now + BOX_DAYS[nb as usize] * DAY, now],
        )?;
    }
    Ok(())
}

/// Apply an attempt: store it, move the level, update skills, words and the review queue.
pub fn apply(store: &Store, ex: &Exercise, mode: &str, answer: &str, detail: &str, out: &Outcome) -> Result<Applied> {
    let before = store.ability().unwrap_or(20.0);
    let mut after = before;
    if out.counted {
        let k = if store.counted_attempts() < 30 { 6.0 } else { 3.0 };
        after = (before + k * (out.score - expected(before, ex.difficulty))).clamp(0.0, 100.0);
        store.set_ability(after)?;
    }
    store.db.execute(
        "INSERT INTO attempts(ts, source, sentence_id, mode, answer, score, counted, hints, detail) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![paths::now(), ex.source.code(), ex.id, mode, answer, out.score, out.counted as i64, out.hints as i64, detail],
    )?;
    for (skill, credit, weight) in &out.skills {
        record_skill(store, skill, *credit, *weight)?;
    }
    for l in &out.missed {
        lapse_lemma(store, l)?;
    }
    if out.score >= 0.7 {
        for w in &ex.words {
            if !out.missed.contains(&w.lemma) {
                promote_lemma(store, &w.lemma)?;
            }
        }
    }
    // Sentence review queue: failures come back tomorrow, successes at growing intervals.
    let now = paths::now();
    let existing: Option<i64> = {
        use rusqlite::OptionalExtension;
        store
            .db
            .query_row("SELECT interval FROM review WHERE source=?1 AND sentence_id=?2", params![ex.source.code(), ex.id], |r| r.get(0))
            .optional()?
    };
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
    Ok(Applied { before, after })
}

pub fn record_probe(store: &Store, skill: &str, correct: bool) -> Result<()> {
    store.db.execute("INSERT INTO probes(ts, skill, correct) VALUES(?1,?2,?3)", params![paths::now(), skill, correct as i64])?;
    record_skill(store, skill, if correct { 1.0 } else { 0.0 }, 1.0)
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
}
