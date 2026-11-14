//! Choosing what to practise next.

use crate::learner::{self, Status};
use crate::store::{Source, Store};
use rand::seq::SliceRandom;
use rand::Rng;
use rusqlite::params;
use std::collections::HashSet;

const RECENT: &str = "s.id NOT IN (SELECT sentence_id FROM attempts WHERE source='v' ORDER BY id DESC LIMIT 300)";

struct Cand {
    id: i64,
    difficulty: f64,
    skills: Vec<String>,
}

fn candidates(store: &Store, cond: &str, lo: f64, hi: f64, limit: i64) -> Vec<Cand> {
    let sql = format!(
        "SELECT s.id, s.difficulty, (SELECT group_concat(skill) FROM c.sentence_skills k WHERE k.sentence_id = s.id)
         FROM c.sentences s WHERE {cond} AND s.difficulty BETWEEN ?1 AND ?2 ORDER BY random() LIMIT ?3"
    );
    let mut out = Vec::new();
    if let Ok(mut st) = store.db.prepare(&sql) {
        if let Ok(rows) = st.query_map(params![lo, hi, limit], |r| {
            Ok(Cand {
                id: r.get(0)?,
                difficulty: r.get(1)?,
                skills: r.get::<_, Option<String>>(2)?.unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
            })
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// Adaptive choice: near the learner's level, weighted towards focus skills, weak skills and words due for review.
pub fn pick_adaptive(store: &Store, exclude: &[i64]) -> Option<i64> {
    let ability = store.ability().unwrap_or(20.0);
    let scope = store.scope().sql();
    let target = (ability - 10.0).max(2.0);
    let mut span = 12.0;
    let mut cands = Vec::new();
    while span <= 110.0 {
        cands = candidates(store, &format!("{scope} AND {RECENT}"), target - span, target + span, 250);
        cands.retain(|c| !exclude.contains(&c.id));
        if cands.len() >= 8 {
            break;
        }
        span *= 2.0;
    }
    if cands.is_empty() {
        // Small scope already worked through: allow repeats.
        cands = candidates(store, &scope, 0.0, 100.0, 250);
        cands.retain(|c| !exclude.contains(&c.id));
    }
    if cands.is_empty() {
        return None;
    }

    let focus = store.focus();
    let avoid = store.avoid();
    let states = store.skill_states();
    let due = store.lemmas_due();
    let mut due_sentences: HashSet<i64> = HashSet::new();
    if !due.is_empty() {
        let marks = vec!["?"; due.len()].join(",");
        let sql = format!("SELECT DISTINCT sentence_id FROM c.tokens WHERE lemma IN ({marks})");
        if let Ok(mut st) = store.db.prepare(&sql) {
            if let Ok(rows) = st.query_map(rusqlite::params_from_iter(due.iter()), |r| r.get::<_, i64>(0)) {
                due_sentences.extend(rows.flatten());
            }
        }
    }

    let weights: Vec<f64> = cands
        .iter()
        .map(|c| {
            let mut w = 1.0;
            for s in &c.skills {
                if focus.contains(s) {
                    w += 3.0;
                }
                let (ok, bad) = states.get(s).copied().unwrap_or((0.0, 0.0));
                w += match learner::status(ok, bad) {
                    Status::Weak => 1.5,
                    Status::Shaky => 0.7,
                    Status::Untested => 0.3,
                    Status::Strong => 0.0,
                };
            }
            if due_sentences.contains(&c.id) {
                w += 2.5;
            }
            let z = (c.difficulty - target) / 10.0;
            w *= (-0.5 * z * z).exp().max(0.05);
            if c.skills.iter().any(|s| avoid.contains(s)) {
                w *= 0.02;
            }
            w
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let mut roll = rand::thread_rng().gen::<f64>() * total;
    for (c, w) in cands.iter().zip(&weights) {
        roll -= w;
        if roll <= 0.0 {
            return Some(c.id);
        }
    }
    cands.last().map(|c| c.id)
}

/// Spread `n` picks across a difficulty-sorted list so a drill climbs from easy to hard.
fn climb(mut cands: Vec<Cand>, ability: f64, n: usize) -> Vec<i64> {
    cands.sort_by(|a, b| a.difficulty.partial_cmp(&b.difficulty).unwrap());
    // Prefer sentences the learner can otherwise read; fall back to everything.
    let reachable: Vec<&Cand> = cands.iter().filter(|c| c.difficulty <= ability + 12.0).collect();
    let pool: Vec<&Cand> = if reachable.len() >= n { reachable } else { cands.iter().collect() };
    if pool.len() <= n {
        return pool.iter().map(|c| c.id).collect();
    }
    let mut rng = rand::thread_rng();
    let step = pool.len() as f64 / n as f64;
    (0..n)
        .map(|i| {
            let lo = (i as f64 * step) as usize;
            let hi = (((i + 1) as f64 * step) as usize).min(pool.len()).max(lo + 1);
            pool[rng.gen_range(lo..hi)].id
        })
        .collect()
}

/// Sentences exercising one skill, easiest first.
pub fn drill_skill(store: &Store, skill: &str, n: usize) -> Vec<i64> {
    let scope = store.scope().sql();
    let safe: String = skill.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_').collect();
    let cond = format!("{scope} AND s.id IN (SELECT sentence_id FROM c.sentence_skills WHERE skill='{safe}')");
    let cands = candidates(store, &cond, 0.0, 100.0, 4000);
    climb(cands, store.ability().unwrap_or(20.0), n)
}

/// Sentences containing one lemma, easiest first.
pub fn drill_lemma(store: &Store, lemma: &str, n: usize) -> Vec<i64> {
    let scope = store.scope().sql();
    let safe: String = lemma.chars().filter(|c| c.is_alphabetic()).collect();
    if safe.is_empty() {
        return Vec::new();
    }
    let cond = format!("{scope} AND s.id IN (SELECT sentence_id FROM c.tokens WHERE lemma='{safe}' COLLATE NOCASE OR form='{safe}' COLLATE NOCASE)");
    let cands = candidates(store, &cond, 0.0, 100.0, 4000);
    climb(cands, store.ability().unwrap_or(20.0), n)
}

/// Consecutive sentences from one book, starting after the bookmark.
pub fn read_through(store: &Store, book_id: i64, n: usize) -> Vec<i64> {
    let after = store.bookmark(book_id).unwrap_or(0);
    let mut out = Vec::new();
    if let Ok(mut st) = store.db.prepare("SELECT id FROM c.sentences WHERE book_id=?1 AND id > ?2 ORDER BY id LIMIT ?3") {
        if let Ok(rows) = st.query_map(params![book_id, after, n as i64], |r| r.get::<_, i64>(0)) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// Due reviews, shuffled.
pub fn reviews(store: &Store, n: usize) -> Vec<(Source, i64)> {
    let mut due = store.reviews_due();
    due.shuffle(&mut rand::thread_rng());
    due.truncate(n);
    due
}

/// The easiest sentence showing a skill, used as the worked example on a drill card.
pub fn example_for(store: &Store, skill: &str) -> Option<i64> {
    store
        .db
        .query_row(
            "SELECT s.id FROM c.sentences s JOIN c.sentence_skills k ON k.sentence_id = s.id
             WHERE k.skill = ?1 AND s.n_tokens BETWEEN 4 AND 12 AND s.reference != '' ORDER BY s.difficulty LIMIT 1",
            params![skill],
            |r| r.get(0),
        )
        .ok()
}
