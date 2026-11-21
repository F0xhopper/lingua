//! Choosing what to practise next.

use crate::learner::{self, Contrast, Status};
use crate::store::{Source, Store};
use rand::seq::SliceRandom;
use rand::Rng;
use rusqlite::params;
use std::collections::{HashMap, HashSet};

/// SQL condition excluding sentences attempted lately.
fn not_recent(store: &Store) -> String {
    let ids = store.recent_ids(300);
    if ids.is_empty() {
        "1".into()
    } else {
        format!("s.id NOT IN ({})", ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","))
    }
}

/// A sentence fit to be translated on its own: five words at least, or one with the rest of
/// its verse beside it to be joined to. Three words cut out of a conversation are not.
const STANDS_ALONE: &str = "(s.n_tokens >= 5 OR EXISTS (SELECT 1 FROM sentences o WHERE o.id IN (s.id - 1, s.id + 1) AND o.book_id = s.book_id AND o.chapter = s.chapter AND o.reference = s.reference AND o.reference != ''))";

struct Cand {
    id: i64,
    difficulty: f64,
    skills: Vec<String>,
    /// Lemmas in the sentence the learner is not yet taken to know.
    unknown: usize,
    book_id: i64,
}

/// How many candidates are looked at for one that is a whole thought before any is taken.
const STANDS_TRIES: usize = 12;

/// True when the sentence, set with its neighbours as it would be for translation, is a
/// whole thought: not the introduction to something said, nor cut off in the middle.
pub fn stands(store: &Store, id: i64) -> bool {
    store.load_unit(id).map(|(ex, _)| ex.stands()).unwrap_or(false)
}

fn candidates(store: &Store, cond: &str, lo: f64, hi: f64, limit: i64) -> Vec<Cand> {
    let sql = format!(
        "SELECT s.id, s.difficulty, (SELECT group_concat(skill) FROM sentence_skills k WHERE k.sentence_id = s.id), s.book_id
         FROM sentences s WHERE {cond} AND s.difficulty BETWEEN ?1 AND ?2 ORDER BY random() LIMIT ?3"
    );
    let mut out = Vec::new();
    if let Ok(mut st) = store.corpus.prepare(&sql) {
        if let Ok(rows) = st.query_map(params![lo, hi, limit], |r| {
            Ok(Cand {
                id: r.get(0)?,
                difficulty: r.get(1)?,
                skills: r.get::<_, Option<String>>(2)?.unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
                unknown: 0,
                book_id: r.get(3)?,
            })
        }) {
            out.extend(rows.flatten());
        }
    }
    let repeats = store.duplicate_ids();
    out.retain(|c: &Cand| !repeats.contains(&c.id));
    out
}

/// Fill in how many unknown words each candidate contains.
fn count_unknown(store: &Store, cands: &mut [Cand]) {
    let known = store.known_lemmas();
    let ids: Vec<i64> = cands.iter().map(|c| c.id).collect();
    let lemmas: HashMap<i64, Vec<String>> = store.sentence_lemmas(&ids);
    for c in cands.iter_mut() {
        c.unknown = lemmas.get(&c.id).map(|ls| ls.iter().filter(|l| !known.contains(*l)).count()).unwrap_or(0);
    }
}

/// How much a sentence is wanted, by its number of unknown words. One new word is ideal:
/// enough to learn from, few enough that the rest of the sentence carries it.
fn vocab_factor(unknown: usize) -> f64 {
    match unknown {
        0 => 1.0,
        1 => 1.3,
        2 => 0.7,
        3 => 0.15,
        _ => 0.03,
    }
}

/// How much a sentence is wanted, by how many constructions in it the learner has not yet
/// been tested on. As with words, one new thing at a time: a sentence that brings two or
/// three unfamiliar constructions at once teaches none of them.
fn grammar_factor(untested: usize) -> f64 {
    match untested {
        0 | 1 => 1.0,
        2 => 0.2,
        _ => 0.03,
    }
}

/// Number of unknown words in one sentence (for display).
pub fn unknown_words(store: &Store, lemmas: &[String]) -> Vec<String> {
    let known = store.known_lemmas();
    let mut out: Vec<String> = Vec::new();
    for l in lemmas {
        if !known.contains(l) && !out.contains(l) {
            out.push(l.clone());
        }
    }
    out
}

/// Adaptive choice: near the learner's level, at most a word or two unknown, weighted towards
/// focus skills, weak or rusty skills and words due for review.
pub fn pick_adaptive(store: &Store, exclude: &[i64]) -> Option<i64> {
    let ability = store.ability().unwrap_or(learner::START_LEVEL);
    let scope = store.scope().sql();
    // Aim for sentences the learner gets right about four times in five: hard enough to
    // learn from, easy enough to keep reading.
    let target = (ability - 22.0).max(2.0);
    let mut span = 12.0;
    let mut cands = Vec::new();
    let recent = not_recent(store);
    while span <= 110.0 {
        cands = candidates(store, &format!("{scope} AND {recent} AND {STANDS_ALONE}"), target - span, target + span, 250);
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
    count_unknown(store, &mut cands);

    let focus = store.focus();
    let avoid = store.avoid();
    let states = store.skill_states();
    let due = store.lemmas_due();
    // Practice supports the reading: sentences from the book being read are preferred, and
    // most of all the ones already read there, which are worth getting exactly right.
    let reading = store.last_book();
    let place = reading.and_then(|b| store.bookmark(b)).unwrap_or(0);
    let mut due_sentences: HashSet<i64> = HashSet::new();
    if !due.is_empty() {
        let marks = vec!["?"; due.len()].join(",");
        let sql = format!("SELECT DISTINCT sentence_id FROM tokens WHERE lemma IN ({marks})");
        if let Ok(mut st) = store.corpus.prepare(&sql) {
            if let Ok(rows) = st.query_map(rusqlite::params_from_iter(due.iter()), |r| r.get::<_, i64>(0)) {
                due_sentences.extend(rows.flatten());
            }
        }
    }

    let weights: Vec<f64> = cands
        .iter()
        .map(|c| {
            let mut w = 1.0;
            let mut untested = 0;
            for s in &c.skills {
                if focus.contains(s) {
                    w += 3.0;
                }
                w += match learner::status_now(states.get(s)) {
                    Status::Weak => 1.5,
                    Status::Rusty => 1.2,
                    Status::Shaky => 0.7,
                    Status::Untested => {
                        // New to the learner, unless their starting level takes it as read.
                        if !crate::skills::skill(s).is_some_and(|k| learner::assumed_grammar(ability, k.weight)) {
                            untested += 1;
                        }
                        0.3
                    }
                    Status::Strong => 0.0,
                };
            }
            w *= grammar_factor(untested);
            let has_due = due_sentences.contains(&c.id);
            if has_due {
                w += 2.5;
            }
            let z = (c.difficulty - target) / 10.0;
            w *= (-0.5 * z * z).exp().max(0.05);
            // A word due for review is by definition unknown, so it does not count against the sentence.
            w *= vocab_factor(c.unknown.saturating_sub(has_due as usize));
            if c.skills.iter().any(|s| avoid.contains(s)) {
                w *= 0.02;
            }
            if Some(c.book_id) == reading {
                w *= if c.id <= place { 4.5 } else { 3.0 };
            }
            w
        })
        .collect();
    // Draw by weight, passing over what is not a whole thought. If nothing whole turns up,
    // the first one drawn is better than nothing.
    let mut weights = weights;
    let mut first = None;
    for _ in 0..STANDS_TRIES {
        let total: f64 = weights.iter().sum();
        if total <= 0.0 {
            break;
        }
        let mut roll = rand::thread_rng().gen::<f64>() * total;
        let mut at = cands.len() - 1;
        for (i, w) in weights.iter().enumerate() {
            roll -= w;
            if roll <= 0.0 {
                at = i;
                break;
            }
        }
        if stands(store, cands[at].id) {
            return Some(cands[at].id);
        }
        first.get_or_insert(cands[at].id);
        weights[at] = 0.0;
    }
    first.or_else(|| cands.last().map(|c| c.id))
}

/// Spread `n` picks across a difficulty-sorted list so a drill climbs from easy to hard.
/// Sentences the learner can otherwise read (near their level, few unknown words) are preferred,
/// so that the drilled feature is the only hard thing in the sentence.
fn climb(store: &Store, mut cands: Vec<Cand>, n: usize) -> Vec<i64> {
    let ability = store.ability().unwrap_or(learner::START_LEVEL);
    count_unknown(store, &mut cands);
    cands.sort_by(|a, b| a.difficulty.partial_cmp(&b.difficulty).unwrap());
    let tiers: [Box<dyn Fn(&Cand) -> bool>; 3] = [
        Box::new(move |c: &Cand| c.difficulty <= ability + 12.0 && c.unknown <= 1),
        Box::new(move |c: &Cand| c.difficulty <= ability + 20.0 && c.unknown <= 2),
        Box::new(|_c: &Cand| true),
    ];
    let mut pool: Vec<&Cand> = Vec::new();
    for tier in tiers.iter() {
        pool = cands.iter().filter(|c| tier(c)).collect();
        if pool.len() >= n {
            break;
        }
    }
    if pool.len() <= n {
        return pool.iter().map(|c| c.id).collect();
    }
    let mut rng = rand::thread_rng();
    let step = pool.len() as f64 / n as f64;
    (0..n)
        .map(|i| {
            let lo = (i as f64 * step) as usize;
            let hi = (((i + 1) as f64 * step) as usize).min(pool.len()).max(lo + 1);
            // From this step of the climb, a sentence that is a whole thought where there is one.
            let mut pick = pool[rng.gen_range(lo..hi)].id;
            for _ in 0..STANDS_TRIES.min(hi - lo) {
                if stands(store, pick) {
                    break;
                }
                pick = pool[rng.gen_range(lo..hi)].id;
            }
            pick
        })
        .collect()
}

fn safe_id(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '_').collect()
}

/// Sentences exercising one skill, easiest first.
pub fn drill_skill(store: &Store, skill: &str, n: usize) -> Vec<i64> {
    let scope = store.scope().sql();
    let cond = format!("{scope} AND s.id IN (SELECT sentence_id FROM sentence_skills WHERE skill='{}')", safe_id(skill));
    climb(store, candidates(store, &cond, 0.0, 100.0, 4000), n)
}

/// A mixed drill of two confusable skills: half the sentences have one and not the other,
/// half the reverse, shuffled so each sentence has to be told apart.
pub fn drill_contrast(store: &Store, c: &Contrast, n: usize) -> Vec<i64> {
    let scope = store.scope().sql();
    let side = |has: &str, lacks: &str, k: usize| {
        let cond = format!(
            "{scope} AND s.id IN (SELECT sentence_id FROM sentence_skills WHERE skill='{}')
             AND s.id NOT IN (SELECT sentence_id FROM sentence_skills WHERE skill='{}')",
            safe_id(has),
            safe_id(lacks)
        );
        climb(store, candidates(store, &cond, 0.0, 100.0, 4000), k)
    };
    let half = n / 2;
    let mut ids = side(c.a, c.b, n - half);
    ids.extend(side(c.b, c.a, half));
    ids.shuffle(&mut rand::thread_rng());
    ids
}

/// Sentences containing one lemma, easiest first.
pub fn drill_lemma(store: &Store, lemma: &str, n: usize) -> Vec<i64> {
    let scope = store.scope().sql();
    let safe: String = lemma.chars().filter(|c| c.is_alphabetic()).collect();
    if safe.is_empty() {
        return Vec::new();
    }
    let cond = format!("{scope} AND s.id IN (SELECT sentence_id FROM tokens WHERE lemma='{safe}' COLLATE NOCASE OR form='{safe}' COLLATE NOCASE)");
    climb(store, candidates(store, &cond, 0.0, 100.0, 4000), n)
}

/// Consecutive sentences from one book, starting after the bookmark.
pub fn read_through(store: &Store, book_id: i64, n: usize) -> Vec<i64> {
    let after = store.bookmark(book_id).unwrap_or(0);
    let mut out = Vec::new();
    if let Ok(mut st) = store.corpus.prepare("SELECT id FROM sentences WHERE book_id=?1 AND id > ?2 ORDER BY id LIMIT ?3") {
        if let Ok(rows) = st.query_map(params![book_id, after, n as i64], |r| r.get::<_, i64>(0)) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// A readable sentence containing a word that is due for review: within reach of the learner,
/// with as few other unknown words as possible, and not one seen lately.
pub fn sentence_for_lemma(store: &Store, lemma: &str, exclude: &[i64]) -> Option<i64> {
    let ability = store.ability().unwrap_or(learner::START_LEVEL);
    let scope = store.scope().sql();
    let recent = not_recent(store);
    let safe = lemma.replace('\'', "''");
    let with = format!("s.id IN (SELECT sentence_id FROM tokens WHERE lemma='{safe}')");
    // Prefer the chosen sources and fresh sentences; fall back to anywhere in the corpus.
    for cond in [format!("{scope} AND {recent} AND {with}"), format!("{recent} AND {with}"), with.clone()] {
        let mut cands = candidates(store, &cond, 0.0, 100.0, 120);
        cands.retain(|c| !exclude.contains(&c.id));
        if cands.is_empty() {
            continue;
        }
        count_unknown(store, &mut cands);
        // The due word itself is unknown by definition, so it is not held against the sentence.
        let cost = |c: &Cand| c.unknown.saturating_sub(1) as f64 * 25.0 + (c.difficulty - (ability - 5.0)).max(0.0);
        cands.sort_by(|a, b| cost(a).partial_cmp(&cost(b)).unwrap());
        // Of the best few, one that is a whole thought where there is one.
        let whole: Vec<i64> = cands.iter().take(STANDS_TRIES).filter(|c| stands(store, c.id)).take(4).map(|c| c.id).collect();
        if !whole.is_empty() {
            return Some(whole[rand::thread_rng().gen_range(0..whole.len())]);
        }
        let top = cands.len().min(4);
        return Some(cands[rand::thread_rng().gen_range(0..top)].id);
    }
    None
}

/// What a review session covers: sentences that are due, then one sentence for each word
/// that is due and not already in one of them.
pub fn reviews(store: &Store, n: usize) -> Vec<(Source, i64)> {
    let mut due = store.reviews_due();
    due.shuffle(&mut rand::thread_rng());
    due.truncate(n);
    let mut ids: Vec<i64> = due.iter().filter(|d| d.0 == Source::Vulgate).map(|d| d.1).collect();
    let mut covered: std::collections::HashSet<String> = store.sentence_lemmas(&ids).into_values().flatten().collect();
    for lemma in store.lemmas_due() {
        if due.len() >= n {
            break;
        }
        if covered.contains(&lemma) {
            continue;
        }
        if let Some(id) = sentence_for_lemma(store, &lemma, &ids) {
            covered.extend(store.sentence_lemmas(&[id]).into_values().flatten());
            ids.push(id);
            due.push((Source::Vulgate, id));
        }
    }
    due
}

/// How many items a review session would hold right now.
pub fn reviews_waiting(store: &Store) -> usize {
    let (n_sentences, n_words) = store.due_counts();
    // Beyond what the lists hold, the exact overlap no longer matters: report the totals.
    if n_sentences > 50 || n_words > 40 {
        return n_sentences + n_words;
    }
    let sentences = store.reviews_due();
    let ids: Vec<i64> = sentences.iter().filter(|d| d.0 == Source::Vulgate).map(|d| d.1).collect();
    let covered: std::collections::HashSet<String> = store.sentence_lemmas(&ids).into_values().flatten().collect();
    sentences.len() + store.lemmas_due().iter().filter(|l| !covered.contains(*l)).count()
}

/// A short sentence of about a given difficulty, for the placement check.
pub fn near(store: &Store, difficulty: f64, exclude: &[i64]) -> Option<i64> {
    let mut span = 4.0;
    while span <= 40.0 {
        let mut cands = candidates(store, "s.n_tokens BETWEEN 4 AND 14 AND s.reference != ''", difficulty - span, difficulty + span, 60);
        cands.retain(|c| !exclude.contains(&c.id));
        if let Some(c) = cands.choose(&mut rand::thread_rng()) {
            return Some(c.id);
        }
        span *= 2.0;
    }
    None
}

/// Sentences to put into Latin. Each is short, within the learner's reach, and the only
/// sentence of its verse, so that the English reference says what the Latin says and no more.
pub fn to_write(store: &Store, n: usize) -> Vec<i64> {
    let ability = store.ability().unwrap_or(learner::START_LEVEL);
    let scope = store.scope().sql();
    let recent = not_recent(store);
    let alone = "s.verse_start = s.verse_end AND NOT EXISTS (SELECT 1 FROM sentences o WHERE o.book_id = s.book_id AND o.chapter = s.chapter AND o.id != s.id
                 AND o.verse_start <= s.verse_end AND o.verse_end >= s.verse_start)";
    let short = "s.n_tokens BETWEEN 3 AND 9 AND s.reference != ''";
    // The English must be about as long as the Latin: a longer verse has words that were
    // left out of the corpus, and would ask for Latin that is not there to compare with.
    // A colon in the English marks speech being introduced or a second clause, and in a
    // verse with one sentence that part is usually what was left out ("Because they said: ...").
    let fits = "length(s.reference) - length(replace(s.reference, ' ', '')) + 1 <= s.n_tokens * 2 + 3 AND s.reference NOT LIKE '%:%'";
    let mut out: Vec<i64> = Vec::new();
    for cond in [format!("{scope} AND {recent} AND {short} AND {alone} AND {fits}"), format!("{short} AND {alone} AND {fits}")] {
        // Easiest first: writing Latin is much harder than reading it.
        let mut cands = candidates(store, &cond, 0.0, (ability + 4.0).max(20.0), 400);
        cands.retain(|c| !out.contains(&c.id));
        count_unknown(store, &mut cands);
        cands.retain(|c| c.unknown <= 1);
        cands.shuffle(&mut rand::thread_rng());
        out.extend(cands.iter().map(|c| c.id).take(n - out.len()));
        if out.len() >= n {
            break;
        }
    }
    let order: HashMap<i64, f64> = out.iter().filter_map(|id| store.corpus.query_row("SELECT difficulty FROM sentences WHERE id=?1", params![id], |r| r.get(0)).ok().map(|d| (*id, d))).collect();
    out.sort_by(|a, b| order.get(a).partial_cmp(&order.get(b)).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The sentences of a passage read before, for reading again.
pub fn passage_range(store: &Store, book_id: i64, first: i64, last: i64) -> Vec<i64> {
    let mut out = Vec::new();
    if let Ok(mut st) = store.corpus.prepare("SELECT id FROM sentences WHERE book_id=?1 AND id BETWEEN ?2 AND ?3 ORDER BY id") {
        if let Ok(rows) = st.query_map(params![book_id, first, last], |r| r.get::<_, i64>(0)) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// The easiest sentence showing a skill, used as the worked example on a drill card.
pub fn example_for(store: &Store, skill: &str) -> Option<i64> {
    store
        .corpus
        .query_row(
            "SELECT s.id FROM sentences s JOIN sentence_skills k ON k.sentence_id = s.id
             WHERE k.skill = ?1 AND s.n_tokens BETWEEN 4 AND 12 AND s.reference != '' ORDER BY s.difficulty LIMIT 1",
            params![skill],
            |r| r.get(0),
        )
        .ok()
}
