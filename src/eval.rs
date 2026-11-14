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
}

pub fn run(path: &str) -> Result<()> {
    let cfg = Config::load();
    let ai = Ai::from_config(&cfg).ok_or_else(|| anyhow!("Set ANTHROPIC_API_KEY (or api_key in the config file) to run the grader check."))?;
    let store = Store::open()?;
    let cases: Vec<Case> = serde_json::from_str(&std::fs::read_to_string(path).with_context(|| format!("reading {path}"))?)?;
    let mut passed = 0;
    for c in &cases {
        let id: i64 = store
            .db
            .query_row("SELECT id FROM c.sentences WHERE text = ?1 LIMIT 1", rusqlite::params![c.latin], |r| r.get(0))
            .with_context(|| format!("case '{}': sentence not found in corpus", c.name))?;
        let ex = store.load(Source::Vulgate, id)?;
        let g = ai.grade(&ex, &c.answer, &[])?;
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
