//! Regression check for the grader: translations with known, planted errors.
//!
//! Each case names a corpus sentence by citation and text, a learner translation, the score
//! band the grade must fall in, and optionally skills that must come back wrong or correct.

use crate::ai::Ai;
use crate::config::Config;
use crate::store::{Source, Store};
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    name: String,
    /// Exact sentence text as stored in the corpus.
    latin: String,
    answer: String,
    min: i64,
    max: i64,
    #[serde(default)]
    must_fail: Vec<String>,
    #[serde(default)]
    must_pass: Vec<String>,
    /// Whether the grader should suspect the answer was recalled, not read.
    #[serde(default)]
    expect_memory: Option<bool>,
}

/// Run a job over items on a few threads, keeping the results in order.
fn parallel<T: Sync, R: Send>(items: &[T], threads: usize, job: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<(usize, R)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if i >= items.len() {
                    break;
                }
                let r = job(&items[i]);
                out.lock().unwrap().push((i, r));
            });
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

pub fn run(path: &str) -> Result<()> {
    let cfg = Config::load();
    let ai = Ai::from_config(&cfg).ok_or_else(|| anyhow!("Set ANTHROPIC_API_KEY (or api_key in the config file) to run the grader check."))?;
    let store = Store::open()?;
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?)?;
    let mut exercises = Vec::new();
    for c in &cases {
        let id: i64 = store
            .corpus
            .query_row("SELECT id FROM sentences WHERE text = ?1 LIMIT 1", rusqlite::params![c.latin], |r| r.get(0))
            .with_context(|| format!("case '{}': sentence not found in corpus", c.name))?;
        exercises.push(store.load(Source::Vulgate, id)?);
    }
    let work: Vec<(&Case, &crate::store::Exercise)> = cases.iter().zip(&exercises).collect();
    let grades = parallel(&work, 4, |(c, ex)| ai.grade(ex, &c.answer, &[]));
    let mut passed = 0;
    for (c, g) in cases.iter().zip(grades) {
        let g = match g {
            Ok(g) => g,
            Err(e) => {
                println!("ERROR {} : {e}", c.name);
                continue;
            }
        };
        let result = |skill: &str| g.skill_results.iter().find(|r| r.skill == skill).map(|r| r.result.as_str()).unwrap_or("absent");
        let mut problems: Vec<String> = Vec::new();
        if g.score < c.min || g.score > c.max {
            problems.push(format!("score {} outside {}-{}", g.score, c.min, c.max));
        }
        for s in &c.must_fail {
            if !matches!(result(s), "wrong" | "partial") {
                problems.push(format!("{s} should be wrong, was {}", result(s)));
            }
        }
        for s in &c.must_pass {
            if result(s) != "correct" {
                problems.push(format!("{s} should be correct, was {}", result(s)));
            }
        }
        if let Some(want) = c.expect_memory {
            if g.from_memory_suspected != want {
                problems.push(format!("from_memory_suspected should be {want}"));
            }
        }
        if problems.is_empty() {
            passed += 1;
            println!("PASS  {} (score {})", c.name, g.score);
        } else {
            println!("FAIL  {} : {}", c.name, problems.join("; "));
            println!("      feedback: {}", g.feedback);
        }
    }
    println!("\n{passed} of {} cases passed with {}", cases.len(), ai.model);
    if passed < cases.len() {
        std::process::exit(1);
    }
    Ok(())
}

/// Audit the skill-tagging rules: a random sample of sentences is judged independently by the
/// model against written criteria, and the two sets of tags are compared skill by skill.
/// Disagreements are written to a report for a person to read; the model is a second opinion,
/// not the truth.
pub fn check_tags(n: usize, report: &str) -> Result<()> {
    use std::collections::BTreeMap;
    use std::io::Write;
    let cfg = Config::load();
    let ai = Ai::from_config(&cfg).ok_or_else(|| anyhow!("Set ANTHROPIC_API_KEY (or api_key in the config file) to audit the tags."))?;
    let store = Store::open()?;
    let mut ids: Vec<i64> = Vec::new();
    {
        let mut st = store.corpus.prepare("SELECT id FROM sentences WHERE n_tokens BETWEEN 4 AND 30 ORDER BY random() LIMIT ?1")?;
        ids.extend(st.query_map(rusqlite::params![n as i64], |r| r.get::<_, i64>(0))?.flatten());
    }
    let sents: Vec<crate::store::Exercise> = ids.iter().filter_map(|i| store.load(Source::Vulgate, *i).ok()).collect();
    let batches: Vec<&[crate::store::Exercise]> = sents.chunks(8).collect();
    eprintln!("Auditing {} sentences in {} requests…", sents.len(), batches.len());
    let judged = parallel(&batches, 4, |b| ai.judge_tags(b));

    // Per skill: (both, rules only, model only).
    let mut tally: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    let mut notes: Vec<String> = Vec::new();
    let mut audited = 0;
    for (batch, res) in batches.iter().zip(judged) {
        let res = match res {
            Ok(r) => r,
            Err(e) => {
                eprintln!("  a request failed and its sentences were left out: {e}");
                continue;
            }
        };
        for (ex, model) in batch.iter().zip(res) {
            audited += 1;
            let mut all: Vec<&String> = ex.skills.iter().chain(model.iter()).collect();
            all.sort();
            all.dedup();
            for k in all {
                let (r, m) = (ex.skills.contains(k), model.contains(k));
                let t = tally.entry(k.clone()).or_default();
                match (r, m) {
                    (true, true) => t.0 += 1,
                    (true, false) => {
                        t.1 += 1;
                        notes.push(format!("{k}\trules only\t{}\t{}", ex.citation, ex.text));
                    }
                    (false, true) => {
                        t.2 += 1;
                        notes.push(format!("{k}\tmodel only\t{}\t{}", ex.citation, ex.text));
                    }
                    _ => {}
                }
            }
        }
    }
    println!("{:<24}{:>7}{:>12}{:>12}{:>11}", "skill", "agree", "rules only", "model only", "agreement");
    let (mut a, mut d) = (0, 0);
    for (k, (both, r, m)) in &tally {
        let total = both + r + m;
        println!("{k:<24}{both:>7}{r:>12}{m:>12}{:>10.0}%", 100.0 * *both as f64 / total.max(1) as f64);
        a += both;
        d += r + m;
    }
    println!("\n{audited} sentences audited with {}: {a} tags agreed, {d} disagreed ({:.1}% agreement).", ai.model, 100.0 * a as f64 / (a + d).max(1) as f64);
    notes.sort();
    let mut f = std::fs::File::create(report).with_context(|| format!("writing {report}"))?;
    writeln!(f, "skill\twho tagged it\tcitation\ttext")?;
    for line in &notes {
        writeln!(f, "{line}")?;
    }
    println!("Disagreements written to {report}.");
    Ok(())
}
