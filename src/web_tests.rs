//! Tests of the web service: the tutor's state machine, the HTTP API and sign-in.
//!
//! They run against the real corpus and are skipped when it has not been built. The engine
//! tests use an in-memory SQLite database by default; set `TEST_DATABASE_URL` to a Postgres
//! server to run the same tests there (the schema in `supabase/migrations` is applied first).

use crate::ai::{Grade, GradeError, PQuestion, PResult, SkillResult};
use crate::db::{self, Db, Sqlite};
use crate::engine::{Action, Done, Engine, Job, State};
use crate::learner::{self, Rating, Sched};
use crate::paths::{self, DAY};
use crate::select;
use crate::server::{self, App, Auth, Backend, Supabase};
use crate::store::{ScopeItem, Source, Store, LOCAL_USER};
use crate::vals;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tower::ServiceExt;

fn corpus() -> Option<PathBuf> {
    let p = paths::corpus_db();
    if !p.exists() {
        // Skipping quietly would let every test here "pass" without running.
        if std::env::var("LINGUA_SKIP_CORPUS_TESTS").is_ok() {
            eprintln!("corpus not built; skipping (LINGUA_SKIP_CORPUS_TESTS is set)");
            return None;
        }
        panic!("No corpus at {}. Run `cargo run -- build-corpus` first, or set LINGUA_SKIP_CORPUS_TESTS=1 to skip these tests.", p.display());
    }
    Some(p)
}

fn pg_pool() -> Option<&'static db::PgPool> {
    static POOL: OnceLock<Option<db::PgPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let url = std::env::var("TEST_DATABASE_URL").ok()?;
        let pool = db::pg_pool(&url, None, true, 8).expect("TEST_DATABASE_URL is set but cannot be reached");
        let pg = db::Pg::new(&pool).unwrap();
        // Plain Postgres has no Supabase `auth` schema, so the parts the migration refers to are stubbed.
        pg.batch(
            "create schema if not exists auth;
             create table if not exists auth.users (id uuid primary key);
             create or replace function auth.uid() returns uuid language sql stable as $$ select nullif(current_setting('request.jwt.claim.sub', true), '')::uuid $$;
             do $$ begin create role authenticated; exception when duplicate_object then null; end $$;",
        )
        .unwrap();
        pg.batch(include_str!("../supabase/migrations/20261119000000_lingua.sql")).expect("the migration applies");
        pg.batch(include_str!("../supabase/migrations/20261120000000_tutor_log.sql")).expect("the tutor log migration applies");
        pg.batch(include_str!("../supabase/migrations/20261121000000_question_cache.sql")).expect("the question cache migration applies");
        Some(pool)
    })
    .as_ref()
}

/// A store for a brand-new learner, on Postgres when `TEST_DATABASE_URL` is set.
fn store() -> Option<Store> {
    let corpus = corpus()?;
    Some(match pg_pool() {
        Some(pool) => {
            let user = uuid::Uuid::new_v4().to_string();
            let pg = db::Pg::new(pool).unwrap();
            pg.exec("INSERT INTO auth.users(id) VALUES(?1)", &[db::Val::User(user.clone())]).unwrap();
            let mut s = Store::with_db(&corpus, Box::new(pg), &user).unwrap();
            // Every test shares this database: each keeps its own questions.
            s.cache_scope = format!("{user}:");
            s
        }
        None => Store::with_db(&corpus, Box::new(Sqlite::open(Path::new(":memory:")).unwrap()), LOCAL_USER).unwrap(),
    })
}

/// A learner who has been placed, with a fixed chance of follow-up questions.
fn placed(probe_rate: f64) -> Option<(Store, f64)> {
    let s = store()?;
    s.set_ability(20.0).unwrap();
    Some((s, probe_rate))
}

/// One request, as the server does it: load, act, save, and return the view.
fn act(store: &Store, rate: f64, a: Action) -> (Option<Job>, Value) {
    let mut e = Engine::new(store, false);
    e.probe_rate = rate;
    e.explain_new = false;
    let mut st = State::load(store);
    let job = e.act(&mut st, a).unwrap();
    st.save(store).unwrap();
    (job, e.view(&st))
}

fn act_ai(store: &Store, rate: f64, a: Action) -> (Option<Job>, Value) {
    let mut e = Engine::new(store, true);
    e.probe_rate = rate;
    e.explain_new = false;
    let mut st = State::load(store);
    let job = e.act(&mut st, a).unwrap();
    st.save(store).unwrap();
    (job, e.view(&st))
}

fn complete(store: &Store, rate: f64, d: Done) -> Value {
    let mut e = Engine::new(store, true);
    e.probe_rate = rate;
    e.explain_new = false;
    let mut st = State::load(store);
    e.complete(&mut st, d);
    st.save(store).unwrap();
    e.view(&st)
}

/// Answer the sentence on screen and have it graded as the tutor would: 1 is lost, 2 partly,
/// 3 mostly and 4 fully. `missed` are words the tutor says were not known.
fn answered(store: &Store, rate: f64, rating: usize, missed: Vec<usize>) -> (Option<Job>, Value) {
    let (job, _) = act_ai(store, rate, Action::Answer { text: "an answer".into() });
    let seq = match job {
        Some(Job::Grade { seq, .. }) | Some(Job::GradeLatin { seq, .. }) => seq,
        _ => panic!("the answer was not sent to be graded"),
    };
    let ex = State::load(store).session.unwrap().ex.unwrap();
    let score = [10, 45, 75, 100][rating - 1];
    let mut g = grade(score, &ex.skills, false);
    for r in g.skill_results.iter_mut() {
        r.result = if score >= 70 { "correct" } else if score >= 40 { "partial" } else { "wrong" }.into();
    }
    g.missed_lemmas = missed.iter().map(|i| ex.words[*i].lemma.clone()).collect();
    (None, complete(store, rate, Done::Graded { seq, res: Ok(g) }))
}

/// The dictionary form of a word of the sentence on screen, which the view keeps back.
fn lemma_at(store: &Store, i: usize) -> String {
    State::load(store).session.unwrap().ex.unwrap().words[i].lemma.clone()
}

/// True when no two sentences of the passage on screen show the same English.
fn english_once(v: &Value) -> bool {
    let shown: Vec<&str> = v["passage"]["sentences"].as_array().unwrap().iter().filter_map(|x| x["reference"].as_str()).collect();
    !shown.is_empty() && shown.windows(2).all(|w| w[0] != w[1])
}

fn phase(v: &Value) -> &str {
    v["session"]["phase"].as_str().unwrap_or("none")
}

fn grade(score: i64, skills: &[String], with_error: bool) -> Grade {
    Grade {
        score,
        verdict: if score >= 80 { "correct" } else { "major_errors" }.into(),
        skill_results: skills.iter().map(|s| SkillResult { skill: s.clone(), result: if score >= 80 { "correct" } else { "wrong" }.into() }).collect(),
        errors: if with_error {
            vec![GradeError { token_indices: vec![0], latin: "x".into(), learner_wrote: "y".into(), should_be: "the right words".into(), explanation: "because".into(), kind: "case".into() }]
        } else {
            vec![]
        },
        missed_lemmas: vec![],
        feedback: "Feedback.".into(),
        good_translation: "A good translation of it".into(),
        from_memory_suspected: false,
    }
}

// ---------------------------------------------------------------- the tutor

#[test]
fn a_new_learner_starts_at_the_bottom_and_is_given_a_plan() {
    let Some(s) = store() else { return };
    let e = Engine::new(&s, false);
    assert!(s.ability().is_none());
    let t = e.today(&State::default());
    // Nobody is made to choose: the plan is there at once, at the bottom. A starting point
    // is offered beside it, once, for those who have Latin already.
    assert!(t.get("needs_placement").is_none(), "placement is never required");
    assert_eq!(t["welcome"], true);
    assert_eq!(t["placements"].as_array().unwrap().len(), crate::engine::PLACEMENTS.len());
    assert!(!t["plan"].as_array().unwrap().is_empty());
    assert_eq!(s.ability(), Some(learner::START_LEVEL));
    assert_eq!((t["cefr"]["band"].clone(), t["cefr"]["provisional"].clone()), (json!("Gradus II"), json!(true)));
    // The first sentences are among the very easiest in the corpus.
    let (_, v) = act(&s, 0.0, Action::Practise);
    assert!(v["session"]["exercise"]["difficulty"].as_f64().unwrap() < 20.0);
    assert!(v["session"]["exercise"]["words"].as_array().unwrap().len() <= 8);
    act(&s, 0.0, Action::Close);
    // A level can only be set to one of the fixed starting points, never an arbitrary number.
    e.set_settings(&json!({"level": 99.0})).unwrap();
    assert_eq!(s.ability(), Some(learner::START_LEVEL));
    assert_eq!(e.today(&State::default())["welcome"], true, "a refused level changes nothing");
    e.set_settings(&json!({"level": 20.0})).unwrap();
    assert_eq!(e.today(&State::default())["welcome"], false, "a starting point was chosen, so the offer is not made again");
    // Starting again returns to the bottom, closes what was in progress, and keeps the history.
    act(&s, 0.0, Action::Practise);
    answered(&s, 0.0, 4, vec![]);
    let mut st = State::load(&s);
    Engine::new(&s, false).restart_level(&mut st).unwrap();
    assert_eq!(s.ability(), Some(learner::START_LEVEL));
    assert!(st.session.is_none() && st.notice.as_deref().unwrap().contains("start of Gradus II"));
    assert_eq!(s.counted_attempts(), 1);
    e.set_settings(&json!({"level": 20.0})).unwrap();
    let t = Engine::new(&s, false).today(&State::default());
    let plan = t["plan"].as_array().unwrap();
    assert_eq!(plan[0]["kind"], "read", "reading is the first and main step");
    assert!(plan[0]["title"].as_str().unwrap().starts_with("Read 2 passages in John"), "{}", plan[0]["title"]);
    assert!(plan.iter().any(|st| st["kind"] == "practise" && st["title"] == "Translate 5 sentences"));
    assert_eq!(t["streak"], 1, "the one sentence done above counts for today");
    assert_eq!(t["all_done"], false);
}

#[test]
fn answers_stay_hidden_until_the_learner_has_committed() {
    let Some((s, r)) = placed(0.0) else { return };
    let (_, v) = act(&s, r, Action::Practise);
    assert_eq!(phase(&v), "answering");
    let ex = &v["session"]["exercise"];
    assert!(ex["reference"].is_null(), "no translation before an answer");
    assert!(ex["skills"].is_null());
    for w in ex["words"].as_array().unwrap() {
        // Every word is closed, a new one too, until it is asked for.
        assert!(w["parse"].is_null() && w["gloss"].is_null() && w["lemma"].is_null());
    }
    // Looking a word up shows that word only.
    let (_, v) = act(&s, r, Action::Gloss { word: 0 });
    let words = v["session"]["exercise"]["words"].as_array().unwrap();
    assert!(words[0]["gloss"].is_string() && words[0]["parse"].is_string(), "the meaning and the form come together");
    assert!(words.iter().skip(1).all(|w| w["gloss"].is_null()));
    let (_, v) = act(&s, r, Action::Parse { word: 1 });
    assert!(v["session"]["exercise"]["words"][1]["parse"].is_string());
    // Without the model an answer cannot be checked: the learner is told, and nothing is shown.
    let (job, v) = act(&s, r, Action::Answer { text: "something".into() });
    assert!(job.is_none());
    assert_eq!(phase(&v), "answering");
    assert!(v["notice"].as_str().unwrap().contains("model"));
    assert!(v["session"]["exercise"]["reference"].is_null());
    // Once the tutor has checked it, everything is.
    let (_, v) = answered(&s, r, 3, vec![]);
    assert_eq!(phase(&v), "feedback");
    assert!(v["session"]["exercise"]["reference"].is_string());
    assert!(v["session"]["exercise"]["words"].as_array().unwrap().iter().all(|w| w["parse"].is_string()));
}

#[test]
fn a_session_runs_to_its_summary_and_counts_for_today() {
    let Some((s, r)) = placed(0.0) else { return };
    Engine::new(&s, false).set_settings(&json!({"practice_goal": 3})).unwrap();
    let (_, mut v) = act(&s, r, Action::Practise);
    assert_eq!(v["session"]["target"], 3);
    for i in 0..3 {
        assert_eq!(phase(&v), "answering", "sentence {i}");
        // Reading and rating oneself is for the placement check only.
        let (_, v2) = act(&s, r, Action::Reveal);
        assert_eq!(phase(&v2), "answering");
        let (_, v3) = answered(&s, r, 4, vec![]);
        assert_eq!(phase(&v3), "feedback");
        assert!(v3["session"]["applied"]["after"].as_f64().unwrap() >= v3["session"]["applied"]["before"].as_f64().unwrap());
        v = act(&s, r, Action::Next).1;
    }
    assert_eq!(phase(&v), "summary");
    let sum = &v["session"]["summary"];
    assert_eq!(sum["scores"].as_array().unwrap().len(), 3);
    assert!(sum["level"].as_f64().unwrap() > sum["start_level"].as_f64().unwrap());
    assert_eq!(sum["next"]["kind"], "read", "practice is done, so reading is next");
    let t = Engine::new(&s, false).today(&State::load(&s));
    assert_eq!(t["today_count"], 3);
    assert_eq!(t["streak"], 1);
    assert_eq!(t["steps_done"], 1);
    assert!(t["plan"].as_array().unwrap().iter().any(|st| st["kind"] == "practise" && st["done"] == true));
    assert!(t["active"].is_null(), "a finished session is not offered to resume");
    // Leaving the summary clears the session.
    let (_, v) = act(&s, r, Action::Close);
    assert!(v["session"].is_null());
}

#[test]
fn looked_up_tapped_and_unsure_words_are_all_stored_for_review() {
    let Some((s, r)) = placed(0.0) else { return };
    let (_, v) = act(&s, r, Action::Practise);
    let n = v["session"]["exercise"]["words"].as_array().unwrap().len();
    assert!(n >= 3);
    act(&s, r, Action::Gloss { word: 0 });
    let (_, v) = act(&s, r, Action::Unsure { word: 1 });
    assert_eq!(v["session"]["exercise"]["words"][1]["unsure"], true);
    // Marking a word unsure does not reveal it.
    assert!(v["session"]["exercise"]["words"][1]["gloss"].is_null());
    let lemma = |i: usize| lemma_at(&s, i);
    let (a, b, c) = (lemma(0), lemma(1), lemma(n - 1));
    // A word never met before is free to look up; any other costs a little.
    let free = State::load(&s).session.unwrap().free.contains(&a);
    answered(&s, r, 3, vec![n - 1]);
    let tracked: Vec<String> = s.tracked_words().into_iter().map(|w| w.lemma).collect();
    for l in [&a, &b, &c] {
        assert!(tracked.contains(l) || s.rare(l), "{l} should be stored");
    }
    let known = s.known_lemmas();
    assert!(!known.contains(&a) && !known.contains(&b) && !known.contains(&c), "stored words are not known");
    // One lookup costs a little; the unsure mark and the tapped word cost nothing.
    let score = s.attempts_since(0)[0].2;
    assert!((score - if free { 0.75 } else { 0.70 }).abs() < 1e-6, "0.75, less one hint unless the word was new: got {score}");
    // The Words page lists them, due tomorrow.
    let w = Engine::new(&s, false).words();
    assert_eq!(w["due"], 0);
    assert!(w["words"].as_array().unwrap().iter().all(|x| x["due"].as_i64().unwrap() > paths::now()));
    // Marking one known takes it out of the schedule.
    s.mark_known(&a).unwrap();
    assert!(!s.tracked_words().iter().any(|w| w.lemma == a));
    assert!(s.known_lemmas().contains(&a));
}

#[test]
fn a_due_word_is_guaranteed_a_sentence_in_review_and_moves_out_when_read() {
    let Some((s, r)) = placed(0.0) else { return };
    let lemma: String = s.corpus.query_row("SELECT lemma FROM lemmas WHERE rank = 700", [], |r| r.get(0)).unwrap();
    learner::lapse_lemma(&s, &lemma).unwrap();
    assert_eq!(select::reviews_waiting(&s), 0, "not due until tomorrow");
    s.ux("UPDATE lemma_state SET due = ?2, last_ts = ?3 WHERE user_id=?1", vals![paths::now() - 60, paths::now() - DAY]).unwrap();
    assert_eq!(select::reviews_waiting(&s), 1);
    let t = Engine::new(&s, false).today(&State::default());
    assert!(t["plan"].as_array().unwrap().iter().any(|st| st["kind"] == "review" && st["done"] == false));
    assert_eq!(t["due"], 1);

    let (_, v) = act(&s, r, Action::Review);
    assert_eq!(v["session"]["mode"], "review");
    assert_eq!(v["session"]["target"], 1);
    let lemmas: Vec<String> = State::load(&s).session.unwrap().ex.unwrap().words.into_iter().map(|w| w.lemma).collect();
    assert!(lemmas.contains(&lemma), "the review sentence contains the due word");
    answered(&s, r, 4, vec![]);
    let w = s.tracked_words().into_iter().find(|w| w.lemma == lemma).unwrap();
    assert!(w.due > paths::now() + DAY, "read correctly, so the next review is further off");
    assert_eq!(select::reviews_waiting(&s), 0);
}

#[test]
fn review_intervals_grow_with_success_and_reset_on_a_miss() {
    let now = 1_700_000_000;
    let first = learner::schedule(None, Rating::Again, now);
    assert_eq!(first.ivl, 1, "a new item that was missed returns tomorrow");
    let mut s: Sched = first;
    let mut last = 0;
    let mut t = now;
    for _ in 0..5 {
        t = s.due;
        s = learner::schedule(Some(&s), Rating::Good, t);
        assert!(s.ivl > last, "each success lengthens the interval: {} then {}", last, s.ivl);
        last = s.ivl;
    }
    assert!(last >= 14, "five successes reach weeks, got {last} days");
    let easy = learner::schedule(Some(&first), Rating::Easy, first.due);
    let good = learner::schedule(Some(&first), Rating::Good, first.due);
    assert!(easy.ivl >= good.ivl);
    let lapsed = learner::schedule(Some(&s), Rating::Again, t + s.ivl * DAY);
    assert!(lapsed.ivl < last / 2, "a miss brings it back soon: {}", lapsed.ivl);
    assert_eq!(lapsed.lapses, s.lapses + 1);
    assert_eq!(learner::rating_for(0.3, 0), Rating::Again);
    assert_eq!(learner::rating_for(0.7, 0), Rating::Hard);
    assert_eq!(learner::rating_for(1.0, 1), Rating::Good);
    assert_eq!(learner::rating_for(1.0, 0), Rating::Easy);
}

#[test]
fn missed_sentences_stay_in_review_instead_of_dropping_out() {
    let Some((s, r)) = placed(0.0) else { return };
    act(&s, r, Action::Practise);
    answered(&s, r, 1, vec![]);
    assert_eq!(s.scalar("SELECT count(*) FROM review WHERE user_id=?1", vec![]), 1);
    // Bring it due and get it right several times: it is rescheduled, never removed.
    for _ in 0..4 {
        // As if the whole interval had passed since the last review.
        s.ux("UPDATE review SET due = ?2, last_ts = ?2 - ivl * 86400 WHERE user_id=?1", vals![paths::now() - 1]).unwrap();
        let (_, v) = act(&s, r, Action::Review);
        assert_eq!(v["session"]["mode"], "review");
        answered(&s, r, 4, vec![]);
        act(&s, r, Action::Close);
    }
    let rows = s.uq("SELECT ivl, reps FROM review WHERE user_id=?1", vec![]);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].i(0) > 7, "interval has grown to {}", rows[0].i(0));
}

#[test]
fn a_graded_miss_leads_through_correction_to_the_next_sentence() {
    let Some((s, r)) = placed(0.0) else { return };
    let (_, v) = act_ai(&s, r, Action::Practise);
    assert_eq!(v["ai"], true);
    let (job, v) = act_ai(&s, r, Action::Answer { text: "a wrong answer".into() });
    assert_eq!(phase(&v), "grading");
    assert!(v["session"]["grade"].is_null());
    let Some(Job::Grade { seq, ex, .. }) = job else { panic!("expected a grading job") };
    let v = complete(&s, r, Done::Graded { seq, res: Ok(grade(40, &ex.skills, true)) });
    assert_eq!(phase(&v), "feedback");
    assert_eq!(v["session"]["grade"]["score"], 40);
    assert_eq!(v["session"]["has_fixes"], true);
    assert_eq!(v["session"]["done"], 1);
    // The missed part is translated again; the expected wording appears only after trying.
    let (_, v) = act_ai(&s, r, Action::Next);
    assert_eq!(phase(&v), "fix");
    assert!(v["session"]["fix"]["expected"].is_null());
    let (_, v) = act_ai(&s, r, Action::Fix { text: "the right words".into() });
    assert_eq!(phase(&v), "fix_done");
    assert_eq!(v["session"]["fix"]["matched"], true);
    assert_eq!(v["session"]["fix"]["expected"], "the right words");
    let (_, v) = act_ai(&s, r, Action::FixNext);
    assert_eq!(phase(&v), "answering");
    assert_eq!(v["session"]["done"], 1);
    // The miss is queued, and the skills in the sentence were marked down.
    assert_eq!(s.scalar("SELECT count(*) FROM review WHERE user_id=?1", vec![]), 1);
    if !ex.skills.is_empty() {
        assert!(s.skill_states().values().any(|st| st.bad > 0.0));
    }
}

#[test]
fn trying_again_is_not_counted_and_a_question_gets_an_answer() {
    let Some((s, r)) = placed(0.0) else { return };
    act_ai(&s, r, Action::Practise);
    let (job, _) = act_ai(&s, r, Action::Answer { text: "first".into() });
    let Some(Job::Grade { seq, ex, .. }) = job else { panic!() };
    complete(&s, r, Done::Graded { seq, res: Ok(grade(50, &ex.skills, false)) });
    let (job, v) = act_ai(&s, r, Action::Ask { question: "Why is it so?".into() });
    assert_eq!(phase(&v), "ask_waiting");
    let Some(Job::Ask { seq, .. }) = job else { panic!("expected a question job") };
    let v = complete(&s, r, Done::Answer { seq, res: Ok("Because of the case.".into()) });
    assert_eq!(phase(&v), "feedback");
    assert_eq!(v["session"]["qa"][0]["a"], "Because of the case.");
    let level = s.ability().unwrap();
    let (_, v) = act_ai(&s, r, Action::Retry);
    assert_eq!(phase(&v), "answering");
    assert_eq!(v["session"]["retry"], true);
    let (job, _) = act_ai(&s, r, Action::Answer { text: "second".into() });
    let Some(Job::Grade { seq, ex, .. }) = job else { panic!() };
    let v = complete(&s, r, Done::Graded { seq, res: Ok(grade(100, &ex.skills, false)) });
    assert_eq!(v["session"]["done"], 1, "a retry does not add to the count");
    assert_eq!(s.done_today("adaptive"), 1, "nor to the day's goal");
    assert_eq!(s.ability().unwrap(), level, "nor move the level");
}

#[test]
fn a_cancelled_or_failed_grading_never_records_a_wrong_result() {
    let Some((s, r)) = placed(0.0) else { return };
    act_ai(&s, r, Action::Practise);
    let (job, _) = act_ai(&s, r, Action::Answer { text: "an answer".into() });
    let Some(Job::Grade { seq, ex, .. }) = job else { panic!() };
    let (_, v) = act_ai(&s, r, Action::CancelWait);
    assert_eq!(phase(&v), "answering");
    // The reply arrives after the learner cancelled: it is ignored.
    let v = complete(&s, r, Done::Graded { seq, res: Ok(grade(0, &ex.skills, false)) });
    assert_eq!(phase(&v), "answering");
    assert_eq!(s.counted_attempts(), 0);
    // A failure records nothing: the reason is shown and the answer is kept to send again.
    let (job, _) = act_ai(&s, r, Action::Answer { text: "an answer".into() });
    let Some(Job::Grade { seq, .. }) = job else { panic!() };
    let v = complete(&s, r, Done::Graded { seq, res: Err("The Claude API is unavailable (529).".into()) });
    assert_eq!(phase(&v), "answering");
    assert!(v["session"]["error"].as_str().unwrap().contains("send it again"));
    assert_eq!(v["session"]["answer"], "an answer");
    assert_eq!(s.counted_attempts(), 0);
    let (_, v) = answered(&s, r, 3, vec![]);
    assert_eq!(phase(&v), "feedback");
    assert_eq!(s.counted_attempts(), 1);
}

#[test]
fn a_good_answer_can_be_followed_by_a_check_whose_answer_is_hidden() {
    let Some((s, r)) = placed(1.0) else { return };
    let mut asked = false;
    act(&s, r, Action::Practise);
    for _ in 0..6 {
        answered(&s, r, 4, vec![]);
        let (_, v) = act(&s, r, Action::Next);
        if phase(&v) != "probe" {
            continue;
        }
        asked = true;
        let p = &v["session"]["probe"];
        assert!(p["correct"].is_null(), "the answer is not sent with the question");
        let word = p["word"].as_u64().unwrap() as usize;
        assert!(v["session"]["exercise"]["words"][word]["parse"].is_null(), "nor is the parse of the word asked about");
        let (_, v) = act(&s, r, Action::Probe { choice: 0 });
        assert_eq!(phase(&v), "probe_done");
        assert!(v["session"]["probe"]["correct"].is_u64());
        assert_eq!(s.scalar("SELECT count(*) FROM probes WHERE user_id=?1", vec![]), 1);
        act(&s, r, Action::ProbeNext);
        break;
    }
    assert!(asked, "with the rate at 1 a check should follow a good answer");
}

#[test]
fn the_forms_warm_up_asks_about_forms_without_translating() {
    let Some((s, r)) = placed(0.0) else { return };
    let (_, mut v) = act(&s, r, Action::Warmup);
    assert_eq!(v["session"]["mode"], "warmup");
    let mut n = 0;
    while phase(&v) == "probe" {
        v = act(&s, r, Action::Probe { choice: 1 }).1;
        assert_eq!(phase(&v), "probe_done");
        v = act(&s, r, Action::ProbeNext).1;
        n += 1;
        assert!(n <= 8);
    }
    assert_eq!(n, 8);
    assert_eq!(phase(&v), "summary");
    assert_eq!(v["session"]["summary"]["probes_asked"], 8);
    assert_eq!(s.counted_attempts(), 0, "the warm-up does not move the level");
}

#[test]
fn a_drill_shows_its_card_first_and_a_contrast_asks_which_before_translating() {
    let Some((s, r)) = placed(0.0) else { return };
    let (_, v) = act(&s, r, Action::Drill { skill: "syn.abl_absolute".into() });
    assert_eq!(phase(&v), "card");
    assert!(v["session"]["card"]["text"].as_str().unwrap().contains("ablative"));
    assert!(v["session"]["exercise"].is_null());
    let (_, v) = act(&s, r, Action::CardContinue);
    assert_eq!(phase(&v), "answering");
    let (_, v) = answered(&s, r, 4, vec![]);
    assert!(v["session"]["exercise"]["skills"].as_array().unwrap().iter().any(|k| k.as_str().unwrap().contains("Ablative absolute")));
    act(&s, r, Action::Close);

    let (_, v) = act(&s, r, Action::Contrast { id: "perfect-imperfect".into() });
    assert_eq!(phase(&v), "card");
    let (_, v) = act(&s, r, Action::CardContinue);
    assert_eq!(phase(&v), "spot");
    assert_eq!(v["session"]["probe"]["options"].as_array().unwrap().len(), 2);
    assert!(v["session"]["probe"]["correct"].is_null());
    let (_, v) = act(&s, r, Action::Spot { choice: 0 });
    assert_eq!(phase(&v), "answering");
    assert!(v["session"]["note"]["text"].is_string());

    let (_, v) = act(&s, r, Action::Drill { skill: "no.such".into() });
    assert!(v["notice"].as_str().unwrap().contains("not one the tutor knows"));
    act(&s, r, Action::Close);
    let (_, v) = act(&s, r, Action::Word { text: "discipulus".into() });
    assert_eq!(phase(&v), "answering");
    assert!(v["session"]["label"].as_str().unwrap().contains("discipulus"));
}

#[test]
fn reading_a_passage_keeps_the_place_and_schedules_it_to_be_read_again() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    let (job, v) = act(&s, r, Action::Read { book_id: Some(book) });
    assert!(job.is_none(), "no questions without the model");
    let p = &v["passage"];
    assert_eq!(p["phase"], "reading");
    assert_eq!(p["sentences"].as_array().unwrap().len(), 4, "a beginner reads four sentences at a time");
    assert!(p["sentences"][0]["reference"].is_null());
    // A lookup in a passage stores the word at once.
    let (_, v) = act(&s, r, Action::PGloss { pos: 2 });
    let w = &v["passage"]["sentences"][0]["words"][2];
    assert!(w["gloss"].is_string());
    assert_eq!(s.lemmas_tracked(), 1);
    let (_, v) = act(&s, r, Action::PProceed);
    assert_eq!(v["passage"]["phase"], "mark");
    // The second sentence was not followed: it becomes a translation.
    let (_, v) = act(&s, r, Action::PMark { sentences: vec![1] });
    assert!(v["passage"].is_null());
    assert_eq!(v["session"]["mode"], "passage");
    assert_eq!(v["session"]["target"], 2, "the one marked, and one of the others as a check on the marking");
    assert_eq!(v["session"]["label"], "From the passage: 2 to translate, one as a check");
    assert!(s.bookmark(book).is_some());
    assert_eq!(s.last_book(), Some(book));
    let t = Engine::new(&s, false).today(&State::default());
    assert!(t["plan"].as_array().unwrap().iter().any(|st| st["kind"] == "read" && st["done"] == false && st["reason"] == "1 of 2 read today"));
    assert_eq!(t["today_count"], 1, "the passage counts as activity");

    // When those are translated, the passage comes back to be read through once more:
    // every word opens freely and the English is there, and nothing more is stored.
    let tracked = s.lemmas_tracked();
    for _ in 0..2 {
        answered(&s, r, 4, vec![]);
        act(&s, r, Action::Next);
    }
    let v = Engine::new(&s, false).view(&State::load(&s));
    assert_eq!(v["passage"]["phase"], "again", "{}", phase(&v));
    assert_eq!(phase(&v), "summary", "the summary waits behind the read-through");
    assert_eq!(v["passage"]["sentences"].as_array().unwrap().len(), 4);
    // The English of a verse is given once, under the last of its sentences.
    assert!(v["passage"]["sentences"].as_array().unwrap().last().unwrap()["reference"].is_string());
    assert!(english_once(&v), "no English is shown twice running");
    assert!(v["passage"]["sentences"][3]["words"][0]["gloss"].is_string() && v["passage"]["sentences"][3]["words"][0]["parse"].is_string());
    act(&s, r, Action::PGloss { pos: 0 });
    assert_eq!(s.lemmas_tracked(), tracked);
    // Done: one ending, saying what the reading came to, with the translations folded in.
    let (_, v) = act(&s, r, Action::PDone);
    assert_eq!(v["passage"]["phase"], "done");
    assert!(v["session"].is_null(), "the sentences translated are part of the passage's ending");
    let recap = &v["passage"]["recap"];
    assert_eq!((recap["translated"].clone(), recap["lookups"].clone()), (json!(2), json!(1)));
    assert!(recap["words"].as_i64().unwrap() >= 12 && recap["words_today"] == recap["words"] && recap["rate"].as_f64().unwrap() > 0.0);
    assert!(recap["milestones"].as_array().unwrap().iter().any(|m| m == "Your first passage"), "{recap}");
    assert!(Engine::new(&s, false).today(&State::load(&s))["active"].is_null(), "a finished passage is not something to resume");
    let (_, v) = act(&s, r, Action::Close);
    assert!(v["passage"].is_null());

    // Leaving the translations untouched still ends with the read-through.
    act(&s, r, Action::Read { book_id: Some(book) });
    act(&s, r, Action::PProceed);
    act(&s, r, Action::PMark { sentences: vec![] });
    let (_, v) = act(&s, r, Action::End);
    assert!(v["session"].is_null());
    assert_eq!(v["passage"]["phase"], "again");
    let (_, v) = act(&s, r, Action::PDone);
    assert_eq!((v["passage"]["phase"].clone(), v["passage"]["recap"]["translated"].clone()), (json!("done"), json!(0)));
    act(&s, r, Action::Close);
    s.ux("DELETE FROM rereads WHERE user_id=?1 AND first_id > (SELECT min(first_id) FROM rereads WHERE user_id=?1)", vals![]).unwrap();

    // Three days on it is offered again; rereading has no questions and moves no bookmark.
    assert!(s.reread_due().is_none());
    s.ux("UPDATE rereads SET due = ?2 WHERE user_id=?1", vals![paths::now() - 1]).unwrap();
    let t = Engine::new(&s, false).today(&State::default());
    assert!(t["plan"].as_array().unwrap().iter().any(|st| st["kind"] == "reread"));
    let mark = s.bookmark(book);
    let (_, v) = act(&s, r, Action::Reread);
    assert_eq!(v["passage"]["reread"], true);
    assert_eq!(v["passage"]["sentences"].as_array().unwrap().len(), 4);
    let (_, v) = act(&s, r, Action::PProceed);
    assert_eq!(v["passage"]["phase"], "done", "read again: it is simply done");
    assert!(v["passage"]["recap"]["words"].as_i64().unwrap() > 0);
    assert_eq!(s.bookmark(book), mark);
    assert!(s.reread_due().is_none());
    assert_eq!(s.scalar("SELECT stage FROM rereads WHERE user_id=?1", vec![]), 1, "it returns once more, later");
}

#[test]
fn passage_questions_arrive_in_the_background_and_decide_what_is_translated() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    let Some(Job::Questions { seq, n, .. }) = job else { panic!("expected a questions job") };
    assert_eq!(n, 1, "one question on a detail, beside the one on the whole passage");
    // The learner finishes reading before the questions are ready.
    let (_, v) = act_ai(&s, r, Action::PProceed);
    assert_eq!(v["passage"]["phase"], "reading");
    assert_eq!(v["passage"]["waiting"], true);
    let qs = vec![
        PQuestion { question: "Who?".into(), sentence: 1, answer: "He".into(), options: vec![] },
        PQuestion { question: "What?".into(), sentence: 3, answer: "It".into(), options: vec![] },
    ];
    let v = complete(&s, r, Done::Questions { seq, res: Ok(qs) });
    assert_eq!(v["passage"]["phase"], "questions");
    assert_eq!(v["passage"]["questions"].as_array().unwrap().len(), 2);
    assert!(v["passage"]["questions"][0]["answer"].is_null(), "model answers stay on the server");
    let (job, v) = act_ai(&s, r, Action::PAnswers { answers: vec!["He".into(), "no idea".into()] });
    assert_eq!(v["passage"]["phase"], "checking");
    let Some(Job::Check { seq, .. }) = job else { panic!("expected a checking job") };
    let res = vec![PResult { result: "correct".into(), comment: "Yes.".into() }, PResult { result: "wrong".into(), comment: "No.".into() }];
    let v = complete(&s, r, Done::Checked { seq, res: Ok(res) });
    assert_eq!(v["passage"]["phase"], "results");
    // What was understood is confirmed with its English and the model answer. What was
    // missed, or never asked about, keeps both back: it may be about to be translated.
    assert_eq!((v["passage"]["results"][0]["model"].clone(), v["passage"]["results"][0]["comment"].clone()), (json!("He"), json!("Yes.")));
    assert!(v["passage"]["results"][1]["model"].is_null() && v["passage"]["results"][1]["comment"].is_null());
    let sents = v["passage"]["sentences"].as_array().unwrap();
    assert!(sents[0]["reference"].is_string() && sents[2]["reference"].is_null() && sents[1]["reference"].is_null());
    assert_eq!((sents[0]["asked"].clone(), sents[1]["asked"].clone(), sents[2]["asked"].clone()), (json!(true), json!(false), json!(true)));
    // The learner adds a sentence nobody asked about: it is translated too.
    let (_, v) = act_ai(&s, r, Action::PFinish { unsure: vec![1, 99] });
    assert_eq!(v["session"]["mode"], "passage");
    assert_eq!(v["session"]["target"], 2, "the sentence whose question was missed, and the one the learner was unsure of");
    assert!(v["passage"].is_null());
}

#[test]
fn reading_a_passage_moves_the_level_and_credits_every_sentence_followed() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    let qs = || vec![
        PQuestion { question: "What is it about?".into(), sentence: 0, answer: "A".into(), options: vec!["A".into(), "B".into(), "C".into(), "D".into()] },
        PQuestion { question: "Who?".into(), sentence: 1, answer: "He".into(), options: vec![] },
    ];
    let read = |whole: &str, lookup: bool| {
        let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
        match job {
            Some(Job::Questions { seq, .. }) => {
                complete(&s, r, Done::Questions { seq, res: Ok(qs()) });
            }
            // The same passage read by a second learner would find the questions kept.
            None => {}
            _ => panic!("expected a questions job"),
        }
        if lookup {
            act_ai(&s, r, Action::PGloss { pos: 0 });
        }
        act_ai(&s, r, Action::PProceed);
        let (job, _) = act_ai(&s, r, Action::PAnswers { answers: vec![whole.into(), "He".into()] });
        let Some(Job::Check { seq, .. }) = job else { panic!("expected a checking job") };
        complete(&s, r, Done::Checked { seq, res: Ok(vec![PResult { result: "correct".into(), comment: String::new() }]) });
        let lemmas: Vec<Vec<String>> = State::load(&s).passage.unwrap().sents.iter().map(|e| e.words.iter().map(|w| w.lemma.clone()).collect()).collect();
        act_ai(&s, r, Action::PFinish { unsure: vec![] });
        let (_, v) = act_ai(&s, r, Action::PDone);
        act_ai(&s, r, Action::Close);
        (lemmas, v["passage"]["recap"].clone())
    };
    let credit = |l: &str| s.uq("SELECT ok FROM vocab WHERE user_id=?1 AND lemma=?2", vals![l]).first().map(|x| x.f(0)).unwrap_or(0.0);

    // Followed, with nothing looked up: the level rises, and the words of every sentence
    // are credited, those of the sentence asked about more than the rest.
    let before = s.ability().unwrap();
    let (lemmas, recap) = read("A", false);
    assert!(s.ability().unwrap() > before, "reading well moves the level up");
    assert!((recap["level_before"].as_f64().unwrap() - before).abs() < 0.01 && (recap["level_after"].as_f64().unwrap() - s.ability().unwrap()).abs() < 0.01, "{recap}");
    assert!(credit(&lemmas[0][0]) >= 0.5, "the sentence asked about");
    let only_in = |ls: &[Vec<String>], i: usize| ls[i].iter().find(|l| ls.iter().enumerate().all(|(j, o)| j == i || !o.contains(l))).cloned();
    let unasked = (1..lemmas.len()).find_map(|i| only_in(&lemmas, i)).expect("a word only in one sentence nobody asked about");
    let unasked = &unasked;
    assert!(credit(unasked) > 0.3 && credit(unasked) < 0.5, "a sentence not asked about is still taken as read: {}", credit(unasked));

    // The whole-passage question missed: the level falls, and what was not asked about
    // earns nothing.
    let before = s.ability().unwrap();
    let had: std::collections::HashSet<String> = s.uq("SELECT lemma FROM vocab WHERE user_id=?1", vec![]).iter().map(|x| x.s(0)).collect();
    let (lemmas, recap) = read("B", true);
    assert!(s.ability().unwrap() < before, "a passage not followed moves the level down");
    assert_eq!(recap["lookups"], 1);
    let new_here = (1..lemmas.len()).flat_map(|i| lemmas[i].iter()).filter(|l| !had.contains(*l) && !lemmas[0].contains(l)).count();
    let credited = (1..lemmas.len()).flat_map(|i| lemmas[i].iter()).filter(|l| !had.contains(*l) && !lemmas[0].contains(l) && credit(l) > 0.0).count();
    assert!(new_here > 0 && credited == 0, "nothing is credited in sentences nobody asked about when the passage was not followed");

    // Reading cannot lift the level far above what the text itself demands.
    let hard = s.corpus.query_row("SELECT avg(difficulty) FROM sentences WHERE book_id=?1", [book], |x| x.get::<_, f64>(0)).unwrap();
    s.set_ability(hard + 40.0).unwrap();
    let before = s.ability().unwrap();
    read("A", false);
    assert!(s.ability().unwrap() <= before, "an easy passage read well says nothing about a level far above it");

    // The questions were kept, for whoever reads those passages next: they do not wait.
    assert!(s.db.query("SELECT questions FROM question_cache WHERE key LIKE ?1", &vals![format!("{}%", s.cache_scope)]).unwrap().len() >= 3);
    s.clear_bookmark(book).unwrap();
    s.set_ability(20.0).unwrap();
    let (job, v) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    assert!(job.is_none(), "the first passage again: its questions are already written");
    let (_, v2) = act_ai(&s, r, Action::PProceed);
    assert_eq!((v["passage"]["waiting"].clone(), v2["passage"]["phase"].clone()), (json!(false), json!("questions")));
}

#[test]
fn a_passage_can_be_read_in_easier_latin_first_and_that_counts_as_help() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    act_ai(&s, r, Action::Read { book_id: Some(book) });
    let (job, v) = act_ai(&s, r, Action::PEasier);
    let Some(Job::Easier { seq, sents }) = job else { panic!("expected the easier version to be asked for") };
    assert_eq!(v["passage"]["easier"]["waiting"], true);
    let word = |f: &str| crate::ai::ComposedWord { form: f.into(), lemma: f.to_lowercase(), parse: "noun".into(), gloss: "a gloss".into() };
    let list: Vec<crate::ai::Easier> = sents.iter().map(|_| crate::ai::Easier { latin: "Deus, qui est, bonus est.".into(), words: ["Deus", "qui", "est", "bonus", "est"].map(word).to_vec() }).collect();
    let v = complete(&s, r, Done::Easier { seq, res: Ok(list) });
    let easy = v["passage"]["easier"]["sentences"].as_array().unwrap();
    assert_eq!(easy.len(), sents.len(), "one easier sentence for each of the passage's");
    let marks: Vec<&str> = easy[0]["words"].as_array().unwrap().iter().map(|w| w["after"].as_str().unwrap()).collect();
    assert_eq!(marks, ["," , "", ",", "", "."], "the punctuation is found from the sentence as written");
    assert!(easy[0]["words"][0]["gloss"].is_string(), "its words open freely");
    // Asking again does nothing, and a second reader of the same passage does not wait.
    assert!(act_ai(&s, r, Action::PEasier).0.is_none());
    act_ai(&s, r, Action::Close);
    s.clear_bookmark(book).unwrap();
    act_ai(&s, r, Action::Read { book_id: Some(book) });
    let (job, v) = act_ai(&s, r, Action::PEasier);
    assert!(job.is_none() && v["passage"]["easier"]["sentences"].is_array(), "kept for whoever reads it next");
    // Read with that help, a passage says less about the level than one read without.
    let helped = learner::Reading { sentences: 4, followed: 4, words: 40, lookups: 0, asked: 2, right: 2.0, again: false, eased: true, secs: None };
    let alone = learner::Reading { eased: false, ..helped };
    let gain = |x: &learner::Reading| {
        s.set_ability(20.0).unwrap();
        learner::apply_reading(&s, 20.0, x).unwrap().1 - 20.0
    };
    assert!(gain(&helped) < gain(&alone) && gain(&helped) >= 0.0 && gain(&alone) > 0.0);
    // Without the model there is nothing to ask for.
    act(&s, r, Action::Close);
    act(&s, r, Action::Read { book_id: Some(book) });
    let (job, v) = act(&s, r, Action::PEasier);
    assert!(job.is_none() && v["notice"].as_str().is_some() && v["passage"]["easier"].is_null());
}

#[test]
fn a_wrong_answer_on_a_passage_asks_for_one_translation_and_no_more() {
    let Some((s, r)) = placed(1.0) else { return };
    s.set_pref("passage_length", "6").unwrap();
    let book = s.books().unwrap()[0].id;
    let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    let Some(Job::Questions { seq, .. }) = job else { panic!("expected a questions job") };
    let qs: Vec<PQuestion> = (1..=4).map(|n| PQuestion { question: format!("Q{n}?"), sentence: n, answer: format!("A{n}"), options: vec![] }).collect();
    complete(&s, r, Done::Questions { seq, res: Ok(qs) });
    act_ai(&s, r, Action::PProceed);
    let (job, _) = act_ai(&s, r, Action::PAnswers { answers: vec!["a".into(); 4] });
    let Some(Job::Check { seq, .. }) = job else { panic!("expected a checking job") };
    let res = ["partial", "wrong", "wrong", "wrong"].iter().map(|x| PResult { result: x.to_string(), comment: "Why.".into() }).collect();
    let v = complete(&s, r, Done::Checked { seq, res: Ok(res) });
    // A partly right answer is told what was meant, and so is a miss beyond the first two:
    // neither is translated. Only what is about to be translated keeps its answer back.
    let shown: Vec<bool> = v["passage"]["results"].as_array().unwrap().iter().map(|x| x["model"].is_string()).collect();
    assert_eq!(shown, vec![true, false, false, true]);
    let english: Vec<bool> = v["passage"]["sentences"].as_array().unwrap().iter().take(4).map(|x| x["reference"].is_string()).collect();
    assert_eq!(english, vec![true, false, false, true]);
    let (_, v) = act_ai(&s, r, Action::PFinish { unsure: vec![4] });
    assert_eq!(v["session"]["mode"], "passage");
    assert!(v["session"]["target"].as_u64().unwrap() <= 2, "no more than two sentences are translated after a passage");
    // A miss is shown and left: no correction, and no quick check even after a good answer.
    assert_eq!(phase(&v), "answering", "no explanation of a construction comes first");
    let (_, v) = answered(&s, r, 1, vec![]);
    assert_eq!((phase(&v), v["session"]["has_fixes"].clone()), ("feedback", json!(false)));
    let (_, v) = act(&s, r, Action::Next);
    if phase(&v) == "answering" {
        answered(&s, r, 4, vec![]);
        let (_, v) = act(&s, r, Action::Next);
        assert_ne!(phase(&v), "probe");
    }
    // Then the passage once more, with its English.
    let v = Engine::new(&s, true).view(&State::load(&s));
    assert_eq!(v["passage"]["phase"], "again");
    // The English of a verse is given once, under the last of its sentences.
    assert!(v["passage"]["sentences"].as_array().unwrap().last().unwrap()["reference"].is_string());
    assert!(english_once(&v), "no English is shown twice running");
}

#[test]
fn the_question_on_the_whole_passage_is_chosen_not_typed_and_needs_no_judge() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    let pick = |answer: &str, options: &[&str]| PQuestion { question: "What happens?".into(), sentence: 0, answer: answer.into(), options: options.iter().map(|o| o.to_string()).collect() };
    let detail = |n: i64| PQuestion { question: "Who?".into(), sentence: n, answer: "He".into(), options: vec!["x".into()] };

    // What the model writes is put in order: one question on the whole passage, first, then
    // the details asked for, one to a sentence. A malformed one is not asked.
    let all = vec![detail(2), pick("A", &["A", "B", "C", "D"]), pick("E", &["E", "F", "G"]), detail(2), detail(9), detail(3)];
    let qs = crate::ai::arrange_questions(all, 4, 1);
    assert_eq!(qs.iter().map(|q| q.sentence).collect::<Vec<_>>(), vec![0, 2]);
    assert!(qs[0].choice() && qs[0].options.len() == 4 && !qs[1].choice());
    assert!(crate::ai::arrange_questions(vec![pick("Z", &["A", "B", "C"]), pick("A", &["A", "B"])], 4, 1).is_empty(), "the answer must be among at least three choices");

    // With only the chosen question, the verdict is immediate: no judge, and nothing to translate.
    let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    let Some(Job::Questions { seq, .. }) = job else { panic!("expected a questions job") };
    let v = complete(&s, r, Done::Questions { seq, res: Ok(vec![qs[0].clone()]) });
    act_ai(&s, r, Action::PProceed);
    assert_eq!(v["passage"]["questions"][0]["options"].as_array().unwrap().len(), 4);
    assert!(v["passage"]["questions"][0]["answer"].is_null());
    let (job, v) = act_ai(&s, r, Action::PAnswers { answers: vec!["B".into()] });
    assert!(job.is_none());
    assert_eq!((v["passage"]["phase"].clone(), v["passage"]["results"][0]["result"].clone()), (json!("results"), json!("wrong")));
    assert_eq!(v["passage"]["results"][0]["model"], "A", "the right choice is shown: there is no sentence to keep it back for");
    let (_, v) = act_ai(&s, r, Action::PFinish { unsure: vec![] });
    assert!(v["session"].is_null(), "a miss on the whole passage sends nothing back to be translated");
    assert_eq!(v["passage"]["phase"], "again");
    act(&s, r, Action::Close);

    // With a detail as well, only the detail goes to the judge, and the verdicts come back in order.
    let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    let Some(Job::Questions { seq, .. }) = job else { panic!("expected a questions job") };
    complete(&s, r, Done::Questions { seq, res: Ok(qs.clone()) });
    act_ai(&s, r, Action::PProceed);
    let (job, _) = act_ai(&s, r, Action::PAnswers { answers: vec!["A".into(), "someone".into()] });
    let Some(Job::Check { seq, qs: sent, answers, .. }) = job else { panic!("expected a checking job") };
    assert_eq!((sent.len(), sent[0].sentence, answers), (1, 2, vec!["someone".to_string()]));
    let v = complete(&s, r, Done::Checked { seq, res: Ok(vec![PResult { result: "wrong".into(), comment: "No.".into() }]) });
    let results: Vec<&str> = v["passage"]["results"].as_array().unwrap().iter().map(|x| x["result"].as_str().unwrap()).collect();
    assert_eq!(results, vec!["correct", "wrong"]);
    let (_, v) = act_ai(&s, r, Action::PFinish { unsure: vec![] });
    assert_eq!((v["session"]["mode"].clone(), v["session"]["target"].clone()), (json!("passage"), json!(1)));
}

#[test]
fn composing_starts_a_labelled_session_and_reports_failure_plainly() {
    let Some((s, r)) = placed(0.0) else { return };
    let (job, v) = act(&s, r, Action::Compose { topic: "the sea".into() });
    assert!(job.is_none());
    assert!(v["notice"].as_str().unwrap().contains("needs the tutor's model"));
    let (job, v) = act_ai(&s, r, Action::Compose { topic: "the sea".into() });
    assert_eq!(v["composing"], true);
    assert!(matches!(job, Some(Job::Compose { .. })));
    let v = complete(&s, r, Done::Composed { seq: State::load(&s).compose_seq, topic: "the sea".into(), res: Err("Rate limited by the Claude API".into()) });
    assert_eq!(v["composing"], false);
    assert!(v["notice"].as_str().unwrap().contains("Rate limited"));
    assert!(v["session"].is_null());
    act_ai(&s, r, Action::Compose { topic: "the sea".into() });
    let list: Vec<crate::ai::Composed> = serde_json::from_value(json!([{
        "latin": "Nauta mare videt.", "translation": "The sailor sees the sea.", "note": "accusative", "skills": ["case.dat"],
        "words": [{"form": "Nauta", "lemma": "nauta", "parse": "noun", "gloss": "sailor"}, {"form": "mare", "lemma": "mare", "parse": "noun", "gloss": "sea"},
                  {"form": "videt", "lemma": "video", "parse": "verb", "gloss": "to see"}]
    }]))
    .unwrap();
    let v = complete(&s, r, Done::Composed { seq: State::load(&s).compose_seq, topic: "the sea".into(), res: Ok(list) });
    assert_eq!(v["session"]["mode"], "compose");
    assert!(v["session"]["label"].as_str().unwrap().contains("not Scripture"));
    assert_eq!(v["session"]["exercise"]["source"], "g");
    let level = s.ability().unwrap();
    answered(&s, r, 4, vec![]);
    assert_eq!(s.ability().unwrap(), level, "composed sentences do not move the level");
}

#[test]
fn sources_and_focus_lists_are_validated() {
    let Some((s, _)) = placed(0.0) else { return };
    let e = Engine::new(&s, false);
    let books = s.books().unwrap();
    let b = &books[1];
    e.set_scope(vec![ScopeItem { book_id: b.id, from: 0, to: 999 }, ScopeItem { book_id: 123456, from: 1, to: 2 }]).unwrap();
    let scope = s.scope();
    assert_eq!(scope.items, vec![ScopeItem { book_id: b.id, from: 1, to: b.chapters }], "ranges are clamped and unknown books dropped");
    let v = e.books();
    assert_eq!(v["label"], b.name.as_str());
    assert!(v["books"].as_array().unwrap().iter().any(|x| x["selected"] == true));
    e.set_scope(books.iter().map(|b| ScopeItem { book_id: b.id, from: 1, to: b.chapters }).collect()).unwrap();
    assert!(s.scope().items.is_empty(), "everything selected is the same as no restriction");

    e.toggle_skill("case.dat", "focus").unwrap();
    e.toggle_skill("case.dat", "avoid").unwrap();
    assert_eq!(s.focus(), Vec::<String>::new());
    assert_eq!(s.avoid(), vec!["case.dat".to_string()], "a skill is on one list at a time");
    e.toggle_skill("case.dat", "clear").unwrap();
    assert!(s.avoid().is_empty());
    assert!(e.toggle_skill("nonsense", "focus").is_err());
    let sk = e.skills();
    assert_eq!(sk["contrasts"].as_array().unwrap().len(), learner::CONTRASTS.len());
    assert!(sk["skills"].as_array().unwrap().iter().all(|x| x["status"] == "untested"));
}

#[test]
fn settings_are_clamped_and_progress_reports_the_week() {
    let Some((s, r)) = placed(0.0) else { return };
    Engine::new(&s, false).set_settings(&json!({"session_length": 500, "passage_length": 1})).unwrap();
    let st = Engine::new(&s, false).settings();
    assert_eq!(st["session_length"], 30);
    assert_eq!(st["passage_length"], 3);
    act(&s, r, Action::Practise);
    let first = lemma_at(&s, 0);
    answered(&s, r, 4, vec![0]);
    let p = Engine::new(&s, false).progress();
    assert_eq!(p["attempts"], 1);
    assert_eq!(p["week"]["sentences"], 1);
    assert_eq!(p["week"]["days"], 1);
    // The word marked as missed, and any new word that came with its meaning.
    // A word too rare to be worth reviewing is not stored at all.
    assert!(p["week"]["words_stored"].as_i64().unwrap() >= if s.rare(&first) { 0 } else { 1 });
    assert_eq!(p["recent_scores"].as_array().unwrap().len(), 1);
    assert!(p["coverage"]["of_text"].as_f64().unwrap() > 0.3);
    assert_eq!(p["skills"].as_array().unwrap().len(), crate::skills::SKILLS.len());
}

#[test]
fn the_learners_clock_decides_what_counts_as_today() {
    let Some((mut s, r)) = placed(0.0) else { return };
    // On a clock 14 hours ahead and one 12 hours behind, "today" starts at different moments.
    s.tz_offset = Some(14 * 3600);
    let ahead = s.day_start();
    s.tz_offset = Some(-12 * 3600);
    let behind = s.day_start();
    assert!(ahead != behind);
    for off in [14 * 3600, -12 * 3600, 0, 5 * 3600 + 1800] {
        s.tz_offset = Some(off);
        let start = s.day_start();
        assert!(start <= paths::now() && paths::now() - start < DAY);
        assert_eq!((start + off).rem_euclid(DAY), 0, "midnight on the learner's clock");
        assert_eq!(s.day_of(start), s.day_of(paths::now()));
        assert_eq!(s.day_of(start - 1), s.day_of(start) - 1);
    }
    // An attempt made now is today's on any clock.
    s.tz_offset = Some(-7 * 3600);
    act(&s, r, Action::Practise);
    answered(&s, r, 4, vec![]);
    assert_eq!(s.done_today("adaptive"), 1);
}

#[test]
fn two_learners_in_one_database_never_see_each_others_data() {
    let Some(corpus) = corpus() else { return };
    let (a, b) = match pg_pool() {
        Some(_) => (store().unwrap(), store().unwrap()),
        None => {
            let dir = std::env::temp_dir().join(format!("lingua-test-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("user.db");
            (
                Store::with_db(&corpus, Box::new(Sqlite::open(&file).unwrap()), "alice").unwrap(),
                Store::with_db(&corpus, Box::new(Sqlite::open(&file).unwrap()), "bob").unwrap(),
            )
        }
    };
    a.set_ability(40.0).unwrap();
    assert!(b.ability().is_none());
    b.set_ability(6.0).unwrap();
    act(&a, 0.0, Action::Practise);
    act(&a, 0.0, Action::Gloss { word: 0 });
    answered(&a, 0.0, 1, vec![]);
    assert_eq!(a.counted_attempts(), 1);
    assert_eq!(b.counted_attempts(), 0);
    assert_eq!(b.lemmas_tracked(), 0);
    assert!(b.reviews_due().is_empty() && b.recent_ids(10).is_empty() && b.skill_states().is_empty());
    assert!(State::load(&b).session.is_none(), "the session in progress belongs to its learner");
    assert_eq!(b.ability(), Some(6.0));
    assert!(State::load(&a).session.is_some());
}

#[test]
fn composed_sentences_and_glosses_round_trip_through_the_database() {
    let Some(s) = store() else { return };
    let id = s.save_generated("topic", "Deus est.", "God is.", "note", &["case.dat".into()], &[], 12.5).unwrap();
    let ex = s.load(Source::Generated, id).unwrap();
    assert_eq!(ex.text, "Deus est.");
    assert_eq!(ex.difficulty, 12.5);
    assert_eq!(ex.skills, vec!["case.dat".to_string()]);
    let lemma = format!("zzz{}", uuid::Uuid::new_v4().simple());
    assert_eq!(s.gloss(&lemma), "");
    s.cache_gloss(&lemma, "a test gloss").unwrap();
    s.cache_gloss(&lemma, "a better gloss").unwrap();
    assert_eq!(s.gloss(&lemma), "a better gloss");
    // A failure inside a transaction leaves nothing behind.
    let r: anyhow::Result<()> = s.transaction(|| {
        s.set_pref("half", "done")?;
        anyhow::bail!("stop")
    });
    assert!(r.is_err());
    assert!(s.pref("half").is_none());
}

// ---------------------------------------------------------------- the HTTP API

const SECRET: &str = "a-test-secret-that-is-long-enough-for-hs256";
const ISSUER: &str = "https://example.supabase.co/auth/v1";
/// A throwaway P-256 key, used only here.
const EC_PEM: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg6QTkVIE9/g6c9oMx\nu/J+8pkqxbnnoiYZh06G6OjXJYWhRANCAASuR2WQKdkwsnzyeJ7dw0xpk0fl1S7c\nHTFo2RZK+OBeF+6x6VmLGzVKP0jXPBys0dXQiXX8m5/y0CM1TSmNxoq8\n-----END PRIVATE KEY-----\n";

fn jwks() -> jsonwebtoken::jwk::JwkSet {
    serde_json::from_value(json!({"keys": [{
        "kty": "EC", "crv": "P-256", "alg": "ES256", "use": "sig", "kid": "test-key",
        "x": "rkdlkCnZMLJ88nie3cNMaZNH5dUu3B0xaNkWSvjgXhc", "y": "7rHpWYsbNUo_SNc8HKzR1dCJdfybn_LQIzVNKY3Girw",
    }]}))
    .unwrap()
}

fn claims(sub: &str, email: &str) -> Value {
    json!({"sub": sub, "email": email, "aud": "authenticated", "iss": ISSUER, "exp": paths::now() + 3600, "role": "authenticated",
           "user_metadata": {"email_verified": true}})
}

fn hs256(claims: &Value) -> String {
    jsonwebtoken::encode(&jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256), claims, &jsonwebtoken::EncodingKey::from_secret(SECRET.as_bytes())).unwrap()
}

fn es256(claims: &Value, kid: &str) -> String {
    let mut h = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::ES256);
    h.kid = Some(kid.into());
    jsonwebtoken::encode(&h, claims, &jsonwebtoken::EncodingKey::from_ec_pem(EC_PEM.as_bytes()).unwrap()).unwrap()
}

fn user_db() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lingua-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("user.db")
}

fn dev_app() -> Option<axum::Router> {
    let mut app = App::new(corpus()?, Backend::Sqlite(user_db()), None, Auth::Dev);
    app.probe_rate = Some(0.0);
    // Answers are checked by the stand-in for the model.
    app.grade_stub = true;
    Some(server::router(Arc::new(app), vec!["https://lingua.example".into()]))
}

fn supabase_app(allowed: Option<Vec<String>>) -> Option<axum::Router> {
    let auth = Supabase::new("https://example.supabase.co/", Some(SECRET.into()), allowed).with_keys(jwks());
    let app = App::new(corpus()?, Backend::Sqlite(user_db()), None, Auth::Supabase(auth));
    Some(server::router(Arc::new(app), vec![]))
}

async fn call(app: &axum::Router, method: &str, path: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value, axum::http::HeaderMap) {
    let mut req = Request::builder().method(method).uri(path).header("x-tz-offset", "60");
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())).unwrap(),
        None => req.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null), headers)
}

#[tokio::test]
async fn the_api_runs_a_whole_session_over_http() {
    let Some(app) = dev_app() else { return };
    let (st, v, _) = call(&app, "GET", "/api/health", None, None).await;
    assert_eq!((st, v["ok"].clone()), (StatusCode::OK, json!(true)));
    let (_, v, _) = call(&app, "GET", "/api/config", None, None).await;
    assert_eq!(v, json!({"auth": "dev", "ai": true}));
    let (_, v, _) = call(&app, "GET", "/api/today", None, None).await;
    assert_eq!((v["level"].clone(), v["cefr"]["band"].clone()), (json!(8.0), json!("Gradus II")), "a new learner starts at the bottom");
    let (st, v, _) = call(&app, "POST", "/api/settings", None, Some(json!({"level": 20.0, "practice_goal": 3, "explain_new": false}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["practice_goal"], 3);

    let (st, mut v, _) = call(&app, "POST", "/api/action", None, Some(json!({"type": "practise"}))).await;
    assert_eq!(st, StatusCode::OK);
    for _ in 0..3 {
        assert_eq!(phase(&v), "answering");
        call(&app, "POST", "/api/action", None, Some(json!({"type": "gloss", "word": 0}))).await;
        let (_, f, _) = call(&app, "POST", "/api/action", None, Some(json!({"type": "answer", "text": "an answer"}))).await;
        assert_eq!(phase(&f), "feedback");
        v = call(&app, "POST", "/api/action", None, Some(json!({"type": "next"}))).await.1;
    }
    assert_eq!(phase(&v), "summary");
    // The state is saved between requests, so it can be picked up elsewhere.
    let (_, again, _) = call(&app, "GET", "/api/state", None, None).await;
    assert_eq!(phase(&again), "summary");
    let (_, t, _) = call(&app, "GET", "/api/today", None, None).await;
    assert_eq!(t["today_count"], 3);
    let (_, w, _) = call(&app, "GET", "/api/words", None, None).await;
    let words = w["words"].as_array().unwrap();
    assert!(!words.is_empty());
    let lemma = words[0]["lemma"].as_str().unwrap().to_string();
    let (_, w2, _) = call(&app, "POST", "/api/words/known", None, Some(json!({"lemma": lemma}))).await;
    assert_eq!(w2["words"].as_array().unwrap().len(), words.len() - 1);
    for path in ["/api/skills", "/api/books", "/api/progress", "/api/settings", "/api/me"] {
        let (st, _, _) = call(&app, "GET", path, None, None).await;
        assert_eq!(st, StatusCode::OK, "{path}");
    }
    let (st, v, _) = call(&app, "POST", "/api/skills/toggle", None, Some(json!({"id": "case.dat", "list": "focus"}))).await;
    assert_eq!(st, StatusCode::OK);
    assert!(v["skills"].as_array().unwrap().iter().any(|s| s["id"] == "case.dat" && s["focus"] == true));
    // Starting again keeps the history but goes back to the bottom.
    let (st, v, _) = call(&app, "POST", "/api/level/reset", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(v["notice"].as_str().unwrap().contains("start of Gradus II"));
    let (_, t, _) = call(&app, "GET", "/api/today", None, None).await;
    assert_eq!((t["level"].clone(), t["year_total"].clone()), (json!(8.0), json!(3)));
    // Erasing removes everything.
    let (st, _, _) = call(&app, "POST", "/api/account/erase", None, None).await;
    assert_eq!(st, StatusCode::OK);
    let (_, t, _) = call(&app, "GET", "/api/today", None, None).await;
    assert_eq!(t["level"], 8.0);
    assert_eq!(t["year_total"], 0);
}

#[tokio::test]
async fn bad_requests_are_refused_with_plain_messages() {
    let Some(app) = dev_app() else { return };
    let (st, v, _) = call(&app, "GET", "/api/nowhere", None, None).await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert!(v["error"].is_string());
    let (st, _, _) = call(&app, "POST", "/api/action", None, Some(json!({"type": "explode"}))).await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY);
    let (st, _, _) = call(&app, "POST", "/api/skills/toggle", None, Some(json!({"id": "case.dat", "list": "sideways"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, _, _) = call(&app, "POST", "/api/skills/toggle", None, Some(json!({"id": "nope", "list": "focus"}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Actions that do not fit the moment change nothing.
    let (st, v, _) = call(&app, "POST", "/api/action", None, Some(json!({"type": "rate", "rating": 4}))).await;
    assert_eq!(st, StatusCode::OK);
    assert!(v["session"].is_null());
    let (_, v, _) = call(&app, "POST", "/api/action", None, Some(json!({"type": "probe", "choice": 99}))).await;
    assert!(v["session"].is_null());
}

#[tokio::test]
async fn only_listed_origins_get_cors_headers() {
    let Some(app) = dev_app() else { return };
    let ask = |origin: &'static str, method: &'static str| {
        let app = app.clone();
        async move {
            let req = Request::builder().method(method).uri("/api/health").header("origin", origin).body(Body::empty()).unwrap();
            app.oneshot(req).await.unwrap()
        }
    };
    let ok = ask("https://lingua.example", "GET").await;
    assert_eq!(ok.headers()["access-control-allow-origin"], "https://lingua.example");
    let pre = ask("https://lingua.example", "OPTIONS").await;
    assert_eq!(pre.status(), StatusCode::NO_CONTENT);
    assert!(pre.headers()["access-control-allow-headers"].to_str().unwrap().contains("authorization"));
    let other = ask("https://evil.example", "GET").await;
    assert!(other.headers().get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn sign_in_is_required_and_tokens_are_checked_properly() {
    let Some(app) = supabase_app(None) else { return };
    let uid = uuid::Uuid::new_v4().to_string();
    let good = claims(&uid, "a@example.com");

    let (st, v, _) = call(&app, "GET", "/api/today", None, None).await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    assert!(v["error"].as_str().unwrap().contains("Sign in"));
    // Health and config need no sign-in.
    assert_eq!(call(&app, "GET", "/api/health", None, None).await.0, StatusCode::OK);
    assert_eq!(call(&app, "GET", "/api/config", None, None).await.1["auth"], "supabase");

    // A token signed with the project's published key is accepted, as is the legacy shared secret.
    let (st, v, _) = call(&app, "GET", "/api/me", Some(&es256(&good, "test-key")), None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v, json!({"id": uid, "email": "a@example.com"}));
    assert_eq!(call(&app, "GET", "/api/me", Some(&hs256(&good)), None).await.0, StatusCode::OK);

    let mut expired = good.clone();
    expired["exp"] = json!(paths::now() - 3600);
    let mut wrong_aud = good.clone();
    wrong_aud["aud"] = json!("anon");
    let mut wrong_iss = good.clone();
    wrong_iss["iss"] = json!("https://other.supabase.co/auth/v1");
    let mut anonymous = good.clone();
    anonymous["is_anonymous"] = json!(true);
    let not_a_user = claims("not-a-uuid", "a@example.com");
    let forged = jsonwebtoken::encode(&jsonwebtoken::Header::new(jsonwebtoken::Algorithm::HS256), &good, &jsonwebtoken::EncodingKey::from_secret(b"some-other-secret")).unwrap();
    // "alg: none" and a token signed by a key the project never published.
    let unsigned = {
        use std::fmt::Write;
        let b64 = |v: &Value| {
            let raw = v.to_string();
            let mut out = String::new();
            // URL-safe base64 without padding, by hand, to avoid another dependency.
            const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            for chunk in raw.as_bytes().chunks(3) {
                let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
                for i in 0..=chunk.len() {
                    let _ = write!(out, "{}", T[((n >> (18 - 6 * i)) & 63) as usize] as char);
                }
            }
            out
        };
        format!("{}.{}.", b64(&json!({"alg": "none", "typ": "JWT"})), b64(&good))
    };
    for (name, token) in [
        ("expired", es256(&expired, "test-key")),
        ("wrong audience", es256(&wrong_aud, "test-key")),
        ("wrong issuer", es256(&wrong_iss, "test-key")),
        ("anonymous", es256(&anonymous, "test-key")),
        ("subject is not a user", es256(&not_a_user, "test-key")),
        ("forged secret", forged),
        ("unsigned", unsigned),
        ("garbage", "abc.def.ghi".to_string()),
    ] {
        let (st, _, _) = call(&app, "GET", "/api/me", Some(&token), None).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED, "{name}");
    }
}

#[tokio::test]
async fn the_allow_list_keeps_other_accounts_out_and_each_account_has_its_own_data() {
    let Some(app) = supabase_app(Some(vec!["Owner@Example.com".into(), "friend@example.com".into()])) else { return };
    let (owner, friend, stranger) = (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string());
    let t_owner = es256(&claims(&owner, "owner@example.com"), "test-key");
    let t_friend = es256(&claims(&friend, "friend@example.com"), "test-key");
    let (st, v, _) = call(&app, "GET", "/api/today", Some(&es256(&claims(&stranger, "stranger@example.com"), "test-key")), None).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert!(v["error"].as_str().unwrap().contains("not been given access"));
    // A token with no address at all is refused too.
    let mut no_email = claims(&stranger, "x");
    no_email.as_object_mut().unwrap().remove("email");
    assert_eq!(call(&app, "GET", "/api/today", Some(&es256(&no_email, "test-key")), None).await.0, StatusCode::FORBIDDEN);

    call(&app, "POST", "/api/settings", Some(&t_owner), Some(json!({"level": 40.0}))).await;
    let (_, a, _) = call(&app, "GET", "/api/today", Some(&t_owner), None).await;
    let (_, b, _) = call(&app, "GET", "/api/today", Some(&t_friend), None).await;
    assert_eq!(a["level"], 40.0);
    assert_eq!(b["level"], 8.0, "one account's level is not another's");
    call(&app, "POST", "/api/action", Some(&t_owner), Some(json!({"type": "practise"}))).await;
    let (_, s, _) = call(&app, "GET", "/api/state", Some(&t_friend), None).await;
    assert!(s["session"].is_null());
}

#[test]
fn the_daily_allowance_is_kept_with_the_learners_data_and_bursts_are_braked() {
    let Some((a, _)) = placed(0.0) else { return };
    let Some((b, _)) = placed(0.0) else { return };
    assert!(a.spend(2) && a.spend(2));
    assert!(!a.spend(2), "the third request of the day is refused");
    assert_eq!(a.calls_today(), 2);
    assert!(b.spend(2), "another learner has their own allowance");
    // It is stored, not held in memory: yesterday's count does not carry over, today's does.
    a.set_pref("ai_calls", "12345:99").unwrap();
    assert_eq!(a.calls_today(), 0);
    assert!(a.spend(2));
    // The clock the browser reports cannot be used to start a new day early.
    let Some((mut c, _)) = placed(0.0) else { return };
    assert!(c.spend(1));
    c.tz_offset = Some(14 * 3600);
    assert!(!c.spend(1));
    c.tz_offset = Some(-12 * 3600);
    assert!(!c.spend(1));
    assert_eq!(a.pref("ai_calls").unwrap().split(':').nth(1), Some("1"));

    let Some(path) = corpus() else { return };
    let mut app = App::new(path, Backend::Sqlite(user_db()), None, Auth::Dev);
    assert_eq!(app.daily_calls, 100);
    app.per_minute = 3;
    assert!(app.not_too_fast("u") && app.not_too_fast("u") && app.not_too_fast("u"));
    assert!(!app.not_too_fast("u"), "a fourth request within the minute is held back");
    assert!(app.not_too_fast("v"));
}

// ---------------------------------------------------------------- the tutor

use crate::tutor;

fn evidence(p: &tutor::Prepared) -> &str {
    &p.messages.last().unwrap().1
}

#[test]
fn the_tutor_gathers_examples_and_the_learners_record_for_a_question() {
    let Some((s, _)) = placed(0.0) else { return };
    let st = State::default();
    let p = tutor::prepare(&s, &st, "What is an ablative absolute and how do I spot one?", false);
    let e = evidence(&p);
    assert!(e.contains("<learner>") && e.contains("Level: 20 of 100"));
    assert!(e.contains("working through the basics"), "the pitch follows the level");
    assert!(e.contains("They are not in the middle of a sentence."));
    assert!(e.contains("<construction name=\"Ablative absolute\">"));
    assert!(!e.contains("<construction name=\"Ablative\">"), "the specific construction, not the bare case as well");
    assert!(!p.sources.is_empty() && p.sources.len() <= 8);
    assert!(p.sources.iter().enumerate().all(|(i, src)| src.n == i + 1), "passages are numbered from one");
    assert!(p.sources.iter().all(|src| src.translation.is_some()), "examples come with their translation");
    assert!(e.contains("<passage n=\"1\"") && e.contains("<analysis>"));
    assert_eq!(p.offers[0].label, "Drill: Ablative absolute");
    assert_eq!(p.offers[0].action, json!({"type": "drill", "skill": "syn.abl_absolute"}));
    assert!(p.system.contains("cite it by its number"));
    assert_eq!(p.messages.len(), 1, "no earlier turns yet");

    // Whole words only: the imperfect is not the perfect, and one construction can have two names.
    let e2 = tutor::prepare(&s, &st, "when do I use the imperfect?", false);
    assert!(evidence(&e2).contains("name=\"Imperfect\"") && !evidence(&e2).contains("name=\"Perfect\""));
    let e3 = tutor::prepare(&s, &st, "explain the future perfect", false);
    assert!(evidence(&e3).contains("name=\"Future perfect\"") && !evidence(&e3).contains("name=\"Future\""));
    let e4 = tutor::prepare(&s, &st, "how does indirect speech work?", false);
    assert!(evidence(&e4).contains("Indirect statement"));

    // A Latin word in quotes is looked up; ordinary English words are not mistaken for Latin.
    let w = tutor::prepare(&s, &st, "what does \"discipulus\" mean, and what case is more common?", false);
    let ew = evidence(&w);
    assert!(ew.contains("<word lemma=\"discipulus\""));
    assert!(!ew.contains("lemma=\"mos\"") && !ew.contains("lemma=\"casus\""), "'more' and 'case' are English here");
    assert!(w.sources.iter().any(|src| src.latin.contains("discipul")));
    assert!(w.offers.iter().any(|o| o.action == json!({"type": "word", "text": "discipulus"})));

    // Nothing found: the model is told so rather than left to bluff.
    let none = tutor::prepare(&s, &st, "how long should I study each day?", false);
    assert!(evidence(&none).contains("None were found"));
    assert!(none.sources.is_empty() && none.offers.is_empty());
}

#[test]
fn the_tutor_gives_hints_not_answers_while_a_sentence_is_being_translated() {
    let Some((s, r)) = placed(0.0) else { return };
    act(&s, r, Action::Practise);
    let st = State::load(&s);
    let ex = st.session.as_ref().unwrap().ex.clone().unwrap();
    // A longer word, so that it is not also the name of a construction (ut, cum).
    let word = ex.words.iter().find(|w| w.form.len() >= 5).unwrap_or(&ex.words[0]).clone();
    let p = tutor::prepare(&s, &st, &format!("what does {} mean?", word.form), false);
    let e = evidence(&p);
    assert!(e.contains("STILL WORKING"));
    assert_eq!(p.sources[0].latin, ex.text);
    assert!(p.sources[0].translation.is_none(), "the translation is not sent to the browser yet");
    assert!(e.contains(&format!("<word lemma=\"{}\"", word.lemma)), "a word from the sentence is recognised without quotes");
    assert!(e.contains("withheld"), "its meaning is withheld from the notes");
    assert_eq!(p.sources.len(), 1, "and no example sentences give it away");
    assert!(p.offers.is_empty());
    assert_eq!(tutor::suggestions(&s, &st)[0], "Give me a hint without the answer");

    // Once answered, the tutor sees what they wrote and may explain in full.
    answered(&s, r, 2, vec![]);
    let st = State::load(&s);
    let p = tutor::prepare(&s, &st, "why does it mean that?", false);
    let e = evidence(&p);
    assert!(!e.contains("STILL WORKING"));
    assert!(e.contains("They translated passage 1 as: \"an answer\"."));
    assert_eq!(p.sources[0].translation.as_deref(), Some(ex.reference.as_str()));
    assert_eq!(tutor::suggestions(&s, &st)[0], "Explain the grammar of this sentence");
    // The record shows the word they stumbled on, if any, and their attempts.
    assert!(e.contains("Sentences translated so far: 1."));
}

#[test]
fn the_tutor_fetches_a_verse_named_in_a_question_and_says_more_on_its_own_page() {
    let Some(s) = store() else { return };
    let st = State::default();
    let cites = |q: &str| tutor::verses_named(&s, q).into_iter().map(|e| e.citation).collect::<Vec<_>>();
    let all = |q: &str, start: &str| {
        let c = cites(q);
        assert!(!c.is_empty() && c.len() <= 4 && c.iter().all(|x| x.starts_with(start)), "{q}: {c:?}");
    };
    all("Can you explain John 3:16 to me?", "John 3:16");
    all("what is going on in Rom 8.28?", "Romans 8:28");
    all("(1 Cor 13:4-5)", "1 Corinthians 13:");
    all("read Mark 1 with me", "Mark 1:");
    all("Matt. 5:3", "Matthew 5:3");
    // A number after an ordinary word is not a verse, and a book needs its chapter.
    for q in ["the 3 cases", "what are the 5 declensions?", "tell me about John", "is 1 the nominative?"] {
        assert!(cites(q).is_empty(), "{q}: {:?}", cites(q));
    }
    // The verse is put in front of the tutor, first, with its translation.
    let p = tutor::prepare(&s, &st, "Take me through John 3:16", true);
    assert!(p.sources[0].citation.starts_with("John 3:16") && p.sources[0].translation.is_some());
    assert!(p.messages.last().unwrap().1.contains("note=\"the verse asked about\""));
    // On its own page the tutor is given room; beside a text it is brief.
    assert!(p.system.contains("the tutor's own page") && !p.system.contains("about 150 words"));
    let brief = tutor::prepare(&s, &st, "Take me through John 3:16", false);
    assert!(brief.system.contains("about 150 words") && !brief.system.contains("the tutor's own page"));
}

#[test]
fn the_tutor_reads_along_with_a_passage() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    act(&s, r, Action::Read { book_id: Some(book) });
    let st = State::load(&s);
    let p = tutor::prepare(&s, &st, "help me with the second sentence", false);
    assert!(evidence(&p).contains("STILL READING"));
    assert_eq!(p.sources.len(), 4, "every sentence of the passage is in front of the tutor");
    assert!(p.sources.iter().all(|src| src.translation.is_none()));
    assert!(tutor::suggestions(&s, &st)[0].contains("hint"));
}

#[test]
fn only_real_citations_are_kept_and_the_conversation_is_remembered() {
    assert_eq!(tutor::cited("See [2] and [1, 3]; not [x], [], or [two]. Also [99] and [2] again."), vec![2, 1, 3, 99]);
    assert!(tutor::cited("No citations here, even with brackets [like this].").is_empty());

    let Some((s, _)) = placed(0.0) else { return };
    let mut st = State::default();
    let p = tutor::prepare(&s, &st, "What is an ablative absolute?", false);
    let given = p.sources.len();
    assert!(given >= 2);
    tutor::record(&s, &mut st, "What is an ablative absolute?", "  A noun and participle in the ablative [2]. It stands apart [99].  ", p.sources, p.offers);
    let turn = &st.tutor[0];
    assert_eq!(turn.a, "A noun and participle in the ablative [2]. It stands apart [99].");
    assert_eq!(turn.sources.len(), 1, "only the passage that exists and was cited: {given} were given");
    assert_eq!(turn.sources[0].n, 2);
    assert_eq!(turn.offers[0].label, "Drill: Ablative absolute");

    // A follow-up carries the earlier exchange as it was said, and what the last answer
    // rested on is put in front of the tutor again: "another" is another of that.
    let next = tutor::prepare(&s, &st, "Give me another example", false);
    assert_eq!(next.messages.len(), 3);
    assert!(next.sources.iter().any(|x| x.citation == turn.sources[0].citation), "the passage just cited is still to hand");
    assert!(next.messages[2].1.contains("note=\"cited in your last answer\""));
    assert_eq!(next.messages[0], ("user".to_string(), "What is an ablative absolute?".to_string()));
    assert_eq!(next.messages[1].0, "assistant");
    assert!(next.messages[2].1.ends_with("<question>Give me another example</question>"));

    // The conversation is capped, the model is sent only the last few turns, and it is saved.
    for i in 0..40 {
        tutor::record(&s, &mut st, &format!("q{i}"), "a", vec![], vec![]);
    }
    assert_eq!(st.tutor.len(), 30);
    assert_eq!(st.tutor.last().unwrap().q, "q39");
    assert_eq!(tutor::prepare(&s, &st, "more", false).messages.len(), 17);
    st.save(&s).unwrap();
    assert_eq!(State::load(&s).tutor.len(), 30);
    let v = tutor::view(&s, &State::load(&s), false, 7);
    assert_eq!(v["turns"].as_array().unwrap().len(), 30);
    assert_eq!(v["ai"], false);
    assert_eq!(v["remaining"], 7);
    assert!(v["context"]["label"].is_null() && v["context"]["hints_only"] == false);
    assert!(v["suggestions"].as_array().unwrap().iter().any(|q| q == "What should I work on next?"));

    // Every answer is logged, and feedback is attached to its log row.
    assert_eq!(s.scalar("SELECT count(*) FROM tutor_log WHERE user_id=?1", vec![]), 41);
    let last = st.tutor.last().unwrap().id;
    assert!(last > 0);
    assert!(tutor::feedback(&s, &mut st, last, Some(false)));
    assert_eq!(st.tutor.last().unwrap().helpful, Some(false));
    assert_eq!(s.scalar("SELECT helpful FROM tutor_log WHERE user_id=?1 AND id=?2", vals![last]), 0);
    assert!(tutor::feedback(&s, &mut st, last, Some(true)));
    assert_eq!(s.scalar("SELECT helpful FROM tutor_log WHERE user_id=?1 AND id=?2", vals![last]), 1);
    assert!(!tutor::feedback(&s, &mut st, 987_654, Some(true)), "an answer that is not in the conversation");
}

#[tokio::test]
async fn the_tutor_api_explains_itself_when_there_is_no_model() {
    let Some(app) = dev_app() else { return };
    let (st, v, _) = call(&app, "GET", "/api/tutor", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["ai"], false);
    assert!(v["turns"].as_array().unwrap().is_empty());
    assert!(v["suggestions"].as_array().unwrap().len() >= 2);
    let (st, v, _) = call(&app, "POST", "/api/tutor", None, Some(json!({"question": "What is the dative?"}))).await;
    assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
    assert!(v["error"].as_str().unwrap().contains("needs the model"));
    let (st, _, _) = call(&app, "POST", "/api/tutor", None, Some(json!({"question": "   "}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    let (st, v, _) = call(&app, "POST", "/api/tutor/clear", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(v["turns"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn reading_preferences_are_kept_with_the_account_and_only_offered_choices_are_stored() {
    let Some(c) = corpus() else { return };
    let app = server::router(Arc::new(App::new(c, Backend::Sqlite(user_db()), None, Auth::Dev)), vec![]);
    let (_, v, _) = call(&app, "GET", "/api/settings", None, None).await;
    assert!(v["reading"].is_null(), "nothing chosen yet");
    let (st, v, _) = call(&app, "POST", "/api/settings", None, Some(json!({"reading": {"font": "lora", "size": "xl", "spacing": "loose", "weight": "medium"}}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["reading"], json!({"font": "lora", "size": "xl", "spacing": "loose", "weight": "medium", "punctuation": "on", "macrons": "off", "audio": "off"}));
    // Something that was never offered falls back to the default for that choice alone.
    let (_, v, _) = call(&app, "POST", "/api/settings", None, Some(json!({"reading": {"font": "comic", "size": "l", "spacing": 3}}))).await;
    assert_eq!(v["reading"], json!({"font": "garamond", "size": "l", "spacing": "normal", "weight": "regular", "punctuation": "on", "macrons": "off", "audio": "off"}));
    // The newer choices are stored the same way, and only the values on offer.
    let (_, v, _) = call(&app, "POST", "/api/settings", None, Some(json!({"reading": {"size": "l", "punctuation": "off", "macrons": "on", "audio": "loud"}}))).await;
    assert_eq!((v["reading"]["punctuation"].clone(), v["reading"]["macrons"].clone(), v["reading"]["audio"].clone()), (json!("off"), json!("on"), json!("off")));
    // Saving another setting leaves it alone.
    let (_, v, _) = call(&app, "POST", "/api/settings", None, Some(json!({"practice_goal": 10}))).await;
    assert_eq!(v["reading"]["size"], "l");
}

#[tokio::test]
async fn the_tutor_api_answers_streams_and_takes_feedback() {
    let Some(c) = corpus() else { return };
    let mut app = App::new(c, Backend::Sqlite(user_db()), None, Auth::Dev);
    app.tutor_stub = Some("It is a noun and a participle in the ablative [1]. Compare [9].".into());
    app.daily_calls = 3;
    let app = server::router(Arc::new(app), vec![]);
    call(&app, "POST", "/api/settings", None, Some(json!({"level": 20.0}))).await;
    let (_, v, _) = call(&app, "GET", "/api/tutor", None, None).await;
    assert_eq!((v["ai"].clone(), v["remaining"].clone()), (json!(true), json!(3)));

    // The whole answer at once: citations are checked against what was gathered.
    let (st, v, _) = call(&app, "POST", "/api/tutor", None, Some(json!({"question": "What is an ablative absolute?"}))).await;
    assert_eq!(st, StatusCode::OK);
    let turn = &v["turns"][0];
    assert_eq!(turn["a"], "It is a noun and a participle in the ablative [1]. Compare [9].");
    assert_eq!(turn["sources"].as_array().unwrap().len(), 1, "passage 9 was never given, so it is not offered");
    assert_eq!(turn["sources"][0]["n"], 1);
    assert_eq!(turn["offers"][0]["label"], "Drill: Ablative absolute");
    assert_eq!(v["remaining"], 2);
    let id = turn["id"].as_i64().unwrap();

    // Streamed: pieces as they come, then the conversation.
    let req = Request::builder().method("POST").uri("/api/tutor/stream").header("content-type", "application/json").body(Body::from(json!({"question": "And the dative?"}).to_string())).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers()["content-type"].to_str().unwrap().starts_with("text/event-stream"));
    // Nothing in between may compress (and so hold back) the stream.
    assert!(res.headers()["cache-control"].to_str().unwrap().contains("no-transform"));
    let body = String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    // First, what was found for the question; only then the answer.
    let events: Vec<&str> = body.split("\n\n").filter(|e| e.starts_with("event: ")).collect();
    assert!(events[0].starts_with("event: status"), "the first event says what was found: {}", events[0]);
    let status: Value = serde_json::from_str(events[0].lines().find_map(|l| l.strip_prefix("data: ")).unwrap()).unwrap();
    assert_eq!(status["stage"], "found");
    assert!(status["passages"].as_array().unwrap().iter().all(|p| p["citation"].is_string() && p["n"].is_number()));
    assert!(events[1].starts_with("event: delta"));
    let deltas: String = body
        .split("\n\n")
        .filter(|e| e.starts_with("event: delta"))
        .filter_map(|e| e.lines().find_map(|l| l.strip_prefix("data: ")))
        .map(|d| serde_json::from_str::<Value>(d).unwrap()["text"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(deltas, "It is a noun and a participle in the ablative [1]. Compare [9].");
    let done = body.split("\n\n").find(|e| e.starts_with("event: done")).expect("a done event");
    let view: Value = serde_json::from_str(done.lines().find_map(|l| l.strip_prefix("data: ")).unwrap()).unwrap();
    assert_eq!(view["turns"].as_array().unwrap().len(), 2);
    assert_eq!(view["turns"][1]["q"], "And the dative?");

    // Feedback is kept; an unknown answer is refused.
    let (st, v, _) = call(&app, "POST", "/api/tutor/feedback", None, Some(json!({"id": id, "helpful": true}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["turns"][0]["helpful"], true);
    let (st, _, _) = call(&app, "POST", "/api/tutor/feedback", None, Some(json!({"id": 424242, "helpful": true}))).await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // The daily allowance applies to the tutor, and a refused question is not recorded.
    call(&app, "POST", "/api/tutor", None, Some(json!({"question": "third"}))).await;
    let (st, v, _) = call(&app, "POST", "/api/tutor", None, Some(json!({"question": "fourth"}))).await;
    assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
    assert!(v["error"].as_str().unwrap().contains("allowance"));
    let (_, v, _) = call(&app, "GET", "/api/tutor", None, None).await;
    assert_eq!(v["turns"].as_array().unwrap().len(), 3);
    assert_eq!(v["remaining"], 0);
}

// ---------------------------------------------------------------- scoring

#[test]
fn a_miss_with_no_named_cause_blames_the_likeliest_skills_not_every_skill_equally() {
    let Some((s, _)) = placed(0.0) else { return };
    // The learner is reliably good at the genitive and has a poor record on the subjunctive.
    for _ in 0..8 {
        learner::record_skill(&s, "case.gen", 1.0, 1.0).unwrap();
    }
    for _ in 0..4 {
        learner::record_skill(&s, "mood.subjunctive", 0.0, 1.0).unwrap();
    }
    let skills = vec!["case.gen".to_string(), "mood.subjunctive".to_string(), "tense.perfect".to_string()];
    let bad = |v: &[(String, f64, f64)], id: &str| v.iter().find(|x| x.0 == id).map(|x| (1.0 - x.1) * x.2).unwrap_or(0.0);
    let ok = |v: &[(String, f64, f64)], id: &str| v.iter().find(|x| x.0 == id).map(|x| x.1 * x.2).unwrap_or(0.0);

    let miss = learner::attribute(&s, &skills, 0.1, false);
    assert!(bad(&miss, "mood.subjunctive") > 4.0 * bad(&miss, "case.gen"), "the weak, harder skill takes most of the blame");
    assert!(bad(&miss, "mood.subjunctive") > bad(&miss, "tense.perfect"));
    let total: f64 = skills.iter().map(|k| bad(&miss, k)).sum();
    assert!((total - 0.45).abs() < 1e-9, "the blame for one miss is shared out, not multiplied: {total}");

    // Unknown words were involved: half the blame goes to vocabulary.
    let vocab = learner::attribute(&s, &skills, 0.1, true);
    let total: f64 = skills.iter().map(|k| bad(&vocab, k)).sum();
    assert!((total - 0.225).abs() < 1e-9);

    // A clean success is evidence for every skill in the sentence, and no blame at all.
    let hit = learner::attribute(&s, &skills, 1.0, false);
    assert!(skills.iter().all(|k| (ok(&hit, k) - 0.5).abs() < 1e-9 && bad(&hit, k) == 0.0));
    assert!(learner::attribute(&s, &[], 0.0, false).is_empty());

    // One such miss does not knock a strong skill down, and it is not logged against
    // it as a repeated error; the weak skill's miss is logged.
    let before = s.skill_states()["case.gen"];
    for (k, c, w) in &miss {
        learner::record_skill(&s, k, *c, *w).unwrap();
    }
    let after = s.skill_states()["case.gen"];
    assert_eq!(learner::status(after.ok, after.bad), learner::Status::Strong);
    assert!(after.bad - before.bad < 0.05);
    let logged = |id: &str| s.scalar("SELECT count(*) FROM skill_events WHERE user_id=?1 AND skill=?2 AND credit < 0.5", vals![id]);
    assert_eq!(logged("case.gen"), 0);
    assert_eq!(logged("mood.subjunctive"), 5, "four graded misses and this one");
}

#[test]
fn a_right_answer_moves_the_level_and_skills_get_a_score() {
    let Some((graded, r)) = placed(0.0) else { return };
    act_ai(&graded, r, Action::Practise);
    let (job, _) = act_ai(&graded, r, Action::Answer { text: "an answer".into() });
    let Some(Job::Grade { seq, ex, .. }) = job else { panic!() };
    complete(&graded, r, Done::Graded { seq, res: Ok(grade(100, &ex.skills, false)) });
    assert!(graded.ability().unwrap() > 20.0);

    // Skills carry a 0-100 score once there is evidence, and none before.
    let v = Engine::new(&graded, false).progress();
    let rows = v["skills"].as_array().unwrap();
    assert!(rows.iter().any(|x| x["mastery"].is_null()), "untouched skills have no score");
    if !ex.skills.is_empty() {
        let id = ex.skills[0].clone();
        let row = |v: &Value| v["skills"].as_array().unwrap().iter().find(|x| x["id"] == id.as_str()).unwrap().clone();
        assert!(row(&v)["mastery"].is_null(), "one answer is not yet a score");
        learner::record_skill(&graded, &id, 1.0, 1.0).unwrap();
        learner::record_skill(&graded, &id, 1.0, 1.0).unwrap();
        let m = row(&Engine::new(&graded, false).progress())["mastery"].as_f64().unwrap();
        assert!((50.0..80.0).contains(&m), "three right answers give a cautious score, not 100: {m}");
    }
}

#[test]
fn a_band_needs_level_vocabulary_grammar_and_reading_and_does_not_come_and_go() {
    let Some(s) = store() else { return };
    let placed = |level: f64| {
        s.place(level).unwrap();
        learner::cefr(&s)
    };
    let at = |level: f64| {
        s.set_ability(level).unwrap();
        learner::cefr(&s)
    };
    let read = |n: usize, difficulty: f64, lookups: usize, right: f64, eased: bool| {
        for _ in 0..n {
            learner::record_reading(&s, 1, difficulty, &learner::Reading { sentences: 6, followed: 6, words: 60, lookups, asked: 2, right, again: false, eased, secs: None }).unwrap();
        }
    };
    assert_eq!(placed(5.0).band, "Gradus I");
    let a1 = placed(20.0);
    assert_eq!((a1.band, a1.name, a1.next), ("Gradus II", "Beginner", Some("Gradus III")));
    assert!(a1.provisional, "before any graded work it only reflects placement");
    assert!(a1.progress > 0.8 && a1.progress < 0.9, "20 is most of the way from 8 to 22: {}", a1.progress);
    assert!(a1.needs.iter().any(|n| n.starts_with("Level: you are at 20; Gradus III starts at 22")));
    assert_eq!(a1.checks.iter().map(|c| c.kind).collect::<Vec<_>>(), ["level", "vocabulary", "reading"], "what Gradus III asks for");

    // From there the level is not enough on its own. The common words must not keep being
    // looked up, and the band has to have been shown in reading.
    {
        let mut st = s.corpus.prepare("SELECT lemma FROM lemmas WHERE rank <= 300").unwrap();
        let lemmas: Vec<String> = st.query_map([], |r| r.get(0)).unwrap().flatten().collect();
        for l in lemmas {
            learner::lapse_lemma(&s, &l).unwrap();
        }
    }
    let held = at(40.0);
    assert_eq!((held.band, held.held, held.progress), ("Gradus II", true, 0.95), "the bar stops just short while something is wanted");
    assert!(held.needs.iter().any(|n| n.starts_with("Vocabulary: the words you know cover")), "{:?}", held.needs);
    assert!(held.needs.iter().any(|n| n.starts_with("Reading: 0 of 3 passages read with their questions")), "{:?}", held.needs);
    let learn = |upto: i64| {
        let mut st = s.corpus.prepare("SELECT lemma FROM lemmas WHERE rank <= ?1").unwrap();
        let lemmas: Vec<String> = st.query_map([upto], |r| r.get(0)).unwrap().flatten().collect();
        for l in lemmas {
            s.mark_known(&l).unwrap();
        }
    };
    learn(500);
    // Passages read in the easier version first do not show it; nor do ones full of look-ups.
    read(3, 20.0, 0, 2.0, true);
    assert_eq!(at(40.0).band, "Gradus II");
    read(3, 20.0, 12, 2.0, false);
    let many = at(40.0);
    assert!(many.band == "Gradus II" && many.needs.iter().any(|n| n.contains("words in a hundred looked up")), "{:?}", many.needs);
    read(5, 20.0, 2, 2.0, false);
    let a2 = at(40.0);
    assert_eq!((a2.band, a2.held), ("Gradus III", false));
    assert!(a2.can.contains("John"));

    // Gradus IV asks for its grammar too, and for reading as hard as Gradus IV reading is.
    let held = at(62.0);
    assert_eq!((held.band, held.held), ("Gradus III", true));
    assert!(held.needs.iter().any(|n| n.starts_with("Not enough evidence yet on:")), "{:?}", held.needs);
    assert!(held.needs.iter().any(|n| n.starts_with("Reading: 0 of 3 passages of Gradus IV difficulty")), "{:?}", held.needs);
    assert_eq!(held.checks.iter().map(|c| (c.kind, c.met)).collect::<Vec<_>>(), [("level", true), ("vocabulary", true), ("grammar", false), ("reading", false)]);
    learn(1200);
    for id in ["case.gen", "case.dat", "case.abl", "tense.imperfect", "tense.perfect", "mood.subjunctive", "mood.participle"] {
        for _ in 0..6 {
            learner::record_skill(&s, id, 1.0, 1.0).unwrap();
        }
    }
    assert_eq!(at(62.0).band, "Gradus III", "the grammar is there, the reading is not");
    read(5, 40.0, 1, 1.0, false);
    let low = at(62.0);
    assert!(low.band == "Gradus III" && low.needs.iter().any(|n| n.contains("of the questions on your last passages answered")), "{:?}", low.needs);
    read(5, 40.0, 1, 2.0, false);
    let b1 = at(62.0);
    assert_eq!((b1.band, b1.held), ("Gradus IV", false));

    // Once reached, a band is steady. The level slipping under its start does not take it
    // away, nor does one piece of grammar going wrong: those change what is asked for next.
    let slipped = at(39.0);
    assert_eq!((slipped.band, slipped.progress), ("Gradus IV", 0.0));
    for _ in 0..12 {
        learner::record_skill(&s, "case.dat", 0.0, 1.0).unwrap();
    }
    assert_eq!(at(45.0).band, "Gradus IV");
    // Well below, it goes: the level has plainly moved.
    assert_eq!(at(36.0).band, "Gradus III");
    // And it comes back only when everything Gradus IV asks for is in place again.
    let back = at(62.0);
    assert_eq!(back.band, "Gradus III");
    assert!(back.needs.iter().any(|n| n == "These are still weak: dative"), "{:?}", back.needs);

    // A learner who says where they are is shown that band, on trust, until their work says otherwise.
    assert_eq!(placed(62.0).band, "Gradus IV");
    // The text cannot show more than Gradus V, however high the level.
    let top = placed(100.0);
    assert_eq!((top.band, top.next), ("Gradus V", None));
    assert!(top.needs.is_empty() && top.checks.is_empty());
    let v = Engine::new(&s, false).today(&State::default());
    assert_eq!(v["cefr"]["band"], "Gradus V");
    assert_eq!(Engine::new(&s, false).progress()["cefr"]["name"], "Upper intermediate");
}

#[test]
fn each_kind_of_work_moves_the_level_by_what_it_is_worth() {
    let Some((s, r)) = placed(0.0) else { return };
    // The same result on the same sentence, in each kind of session.
    let ex = s.load(Source::Vulgate, select::near(&s, 30.0, &[]).unwrap()).unwrap();
    let moved = |mode: &str| {
        s.set_ability(30.0).unwrap();
        let out = learner::Outcome { score: 1.0, counted: true, evidence: 1.0, ..Default::default() };
        learner::apply(&s, &ex, mode, "", "", &out).unwrap().after - 30.0
    };
    let full = moved("adaptive");
    assert!(full > 0.5, "{full}");
    assert!((moved("readthrough") - full).abs() < 1e-6);
    assert!((moved("passage") / full - 0.7).abs() < 0.02, "{}", moved("passage") / full);
    assert!((moved("review") / full - 0.5).abs() < 0.02 && (moved("drill") / full - 0.5).abs() < 0.02 && (moved("contrast") / full - 0.5).abs() < 0.02);
    assert_eq!(moved("compose"), 0.0);
    // Reading is what the level is a level of: a passage followed, with nothing looked up,
    // moves it as a sentence does, half as far on a single question, and less with look-ups.
    let read = |asked: usize, lookups: usize| {
        s.set_ability(30.0).unwrap();
        let r = learner::Reading { sentences: 6, followed: 6, words: 60, lookups, asked, right: asked as f64, again: false, eased: false, secs: None };
        learner::apply_reading(&s, 30.0, &r).unwrap().1 - 30.0
    };
    assert!(read(2, 0) > 0.4 * full && read(2, 0) <= full, "{} against {full}", read(2, 0));
    assert!((read(1, 0) / read(2, 0) - 0.5).abs() < 0.02);
    assert!(read(2, 6) < read(2, 0));
    // The progress page says the same, from the same place.
    let p = Engine::new(&s, false).progress();
    let said = p["influence"].as_array().unwrap();
    assert!(said.len() >= 6 && said.iter().all(|x| x["what"].is_string() && x["share"].is_string() && x["why"].is_string()));
    let _ = r;
}

#[test]
fn a_second_try_and_a_skip_say_nothing_new_but_looked_up_words_are_kept() {
    let Some((s, r)) = placed(0.0) else { return };
    act(&s, r, Action::Practise);
    answered(&s, r, 1, vec![]);
    let skills_before: Vec<(String, f64, f64)> = {
        let mut v: Vec<_> = s.skill_states().into_iter().map(|(k, st)| (k, st.ok, st.bad)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    let vocab_before = s.scalar("SELECT CAST(coalesce(sum(ok) * 100, 0) AS BIGINT) FROM vocab WHERE user_id=?1", vec![]);
    let events_before = s.scalar("SELECT count(*) FROM skill_events WHERE user_id=?1", vec![]);
    let level = s.ability().unwrap();
    // Three tries at the same sentence after seeing the answer, each rated "Fully".
    for _ in 0..3 {
        act(&s, r, Action::Retry);
        answered(&s, r, 4, vec![]);
    }
    let skills_after: Vec<(String, f64, f64)> = {
        let mut v: Vec<_> = s.skill_states().into_iter().map(|(k, st)| (k, st.ok, st.bad)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    };
    assert_eq!(skills_before, skills_after, "retries add no skill evidence");
    assert_eq!(s.scalar("SELECT CAST(coalesce(sum(ok) * 100, 0) AS BIGINT) FROM vocab WHERE user_id=?1", vec![]), vocab_before, "nor word credit");
    assert_eq!(s.scalar("SELECT count(*) FROM skill_events WHERE user_id=?1", vec![]), events_before);
    assert_eq!(s.ability().unwrap(), level);
    assert_eq!(s.scalar("SELECT count(*) FROM attempts WHERE user_id=?1", vec![]), 4, "they are still recorded");
    assert_eq!(s.done_today("adaptive"), 1);

    // A sentence skipped after a lookup and an "unsure" mark still stores both words.
    act(&s, r, Action::Next);
    let st = State::load(&s);
    let ex = st.session.as_ref().unwrap().ex.clone().unwrap();
    let before = s.lemmas_tracked();
    act(&s, r, Action::Gloss { word: 0 });
    act(&s, r, Action::Unsure { word: ex.words.len() - 1 });
    let attempts = s.scalar("SELECT count(*) FROM attempts WHERE user_id=?1", vec![]);
    act(&s, r, Action::Skip);
    let expected = if ex.words[0].lemma == ex.words[ex.words.len() - 1].lemma { 1 } else { 2 };
    // Unless a word is too rare to be worth reviewing.
    let kept = s.lemmas_tracked() - before;
    assert!(kept <= expected && (kept >= 1 || s.rare(&ex.words[0].lemma)));
    assert!(s.tracked_words().iter().any(|w| w.lemma == ex.words[0].lemma) || s.rare(&ex.words[0].lemma));
    assert_eq!(s.scalar("SELECT count(*) FROM attempts WHERE user_id=?1", vec![]), attempts, "a skip is not an attempt");
}

#[test]
fn mostly_right_is_a_good_review_and_only_misses_and_hints_enter_the_queue() {
    assert_eq!(learner::rating_for(0.75, 0), Rating::Good, "a self-rated 'Mostly' is a good review");
    assert_eq!(learner::rating_for(0.70, 1), Rating::Hard);
    let Some((s, r)) = placed(0.0) else { return };
    let queued = || s.scalar("SELECT count(*) FROM review WHERE user_id=?1", vec![]);
    act(&s, r, Action::Practise);
    answered(&s, r, 3, vec![]);
    assert_eq!(queued(), 0, "'Mostly' without help does not queue the sentence");
    act(&s, r, Action::Next);
    act(&s, r, Action::Gloss { word: 0 });
    answered(&s, r, 4, vec![]);
    assert_eq!(queued(), 1, "a sentence that needed a lookup does");
    act(&s, r, Action::Next);
    answered(&s, r, 2, vec![]);
    assert_eq!(queued(), 2, "and so does a miss");
    // Something due later today already counts as due.
    s.ux("UPDATE review SET due = ?2 WHERE user_id=?1", vals![s.day_end() - 60]).unwrap();
    assert_eq!(s.reviews_due().len(), 2);
    s.ux("UPDATE review SET due = ?2 WHERE user_id=?1", vals![s.day_end() + 60]).unwrap();
    assert!(s.reviews_due().is_empty());
}

#[test]
fn practice_aims_for_about_four_in_five_and_never_serves_a_repeated_text() {
    let Some((s, _)) = placed(0.0) else { return };
    s.set_ability(50.0).unwrap();
    let mut seen = Vec::new();
    let mut total = 0.0;
    for _ in 0..40 {
        let id = select::pick_adaptive(&s, &seen).unwrap();
        seen.push(id);
        total += learner::expected(50.0, s.load(Source::Vulgate, id).unwrap().difficulty);
    }
    let mean = total / 40.0;
    assert!((0.74..0.9).contains(&mean), "expected success should be about 0.8, got {mean:.2}");
    let repeats = s.duplicate_ids();
    assert!(repeats.len() > 300, "the corpus has many repeated sentences: {}", repeats.len());
    assert!(seen.iter().all(|id| !repeats.contains(id)));
    let first: i64 = s.corpus.query_row("SELECT min(id) FROM sentences WHERE text = 'et ait illis'", [], |r| r.get(0)).unwrap();
    assert!(!repeats.contains(&first), "the first of each repeated text is kept");
}

#[test]
fn a_lost_reply_does_not_leave_the_learner_stuck() {
    let Some((s, r)) = placed(0.0) else { return };
    let e = Engine::new(&s, true);
    // Grading that never comes back gives the sentence back, answer kept, once it has waited long enough.
    act_ai(&s, r, Action::Practise);
    act_ai(&s, r, Action::Answer { text: "an answer".into() });
    let mut st = State::load(&s);
    e.expire(&mut st);
    assert_eq!(st.session.as_ref().unwrap().phase, crate::engine::Phase::Grading, "a fresh wait is left alone");
    st.session.as_mut().unwrap().waiting_since -= 301;
    e.expire(&mut st);
    let sess = st.session.as_ref().unwrap();
    assert_eq!(sess.phase, crate::engine::Phase::Answering);
    assert_eq!(sess.answer, "an answer");
    assert!(sess.error.as_deref().unwrap().contains("did not answer in time"));
    st.save(&s).unwrap();
    act(&s, r, Action::Close);

    // A passage whose questions were refused, or never arrive, goes to marking by hand.
    let book = s.books().unwrap()[0].id;
    let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    let job = job.unwrap();
    let mut st = State::load(&s);
    e.refuse(&mut st, &job);
    assert!(matches!(st.passage.as_ref().unwrap().questions, Some(Err(_))));
    st.save(&s).unwrap();
    let (_, v) = act_ai(&s, r, Action::PProceed);
    assert_eq!(v["passage"]["phase"], "mark");
    act(&s, r, Action::Close);
    act_ai(&s, r, Action::Read { book_id: Some(book) });
    act_ai(&s, r, Action::PProceed);
    let mut st = State::load(&s);
    assert!(st.passage.as_ref().unwrap().waiting);
    st.passage.as_mut().unwrap().since -= 301;
    e.expire(&mut st);
    assert_eq!(st.passage.as_ref().unwrap().phase, crate::engine::PPhase::Mark);

    // An old compose reply does not start a session for a newer request.
    let mut st = State::default();
    let Some(Job::Compose { seq: first, .. }) = e.act(&mut st, Action::Compose { topic: "one".into() }).unwrap() else { panic!() };
    e.act(&mut st, Action::CancelWait).unwrap();
    let Some(Job::Compose { seq: second, .. }) = e.act(&mut st, Action::Compose { topic: "two".into() }).unwrap() else { panic!() };
    assert!(second > first);
    e.complete(&mut st, Done::Composed { seq: first, topic: "one".into(), res: Err("late".into()) });
    assert!(st.composing && st.notice.is_none(), "the late reply is ignored");
}

#[test]
fn a_correction_after_a_miss_is_checked_against_the_tutors_version() {
    let Some((s, r)) = placed(0.0) else { return };
    act(&s, r, Action::Practise);
    answered(&s, r, 1, vec![]);
    let (_, v) = act(&s, r, Action::Next);
    assert_eq!(phase(&v), "fix");
    assert_eq!(v["session"]["fix"]["whole"], true, "with no single error named, the whole sentence is done again");
    let (_, v) = act(&s, r, Action::Fix { text: "x".repeat(5000) });
    assert_eq!(v["session"]["fix"]["matched"], false);
    assert_eq!(v["session"]["fix"]["typed"].as_str().unwrap().len(), 2000, "long input is cut to the limit");
}

#[tokio::test]
async fn many_requests_at_once_for_one_learner_do_not_overlap() {
    let Some(app) = dev_app() else { return };
    call(&app, "POST", "/api/settings", None, Some(json!({"level": 20.0, "explain_new": false}))).await;
    call(&app, "POST", "/api/action", None, Some(json!({"type": "practise"}))).await;
    // Twenty identical answers sent together: exactly one is applied.
    let mut tasks = Vec::new();
    for _ in 0..20 {
        let app = app.clone();
        tasks.push(tokio::spawn(async move { call(&app, "POST", "/api/action", None, Some(json!({"type": "answer", "text": "an answer"}))).await.0 }));
    }
    for t in tasks {
        assert_eq!(t.await.unwrap(), StatusCode::OK);
    }
    let (_, t, _) = call(&app, "GET", "/api/today", None, None).await;
    assert_eq!(t["today_count"], 1);
    let (_, v, _) = call(&app, "GET", "/api/state", None, None).await;
    assert_eq!((phase(&v), v["session"]["done"].clone()), ("feedback", json!(1)));
    // A request body far larger than anything a learner sends is refused outright.
    let (st, _, _) = call(&app, "POST", "/api/action", None, Some(json!({"type": "answer", "text": "x".repeat(200_000)}))).await;
    assert_eq!(st, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn the_allow_list_only_trusts_confirmed_addresses() {
    let Some(app) = supabase_app(Some(vec!["owner@example.com".into()])) else { return };
    let id = uuid::Uuid::new_v4().to_string();
    let mut unconfirmed = claims(&id, "owner@example.com");
    unconfirmed["user_metadata"] = json!({"email_verified": false});
    assert_eq!(call(&app, "GET", "/api/me", Some(&es256(&unconfirmed, "test-key")), None).await.0, StatusCode::FORBIDDEN);
    let mut missing = claims(&id, "owner@example.com");
    missing.as_object_mut().unwrap().remove("user_metadata");
    assert_eq!(call(&app, "GET", "/api/me", Some(&es256(&missing, "test-key")), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, "GET", "/api/me", Some(&es256(&claims(&id, "owner@example.com"), "test-key")), None).await.0, StatusCode::OK);
}

#[test]
fn skipping_and_wrong_passage_answers_both_count_for_something() {
    let Some((s, r)) = placed(0.0) else { return };
    // A skipped practice sentence eases the level down a little; it is not an attempt.
    act(&s, r, Action::Practise);
    let before = s.ability().unwrap();
    act(&s, r, Action::Skip);
    let after = s.ability().unwrap();
    assert!(after < before && before - after < 1.5, "{before} -> {after}");
    assert_eq!(s.counted_attempts(), 0);
    // A full miss costs about four times as much.
    answered(&s, r, 1, vec![]);
    let miss = after - s.ability().unwrap();
    assert!(miss > 1.5 * (before - after), "a miss ({miss}) costs more than a skip ({})", before - after);
    act(&s, r, Action::Close);
    // Skipping in a drill, where the sentences were chosen for the learner, costs nothing.
    act(&s, r, Action::Drill { skill: "case.dat".into() });
    act(&s, r, Action::CardContinue);
    let level = s.ability().unwrap();
    act(&s, r, Action::Skip);
    assert_eq!(s.ability().unwrap(), level);
    act(&s, r, Action::Close);

    // A passage question answered wrongly marks the sentence's skills down a little.
    let book = s.books().unwrap()[0].id;
    let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
    let Some(Job::Questions { seq, sents, .. }) = job else { panic!() };
    let target = sents.iter().position(|e| !e.skills.is_empty()).unwrap();
    let skill = sents[target].skills[0].clone();
    complete(&s, r, Done::Questions { seq, res: Ok(vec![PQuestion { question: "Who?".into(), sentence: target as i64 + 1, answer: "He".into(), options: vec![] }]) });
    act_ai(&s, r, Action::PProceed);
    let (job, _) = act_ai(&s, r, Action::PAnswers { answers: vec!["no idea".into()] });
    let Some(Job::Check { seq, .. }) = job else { panic!() };
    let bad_before = s.skill_states().get(&skill).map(|x| x.bad).unwrap_or(0.0);
    complete(&s, r, Done::Checked { seq, res: Ok(vec![PResult { result: "wrong".into(), comment: "No.".into() }]) });
    act_ai(&s, r, Action::PFinish { unsure: vec![] });
    let bad_after = s.skill_states().get(&skill).map(|x| x.bad).unwrap_or(0.0);
    assert!(bad_after > bad_before, "{bad_before} -> {bad_after}");
    assert!(bad_after - bad_before <= 0.3 + 1e-9, "at most the weight of one weak miss");
}

#[tokio::test]
async fn one_address_cannot_flood_the_service() {
    assert!((0..5).all(|_| server::address_allowed("203.0.113.9", 5)));
    assert!(!server::address_allowed("203.0.113.9", 5), "the sixth request in a minute is refused");
    assert!(server::address_allowed("203.0.113.10", 5), "another address is unaffected");
    // Through the API: with a proxy reporting the address, the limit applies; health checks are exempt.
    let Some(app) = dev_app() else { return };
    let from = |path: &'static str| {
        let app = app.clone();
        async move {
            let req = Request::builder().uri(path).header("x-forwarded-for", "198.51.100.77, 10.0.0.1").body(Body::empty()).unwrap();
            app.oneshot(req).await.unwrap().status()
        }
    };
    let mut last = StatusCode::OK;
    for _ in 0..601 {
        last = from("/api/config").await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(from("/api/health").await, StatusCode::OK);
}

// ---------------------------------------------------------------- reading first

#[test]
fn reading_is_the_main_step_and_follows_a_path_from_the_easiest_book() {
    let Some((s, r)) = placed(0.0) else { return };
    // The path runs easiest first, with books that are only partly in the corpus at the end.
    let path = s.reading_path();
    let hard = s.book_difficulty();
    assert_eq!(path[0].name, "John");
    let whole: Vec<f64> = path.iter().filter(|b| b.sentences >= 150).map(|b| hard[&b.id]).collect();
    assert!(whole.windows(2).all(|w| w[0] <= w[1]), "easiest first: {whole:?}");
    assert!(path.last().unwrap().sentences < 150);
    assert_eq!(s.recommended_book().unwrap().name, "John");

    // "Begin" with no book chosen starts reading the first book on the path.
    let (_, v) = act(&s, r, Action::Step { index: None });
    assert!(v["passage"]["title"].as_str().unwrap().starts_with("John, from John 1:1"), "{}", v["passage"]["title"]);
    assert_eq!(v["passage"]["sentences"].as_array().unwrap().len(), 4);
    act(&s, r, Action::PProceed);
    // Everything marked as followed: one sentence is still asked for, as a check.
    let (_, v) = act(&s, r, Action::PMark { sentences: vec![] });
    assert_eq!(v["session"]["label"], "From the passage: one to translate, as a check");
    assert_eq!(v["session"]["target"], 1);
    answered(&s, r, 4, vec![]);
    act(&s, r, Action::Close);

    // The day's reading is two passages; the step is done after the second.
    let step = |s: &Store| Engine::new(s, false).today(&State::default())["plan"][0].clone();
    assert_eq!((step(&s)["done"].clone(), step(&s)["reason"].clone()), (json!(false), json!("1 of 2 read today")));
    act(&s, r, Action::Step { index: None });
    act(&s, r, Action::PProceed);
    act(&s, r, Action::PMark { sentences: vec![] });
    act(&s, r, Action::Close);
    assert_eq!(step(&s)["done"], true);
    // A reread does not count towards the day's new reading.
    assert_eq!(s.done_today("reading"), 2);

    // The Read page lists the books along the path, with how each fits the learner.
    let v = Engine::new(&s, false).books();
    let books = v["books"].as_array().unwrap();
    assert_eq!(books[0]["name"], "John");
    assert_eq!(v["recommended"], books[0]["id"]);
    assert!(books.iter().all(|b| ["comfortable", "a stretch", "hard for now"].contains(&b["fit"].as_str().unwrap())));
    assert_ne!(books[0]["fit"], "hard for now", "John is within a beginner's reach, with lookups");
    assert!(books.iter().any(|b| b["fit"] == "hard for now"));
    assert!(books.iter().any(|b| b["partial"] == true));

    // Finishing a book moves on to the next on the path, and says so.
    let john = path[0].id;
    let last: i64 = s.corpus.query_row("SELECT max(id) FROM sentences WHERE book_id=?1", [john], |r| r.get(0)).unwrap();
    s.set_bookmark(john, last).unwrap();
    assert!(s.book_finished(john));
    assert_eq!(s.recommended_book().unwrap().id, path[1].id);
    let (_, v) = act(&s, r, Action::Read { book_id: None });
    assert!(v["passage"]["title"].as_str().unwrap().starts_with(&path[1].name));
    assert_eq!(v["notice"], format!("You have finished John. Next on the path is {}.", path[1].name));
}

#[test]
fn practice_is_a_short_check_drawn_mostly_from_the_book_being_read() {
    let Some((s, r)) = placed(0.0) else { return };
    s.set_ability(45.0).unwrap();
    // Reading Luke, about a third of the way in.
    let luke = s.books().unwrap().into_iter().find(|b| b.name == "Luke").unwrap();
    let (first, last): (i64, i64) = s.corpus.query_row("SELECT min(id), max(id) FROM sentences WHERE book_id=?1", [luke.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    s.set_bookmark(luke.id, first + (last - first) / 3).unwrap();
    let mut seen = Vec::new();
    let mut in_book = 0;
    for _ in 0..120 {
        let id = select::pick_adaptive(&s, &seen).unwrap();
        seen.push(id);
        if s.load(Source::Vulgate, id).unwrap().book_id == luke.id {
            in_book += 1;
        }
    }
    // Luke is about 18% of the corpus, so chance alone would give about 22 of 120.
    assert!(in_book >= 32, "{in_book} of 120 from the book being read");

    // The daily practice is short by default, and its length is its own setting.
    let (_, v) = act(&s, r, Action::Practise);
    assert_eq!(v["session"]["target"], 5);
    act(&s, r, Action::Close);
    let e = Engine::new(&s, false);
    e.set_settings(&json!({"practice_goal": 99, "passages_per_day": 0})).unwrap();
    let st = Engine::new(&s, false).settings();
    assert_eq!((st["practice_goal"].clone(), st["passages_per_day"].clone()), (json!(20), json!(1)));
    let t = Engine::new(&s, false).today(&State::default());
    assert_eq!(t["plan"][0]["title"], "Read a passage in Luke");
    assert!(t["plan"].as_array().unwrap().iter().any(|x| x["title"] == "Translate 20 sentences"));
}

// ---------------------------------------------------------------- placement, writing, the plan

#[test]
fn the_placement_check_asks_what_each_sentence_says_and_leaves_no_record_but_the_level() {
    let Some(s) = store() else { return };
    // The right answer is on the server only: the page is shown the choices and no more.
    let right = || State::load(&s).session.unwrap().probe.unwrap().correct;
    let (_, v) = act(&s, 0.0, Action::Placement);
    assert_eq!((v["session"]["mode"].clone(), v["session"]["target"].clone()), (json!("placement"), json!(8)));
    let mut hardest: f64 = 0.0;
    let mut v = v;
    for i in 0..8 {
        assert_eq!(phase(&v), "spot", "sentence {i}: a question, not a translation to rate");
        let options = v["session"]["probe"]["options"].as_array().unwrap();
        assert_eq!(options.len(), 5, "four verses to choose from, and a way to say there is no telling");
        assert_eq!(options[4], "I cannot tell");
        let ex = &v["session"]["exercise"];
        assert!(ex["lead"].as_array().unwrap().is_empty() && ex["trail"].as_array().unwrap().is_empty() && ex["context"].is_null() && ex["verse"].is_null(), "the sentence stands alone: what is round it is among the choices");
        assert!(v["session"]["probe"]["correct"].is_null() && v["session"]["exercise"]["reference"].is_null(), "nothing gives the answer away");
        let mut distinct: Vec<&str> = options.iter().map(|o| o.as_str().unwrap()).collect();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), 5);
        let d = v["session"]["exercise"]["difficulty"].as_f64().unwrap();
        // Each sentence understood is followed by a harder one.
        assert!(d > hardest - 6.0, "{d} after {hardest}");
        hardest = hardest.max(d);
        assert_eq!(v["session"]["exercise"]["new_words"], 0, "nothing is flagged: the check is of the learner, not for them");
        v = act(&s, 0.0, Action::Spot { choice: right() }).1;
    }
    assert_eq!(phase(&v), "summary");
    assert_eq!(v["session"]["summary"]["placed"], true);
    let level = s.ability().unwrap();
    assert!(level > 55.0 && level <= 72.0, "understood everything: {level}");
    assert!(hardest > 50.0, "the sentences did get hard: {hardest}");
    assert_eq!(v["session"]["summary"]["cefr"]["band"], v["session"]["summary"]["level_band"], "the band shown is the one the check found");
    // Nothing else is recorded: no attempts, no words, no skills.
    assert_eq!(s.scalar("SELECT count(*) FROM attempts WHERE user_id=?1", vals![]), 0);
    assert_eq!(s.scalar("SELECT count(*) FROM probes WHERE user_id=?1", vals![]), 0);
    assert_eq!(s.lemmas_tracked(), 0);
    assert!(s.skill_states().is_empty());
    assert_eq!(Engine::new(&s, false).today(&State::default())["welcome"], false);

    // Someone who can tell none of them starts at the very beginning; so does a wrong choice.
    act(&s, 0.0, Action::Close);
    act(&s, 0.0, Action::Placement);
    for i in 0..8 {
        let wrong = (right() + 1) % 4;
        act(&s, 0.0, Action::Spot { choice: if i % 2 == 0 { 4 } else { wrong } });
    }
    assert_eq!(s.ability(), Some(crate::engine::PLACEMENTS[0].2));

    // Right and wrong by turns settles in between.
    act(&s, 0.0, Action::Close);
    act(&s, 0.0, Action::Placement);
    for i in 0..8 {
        act(&s, 0.0, Action::Spot { choice: if i % 2 == 0 { right() } else { 4 } });
    }
    let mid = s.ability().unwrap();
    assert!(mid > crate::engine::PLACEMENTS[0].2 && mid < 45.0, "{mid}");

    // Left half-way, it decides nothing.
    act(&s, 0.0, Action::Close);
    s.set_ability(20.0).unwrap();
    act(&s, 0.0, Action::Placement);
    act(&s, 0.0, Action::Spot { choice: right() });
    let (_, v) = act(&s, 0.0, Action::End);
    assert!(v["session"].is_null());
    assert_eq!(s.ability(), Some(20.0));
}

#[test]
fn writing_latin_keeps_the_latin_back_and_does_not_move_the_reading_level() {
    let Some((s, r)) = placed(1.0) else { return };
    let (_, v) = act(&s, r, Action::Write);
    assert_eq!(v["session"]["mode"], "write", "{}", v["notice"]);
    let ex = &v["session"]["exercise"];
    assert!(ex["words"].as_array().unwrap().is_empty(), "the Latin is the answer");
    assert!(ex["context"].is_null() && ex["reference"].is_null());
    let prompt = ex["prompt"].as_str().unwrap().to_string();
    assert!(!prompt.is_empty() && ex["bank"].is_null());
    // The English is that sentence's own, and about its length: the only sentence of its verse.
    let id = ex["id"].as_i64().unwrap();
    let full = s.load(Source::Vulgate, id).unwrap();
    assert_eq!(full.reference, prompt);
    assert!(full.words.len() <= 9 && prompt.split(' ').count() <= full.words.len() * 2 + 3, "{prompt} / {}", full.text);
    assert!(!prompt.contains(':'), "the English asks for nothing the Latin leaves out: {prompt}");

    // Looking words up is not on offer; a list of the dictionary forms is.
    let (_, v) = act(&s, r, Action::Gloss { word: 0 });
    assert!(v["session"]["exercise"]["words"].as_array().unwrap().is_empty());
    let (_, v) = act(&s, r, Action::WordBank);
    let bank = v["session"]["exercise"]["bank"].as_array().unwrap().clone();
    assert!(!bank.is_empty() && bank.len() <= full.words.len());
    let lemmas: Vec<&str> = bank.iter().map(|b| b["lemma"].as_str().unwrap()).collect();
    let mut sorted = lemmas.clone();
    sorted.sort_by_key(|l| l.to_lowercase());
    assert_eq!(lemmas, sorted, "alphabetical, so the order gives nothing away");

    // The Latin stays back until the tutor has checked the answer.
    let (_, v) = answered(&s, r, 2, vec![]);
    assert_eq!(phase(&v), "feedback");
    assert_eq!(v["session"]["exercise"]["words"].as_array().unwrap().len(), full.words.len());
    assert_eq!(v["session"]["has_fixes"], false, "there is no English to correct");
    assert_eq!(s.ability(), Some(20.0), "the reading level is left alone");
    assert_eq!(s.counted_attempts(), 0);
    assert_eq!(s.scalar("SELECT count(*) FROM attempts WHERE user_id=?1 AND mode='write'", vals![]), 1);
    // No quick check follows, however good the answer.
    let (_, v) = act(&s, r, Action::Next);
    assert_ne!(phase(&v), "probe");

    // The Vulgate's own words, whatever the capitals and punctuation, need no judge.
    if phase(&v) == "answering" {
        let id = v["session"]["exercise"]["id"].as_i64().unwrap();
        let text = s.load(Source::Vulgate, id).unwrap().text;
        let (job, v) = act_ai(&s, r, Action::Answer { text: format!("{}.", text.to_uppercase().replace('U', "V")) });
        assert!(job.is_none());
        assert_eq!((phase(&v), v["session"]["grade"]["score"].clone()), ("feedback", json!(100)));
        act(&s, r, Action::Next);
    }

    // With the model, the Latin goes to a grader of Latin, and the grade is shown like any other.
    let v = Engine::new(&s, true).view(&State::load(&s));
    if phase(&v) == "answering" {
        let (job, _) = act_ai(&s, r, Action::Answer { text: "deus amat mundus".into() });
        let Some(Job::GradeLatin { seq, ex, .. }) = job else { panic!("expected the Latin grader") };
        let v = complete(&s, r, Done::Graded { seq, res: Ok(grade(50, &ex.skills, true)) });
        assert_eq!(phase(&v), "feedback");
        assert_eq!(v["session"]["has_fixes"], false);
        assert_eq!(s.ability(), Some(20.0));
    }
}

#[test]
fn any_step_of_the_plan_can_be_started_and_messages_point_somewhere() {
    let Some((s, r)) = placed(0.0) else { return };
    let plan = Engine::new(&s, false).today(&State::default())["plan"].as_array().unwrap().clone();
    let i = plan.iter().position(|p| p["kind"] == "practise").unwrap();
    assert!(i > 0, "translating is not the first step");
    let (_, v) = act(&s, r, Action::Step { index: Some(i) });
    assert_eq!(v["session"]["mode"], "adaptive", "the step chosen, not the next one");
    act(&s, r, Action::Close);
    let (_, v) = act(&s, r, Action::Step { index: Some(99) });
    assert!(v["session"].is_null() && v["passage"].is_null());

    // Nothing to review: the message offers the thing to do instead.
    let (_, v) = act(&s, r, Action::Review);
    assert_eq!(v["notice"], "Nothing is due for review.");
    assert_eq!(v["notice_link"], json!({"label": "Read on", "href": "/read"}));
    assert_eq!(v["due"], 0);
    // A message that tells the learner to go somewhere takes them there.
    Engine::new(&s, false).set_scope(vec![ScopeItem { book_id: 25, from: 1, to: 1 }]).unwrap();
    let (_, v) = act(&s, r, Action::Drill { skill: "syn.abl_absolute".into() });
    if v["session"].is_null() {
        assert_eq!(v["notice_link"]["href"], "/settings#sources", "{}", v["notice"]);
    }
    // One that does not has no link.
    let (_, v) = act(&s, r, Action::Word { text: "zzzz".into() });
    assert!(v["notice"].as_str().unwrap().contains("zzzz") && v["notice_link"].is_null());

    // The count beside Practise is what a review would hold.
    Engine::new(&s, false).set_scope(vec![]).unwrap();
    act(&s, r, Action::Practise);
    act(&s, r, Action::Gloss { word: 0 });
    let (_, v) = answered(&s, r, 1, vec![]);
    assert_eq!(v["due"], 0, "what was missed today comes back tomorrow");
    s.ux("UPDATE lemma_state SET due = 0 WHERE user_id=?1", vals![]).unwrap();
    s.ux("UPDATE review SET due = 0 WHERE user_id=?1", vals![]).unwrap();
    let (_, v) = act(&s, r, Action::Skip);
    assert!(v["due"].as_i64().unwrap() >= 1, "{}", v["due"]);

    // First-time explanations are shown until they are marked as read, and only known ones are kept.
    assert_eq!(v["seen"], json!([]));
    act(&s, r, Action::Seen { guide: "reading".into() });
    act(&s, r, Action::Seen { guide: "reading".into() });
    let (_, v) = act(&s, r, Action::Seen { guide: "nonsense".into() });
    assert_eq!(v["seen"], json!(["reading"]));
}

#[test]
fn a_sentence_that_is_part_of_a_verse_carries_the_rest_of_it() {
    let Some(s) = store() else { return };
    let load = |citation: &str, nth: i64| -> crate::store::Exercise {
        let id: i64 = s.corpus.query_row("SELECT id FROM sentences WHERE citation=?1 ORDER BY id LIMIT 1 OFFSET ?2", rusqlite::params![citation, nth], |r| r.get(0)).unwrap();
        s.load(Source::Vulgate, id).unwrap()
    };
    // The English is the whole verse's, so the whole verse is there to set beside it.
    let last = load("John 11:39", 2);
    assert_eq!(last.text, "quadriduanus enim est");
    assert_eq!(last.before, ["dicit ei Martha soror eius qui mortuus fuerat", "Domine iam fetet"]);
    assert!(last.after.is_empty());
    let first = load("John 11:39", 0);
    assert!(first.before.is_empty());
    assert_eq!(first.after, ["Domine iam fetet", "quadriduanus enim est"]);
    // A sentence that is the whole of its verse has nothing around it.
    let whole = load("John 11:35", 0);
    assert!(whole.before.is_empty() && whole.after.is_empty());
}

#[test]
fn the_text_is_punctuated_from_its_syntax_and_dictionary_forms_carry_long_marks() {
    let Some(s) = store() else { return };
    let load = |citation: &str, nth: i64| -> crate::store::Exercise {
        let id: i64 = s.corpus.query_row("SELECT id FROM sentences WHERE citation=?1 ORDER BY id LIMIT 1 OFFSET ?2", rusqlite::params![citation, nth], |r| r.get(0)).unwrap();
        s.load(Source::Vulgate, id).unwrap()
    };
    let shown = |ex: &crate::store::Exercise| ex.words.iter().map(|w| format!("{}{}{}", w.form, w.after, if w.glue { "" } else { " " })).collect::<String>().trim().to_string();
    assert_eq!(shown(&load("John 1:7", 0)), "hic venit in testimonium, ut testimonium perhiberet de lumine, ut omnes crederent per illum.");
    assert_eq!(shown(&load("John 11:21", 1)), "Domine, si fuisses hic, frater meus non fuisset mortuus.");
    assert_eq!(shown(&load("John 1:22", 2)), "quid dicis de te ipso?");
    assert_eq!(shown(&load("Luke 22:51", 0)), "respondens autem Iesus ait:");
    // The text itself is untouched: the marks travel beside the words.
    assert!(!load("John 1:7", 0).text.contains(','));
    // Across the corpus: every sentence ends with a mark, and commas stay in proportion.
    let ids: Vec<i64> = s.corpus.prepare("SELECT id FROM sentences WHERE id % 37 = 0").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
    let (mut words, mut commas, mut questions) = (0usize, 0usize, 0usize);
    for id in &ids {
        let ex = s.load(Source::Vulgate, *id).unwrap();
        let last = ex.words.last().unwrap();
        assert!([".", "?", ":"].contains(&last.after.as_str()), "{}", ex.text);
        assert!(ex.words.iter().all(|w| !w.glue || w.after.is_empty()), "no mark before an enclitic: {}", ex.text);
        words += ex.words.len();
        commas += ex.words.iter().filter(|w| w.after == ",").count();
        questions += (last.after == "?") as usize;
    }
    let per_hundred = 100.0 * commas as f64 / words as f64;
    assert!((2.0..12.0).contains(&per_hundred), "{per_hundred:.1} commas per hundred words");
    assert!(questions * 50 > ids.len() && questions * 4 < ids.len(), "{questions} questions in {}", ids.len());

    // Long vowels are marked on dictionary forms when the corpus has them; an older corpus simply has none.
    let has: bool = s.corpus.prepare("SELECT 1 FROM pragma_table_info('lemmas') WHERE name='long'").and_then(|mut q| q.exists([])).unwrap();
    assert_eq!(s.long("dico"), if has { "dīco" } else { "" });
    assert_eq!(s.long("zzzz"), "");
}

#[test]
fn progress_shows_the_weeks_the_reading_done_and_what_comes_next() {
    let Some((s, r)) = placed(0.0) else { return };
    let p = Engine::new(&s, false).progress();
    assert_eq!(p["weeks"].as_array().unwrap().len(), 12);
    assert_eq!(p["reading"], json!({"passages": 0, "chapters": 0, "chapters_total": p["reading"]["chapters_total"], "finished": [], "sentences": 0, "words": 0, "words_week": 0, "lookup_rate": null, "lookup_rate_before": null, "pace": null, "pace_before": null}));
    assert!(p["reading"]["chapters_total"].as_i64().unwrap() > 200);
    let ms = p["milestones"].as_array().unwrap();
    assert!(ms.iter().all(|m| m["done"] == false) && ms.len() > 20);
    // A snapshot of today is kept, once, however often the page is opened.
    Engine::new(&s, false).progress();
    let history = Engine::new(&s, false).progress()["history"].as_array().unwrap().clone();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["level"], 20.0);

    // Read a passage and translate a sentence.
    act(&s, r, Action::Read { book_id: None });
    act(&s, r, Action::PProceed);
    act(&s, r, Action::PMark { sentences: vec![] });
    answered(&s, r, 4, vec![]);
    let p = Engine::new(&s, false).progress();
    assert_eq!(p["weeks"][11], json!({"sentences": 1, "passages": 1}));
    assert_eq!((p["reading"]["passages"].clone(), p["reading"]["sentences"].clone()), (json!(1), json!(1)));
    assert_eq!((p["streak"].clone(), p["best_streak"].clone()), (json!(1), json!(1)));
    let first = p["milestones"].as_array().unwrap().iter().find(|m| m["title"] == "Your first passage").unwrap().clone();
    assert_eq!(first["done"], true);
    // A chapter counts once its last sentence has been read.
    let john = s.reading_path()[0].id;
    let end_of_one: i64 = s.corpus.query_row("SELECT max(id) FROM sentences WHERE book_id=?1 AND chapter=1", rusqlite::params![john], |r| r.get(0)).unwrap();
    s.set_bookmark(john, end_of_one - 1).unwrap();
    assert_eq!(Engine::new(&s, false).progress()["reading"]["chapters"], 0);
    s.set_bookmark(john, end_of_one).unwrap();
    let p = Engine::new(&s, false).progress();
    assert_eq!(p["reading"]["chapters"], 1);
    assert_eq!(p["milestones"].as_array().unwrap().iter().find(|m| m["kind"] == "chapters").unwrap()["done"], true);
}

#[test]
fn the_grammar_reference_explains_every_skill_with_an_example_from_the_text() {
    let Some(s) = store() else { return };
    let g = Engine::new(&s, false).grammar();
    let skills = g["skills"].as_array().unwrap();
    assert_eq!(skills.len(), crate::skills::SKILLS.len());
    assert!(skills.iter().all(|k| !k["card"].as_str().unwrap().is_empty()));
    let with_example = skills.iter().filter(|k| k["example"].is_object()).count();
    assert!(with_example * 10 >= skills.len() * 9, "{with_example} of {} have an example", skills.len());
    let abl = skills.iter().find(|k| k["id"] == "syn.abl_absolute").unwrap();
    assert!(!abl["example"]["words"].as_array().unwrap().is_empty() && !abl["example"]["translation"].as_str().unwrap().is_empty());
    assert_eq!(g["contrasts"].as_array().unwrap().len(), learner::CONTRASTS.len());
}

// ---------------------------------------------------------------- reminders

#[test]
fn a_reminder_goes_out_once_at_the_chosen_hour_and_only_when_something_is_waiting() {
    use crate::remind::{self, Mail, Mailer, Reminder};
    let Some(c) = corpus() else { return };
    let path = user_db();
    let open = |_: &str, tz: i64| -> anyhow::Result<Store> {
        let mut s = Store::with_db(&c, Box::new(Sqlite::open(&path)?), LOCAL_USER)?;
        s.tz_offset = Some(tz);
        Ok(s)
    };
    let outbox = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Mail>::new()));
    let mailer = Mailer::Outbox(outbox.clone());
    // 18:30 on the learner's clock, which is two hours ahead of UTC.
    let tz = 2 * 3600;
    let now = paths::now();
    let at_18 = now - (now + tz).rem_euclid(DAY) + 18 * 3600 + 1800;
    let r = Reminder { on: true, hour: 18, tz, email: "reader@example.com".into(), sent: 0 };
    assert!(r.due(at_18) && !r.due(at_18 + 3600) && !r.due(at_18 - 3600));
    assert!(!Reminder { on: false, ..r.clone() }.due(at_18) && !Reminder { email: String::new(), ..r.clone() }.due(at_18));

    let learners = || vec![(LOCAL_USER.to_string(), Reminder::load(&open("", tz).unwrap()))];
    r.save(&open("", tz).unwrap()).unwrap();
    // The wrong hour: nothing.
    let report = remind::run(learners(), at_18 + 3 * 3600, &mailer, "https://lingua.example", open);
    assert_eq!((report.on, report.sent), (1, 0));
    // The right hour: one message, saying what is next.
    let report = remind::run(learners(), at_18, &mailer, "https://lingua.example", open);
    assert_eq!((report.sent, report.failed), (1, 0));
    let sent = outbox.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "reader@example.com");
    assert!(sent[0].text.contains("Next: Read") && sent[0].text.contains("https://lingua.example") && sent[0].text.contains("turn it off"), "{}", sent[0].text);
    // Asked again within the hour: it has gone already.
    let report = remind::run(learners(), at_18 + 600, &mailer, "https://lingua.example", open);
    assert_eq!(report.sent, 0);
    assert_eq!(outbox.lock().unwrap().len(), 1);
    // The next day it would go again, unless the learner has already been in.
    assert!(Reminder::load(&open("", tz).unwrap()).due(at_18 + DAY));
    let s = open("", tz).unwrap();
    s.set_ability(20.0).unwrap();
    act(&s, 0.0, Action::Practise);
    answered(&s, 0.0, 4, vec![]);
    let mut again = Reminder::load(&s);
    again.sent = 0;
    assert!(remind::compose(&s, &again, "https://lingua.example").is_none(), "they have worked today");

    // The calendar file repeats daily at the hour, in local time.
    let ics = remind::calendar(7, "https://lingua.example");
    assert!(ics.contains("RRULE:FREQ=DAILY") && ics.contains("T070000\r\n") && ics.contains("URL:https://lingua.example") && ics.ends_with("END:VCALENDAR\r\n"));
}

#[tokio::test]
async fn reminders_are_set_for_the_learners_own_address_and_sent_only_with_the_secret() {
    use crate::remind::{Mail, Mailer};
    let Some(c) = corpus() else { return };
    let outbox = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Mail>::new()));
    let auth = Supabase::new("https://example.supabase.co/", Some(SECRET.into()), None).with_keys(jwks());
    let mut app = App::new(c, Backend::Sqlite(user_db()), None, Auth::Supabase(auth));
    app.mailer = Some(Mailer::Outbox(outbox.clone()));
    app.reminder_secret = Some("s3cret".into());
    app.site = "https://lingua.example".into();
    let app = server::router(Arc::new(app), vec![]);
    let token = hs256(&claims("7f3c1a52-0000-4000-8000-000000000001", "reader@example.com"));

    let (_, v, _) = call(&app, "GET", "/api/settings", Some(&token), None).await;
    assert_eq!(v["reminder"], json!({"on": false, "hour": 18, "email": "", "available": true}));
    // The address is the one signed in with, whatever the page sends.
    let (st, v, _) = call(&app, "POST", "/api/settings", Some(&token), Some(json!({"reminder": {"on": true, "hour": 7, "email": "someone.else@example.com"}}))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(v["reminder"], json!({"on": true, "hour": 7, "email": "reader@example.com", "available": true}));

    // Sending needs the secret, not a sign-in.
    let run = |secret: Option<&'static str>| {
        let app = app.clone();
        async move {
            let mut req = Request::builder().method("POST").uri("/api/reminders/run");
            if let Some(s) = secret {
                req = req.header("x-reminder-secret", s);
            }
            let res = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
            let status = res.status();
            let bytes = res.into_body().collect().await.unwrap().to_bytes();
            (status, serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null))
        }
    };
    assert_eq!(run(None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(run(Some("wrong!")).await.0, StatusCode::UNAUTHORIZED);
    let (st, report) = run(Some("s3cret")).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(report["on"], 1);
    // Whether it went depends on the hour the test runs at; if it did, it went to the learner.
    let sent = outbox.lock().unwrap().clone();
    assert_eq!(sent.len() as u64, report["sent"].as_u64().unwrap());
    assert!(sent.iter().all(|m| m.to == "reader@example.com"));

    // The calendar file is for signed-in learners, at the hour asked for.
    let (st, _, headers) = call(&app, "GET", "/api/reminders/calendar?hour=7", Some(&token), None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(headers["content-type"].to_str().unwrap().starts_with("text/calendar"));
    assert_eq!(call(&app, "GET", "/api/reminders/calendar", None, None).await.0, StatusCode::UNAUTHORIZED);

    // Without a mail service the setting says so, and turning a reminder on with no address is refused.
    let Some(dev) = dev_app() else { return };
    let (_, v, _) = call(&dev, "GET", "/api/settings", None, None).await;
    assert_eq!(v["reminder"]["available"], false);
    let (st, v, _) = call(&dev, "POST", "/api/settings", None, Some(json!({"reminder": {"on": true}}))).await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "{v}");
    assert_eq!(call(&dev, "GET", "/api/grammar", None, None).await.0, StatusCode::OK);
}

// ---------------------------------------------------------------- help, new words, new grammar, reading on

#[test]
fn a_parse_stores_nothing_and_no_word_of_a_passage_is_open_until_asked_for() {
    let Some(s) = store() else { return };
    let r = 0.0;
    let book = s.books().unwrap()[0].id;
    let (_, v) = act(&s, r, Action::Read { book_id: Some(book) });
    // No meanings come before the reading, however new the words are to a beginner.
    assert!(v["passage"]["new_words"].is_null());
    let words: Vec<Value> = v["passage"]["sentences"].as_array().unwrap().iter().flat_map(|x| x["words"].as_array().unwrap().clone()).collect();
    assert!(words.iter().all(|w| w["gloss"].is_null() && w["parse"].is_null()), "every word is closed");
    let pos = words[0]["pos"].as_u64().unwrap() as usize;
    let lemma = State::load(&s).passage.unwrap().sents[0].words[0].lemma.clone();

    // Asking for the parse shows the parse and nothing else, and stores nothing.
    let (_, v) = act(&s, r, Action::PParse { pos });
    let w = v["passage"]["sentences"].as_array().unwrap().iter().flat_map(|x| x["words"].as_array().unwrap().clone()).find(|w| w["pos"] == pos).unwrap();
    assert!(w["parse"].is_string() && w["gloss"].is_null());
    assert_eq!(s.lemmas_tracked(), 0);
    // Asking for the meaning stores the word.
    act(&s, r, Action::PGloss { pos });
    assert_eq!(s.lemmas_tracked(), 1);

    // Followed or not, a word whose meaning was asked for is not counted as shown to be known.
    act(&s, r, Action::PProceed);
    act(&s, r, Action::PMark { sentences: vec![] });
    assert_eq!(s.scalar("SELECT ok FROM vocab WHERE user_id=?1 AND lemma=?2", vals![lemma]), 0);
    assert!(s.scalar("SELECT count(*) FROM vocab WHERE user_id=?1 AND ok > 0", vals![]) > 0, "the other words are credited");
    act(&s, r, Action::Close);

    // In a sentence a parse costs what a meaning costs, and again stores nothing.
    act(&s, r, Action::Practise);
    let (_, v) = act(&s, r, Action::Parse { word: 0 });
    let w = &v["session"]["exercise"]["words"][0];
    assert!(w["parse"].is_string() && w["gloss"].is_null());
    assert_eq!(w["glossed"], false);
    let paid = !State::load(&s).session.unwrap().free.contains(&lemma_at(&s, 0));
    answered(&s, r, 4, vec![]);
    assert_eq!(s.lemmas_tracked(), 1, "only the word looked up in the passage: a parse stores nothing, and nothing is stored unasked");
    let score = s.uq("SELECT score FROM attempts WHERE user_id=?1 AND mode='adaptive' ORDER BY id DESC LIMIT 1", vals![])[0].f(0);
    assert!((score - if paid { 0.95 } else { 1.0 }).abs() < 1e-9, "{score}");
}

#[test]
fn questions_thin_out_while_they_are_answered_correctly_and_reading_on_has_none() {
    let Some((s, r)) = placed(0.0) else { return };
    let book = s.books().unwrap()[0].id;
    // One passage, with every question answered as `result`. Returns how many questions on
    // details were asked for, beside the one on the whole passage.
    let read = |result: &str| -> usize {
        let (job, _) = act_ai(&s, r, Action::Read { book_id: Some(book) });
        let Some(Job::Questions { seq, n, .. }) = job else { panic!("expected a questions job") };
        let mut qs = vec![PQuestion { question: "What happens?".into(), sentence: 0, answer: "A".into(), options: vec!["A".into(), "B".into(), "C".into()] }];
        qs.extend((1..=n).map(|i| PQuestion { question: "Who?".into(), sentence: i as i64, answer: "He".into(), options: vec![] }));
        complete(&s, r, Done::Questions { seq, res: Ok(qs) });
        act_ai(&s, r, Action::PProceed);
        let mut answers = vec![if result == "correct" { "A".to_string() } else { "B".to_string() }];
        answers.extend(vec!["He".to_string(); n]);
        let (job, _) = act_ai(&s, r, Action::PAnswers { answers });
        match job {
            Some(Job::Check { seq, .. }) => {
                complete(&s, r, Done::Checked { seq, res: Ok(vec![PResult { result: result.into(), comment: "x".into() }; n]) });
            }
            _ => assert_eq!(n, 0, "only an answer in the learner's own words goes to the judge"),
        }
        act_ai(&s, r, Action::PFinish { unsure: vec![] });
        act_ai(&s, r, Action::End);
        act_ai(&s, r, Action::PDone);
        act_ai(&s, r, Action::Close);
        n
    };
    // One question on a detail to begin with, beside the one on the whole passage.
    assert_eq!((read("correct"), read("correct"), read("correct")), (1, 1, 1));
    assert!((learner::question_share(&s) - 1.0 / 3.0).abs() < 1e-9);
    assert_eq!(read("correct"), 0, "only the question on the whole passage, once the reader is plainly following");
    // Missing them brings the detail back.
    read("wrong");
    read("wrong");
    read("wrong");
    assert_eq!(read("correct"), 1);

    // Reading on: no questions, nothing to translate, and the next passage follows at once.
    let before = s.bookmark(book).unwrap();
    let (job, v) = act_ai(&s, r, Action::ReadOn { book_id: Some(book) });
    assert!(job.is_none(), "no questions are written");
    assert_eq!(v["passage"]["free"], true);
    let first = v["passage"]["title"].clone();
    let share = learner::question_share(&s);
    let (_, v) = act_ai(&s, r, Action::PProceed);
    assert!(v["session"].is_null());
    assert_eq!((v["passage"]["phase"].clone(), v["passage"]["free"].clone()), (json!("reading"), json!(true)));
    assert_ne!(v["passage"]["title"], first, "the next passage");
    assert!(s.bookmark(book).unwrap() > before, "the place has moved on");
    assert_eq!(learner::question_share(&s), share, "reading on says nothing about how the questions go");
    let (_, v) = act_ai(&s, r, Action::Close);
    assert!(v["passage"].is_null());
}

#[test]
fn a_new_construction_is_explained_once_and_sentences_bring_one_at_a_time() {
    let Some(s) = store() else { return };
    let go = |a: Action| {
        let mut e = Engine::new(&s, false);
        e.probe_rate = 0.0;
        let mut st = State::load(&s);
        e.act(&mut st, a).unwrap();
        st.save(&s).unwrap();
        e.view(&st)
    };
    // A beginner's sentences rarely bring two constructions they have not met, though
    // nearly half of the easiest sentences in the text have two or more.
    s.set_ability(learner::START_LEVEL).unwrap();
    let mut seen = Vec::new();
    let mut crowded = 0;
    for _ in 0..60 {
        let id = select::pick_adaptive(&s, &seen).unwrap();
        seen.push(id);
        let ex = s.load(Source::Vulgate, id).unwrap();
        if ex.skills.iter().filter(|k| crate::skills::skill(k).is_some_and(|k| k.tagged)).count() >= 2 {
            crowded += 1;
        }
    }
    assert!(crowded <= 18, "{crowded} of 60 sentences had two or more new constructions");

    // The first sentence with something new is held back behind its explanation.
    let mut v = go(Action::Practise);
    let mut cards = 0;
    for _ in 0..5 {
        if phase(&v) == "card" {
            cards += 1;
            assert_eq!(v["session"]["card"]["intro"], true);
            assert!(v["session"]["exercise"].is_null(), "the sentence waits behind the card");
            let title = v["session"]["card"]["title"].as_str().unwrap().to_string();
            v = go(Action::CardContinue);
            assert_eq!(phase(&v), "answering");
            let open = answered(&s, 0.0, 4, vec![]).1;
            assert!(open["session"]["exercise"]["skills"].as_array().unwrap().iter().any(|k| *k == title), "{title} is in the sentence");
        } else {
            assert_eq!(phase(&v), "answering");
            answered(&s, 0.0, 4, vec![]);
        }
        v = go(Action::Next);
    }
    assert!((1..=2).contains(&cards), "{cards} explanations in one session");
    let told = s.pref("introduced").unwrap();
    assert_eq!(told.split(',').count(), cards);

    // Someone placed at the top is taken to have met them all, and it can be turned off.
    s.set_ability(70.0).unwrap();
    go(Action::End);
    assert_eq!(phase(&go(Action::Practise)), "answering");
    Engine::new(&s, false).set_settings(&json!({"explain_new": false})).unwrap();
    assert_eq!(Engine::new(&s, false).settings()["explain_new"], false);
}

#[test]
fn correction_matching_is_lenient_but_not_blind() {
    use crate::engine::close_enough;
    assert!(close_enough("when they had heard this", "when they heard this"));
    assert!(close_enough("he was saying", "was saying"));
    assert!(!close_enough("who heard him", "when they heard this"));
    assert!(!close_enough("he said", "he will come and destroy"));
}

#[test]
fn a_slight_sentence_is_set_with_its_neighbours_and_a_new_word_is_free_to_look_up() {
    let Some((s, r)) = placed(0.0) else { return };
    let id = |citation: &str, nth: i64| -> i64 { s.corpus.query_row("SELECT id FROM sentences WHERE citation=?1 ORDER BY id LIMIT 1 OFFSET ?2", rusqlite::params![citation, nth], |r| r.get(0)).unwrap() };

    // Three words that give the reason for what was just said are set with what was said.
    let (unit, ids) = s.load_unit(id("John 11:39", 2)).unwrap();
    assert!(unit.text.ends_with("Domine iam fetet quadriduanus enim est"), "{}", unit.text);
    assert_eq!(unit.id, id("John 11:39", 2), "it is still the sentence that was chosen");
    assert!(ids.len() >= 2 && ids.contains(&unit.id));
    assert_eq!(unit.words.len() as i64, ids.iter().map(|i| s.corpus.query_row("SELECT n_tokens FROM sentences WHERE id=?1", [i], |r| r.get::<_, i64>(0)).unwrap()).sum::<i64>());
    assert!(unit.after.is_empty());
    assert!(!unit.before.iter().any(|b| b == "Domine iam fetet"), "what is joined is not also shown around it");
    // A sentence that only says who is speaking is set with what was said, and then it is
    // a whole thought; by itself it is not. One read in its place is left as it is.
    let (said, ids) = s.load_unit(id("John 11:39", 0)).unwrap();
    assert_eq!((said.text.as_str(), ids.len()), ("dicit ei Martha soror eius qui mortuus fuerat Domine iam fetet", 2));
    assert!(said.stands());
    let tag = s.load(Source::Vulgate, id("John 11:39", 0)).unwrap();
    assert!(tag.opens_speech() && !tag.stands(), "{}", tag.text);
    assert_eq!(s.load(Source::Vulgate, id("John 11:39", 2)).unwrap().text, "quadriduanus enim est");
    // Nothing joined is ever out of all proportion.
    for sid in s.corpus.prepare("SELECT id FROM sentences WHERE n_tokens < 6 ORDER BY random() LIMIT 200").unwrap().query_map([], |r| r.get::<_, i64>(0)).unwrap().flatten() {
        let (unit, ids) = s.load_unit(sid).unwrap();
        assert!(unit.words.len() <= 26 && ids.windows(2).all(|w| w[1] == w[0] + 1), "{}", unit.text);
    }

    // What stands around a sentence comes as words, to be opened freely.
    let faith = s.load(Source::Vulgate, id("2 Thessalonians 3:2", 0)).unwrap();
    assert_eq!(faith.text, "non enim omnium est fides");
    assert_eq!(faith.lead.iter().map(|w| w.form.as_str()).collect::<Vec<_>>().join(" "), faith.context.clone().unwrap());
    assert!(faith.lead.iter().all(|w| !w.parse.is_empty()));
    let within = s.load(Source::Vulgate, id("John 11:39", 2)).unwrap();
    assert_eq!(within.lead.len(), 11, "the earlier part of its own verse");
    let opening = s.load(Source::Vulgate, id("John 11:39", 0)).unwrap();
    assert_eq!(opening.trail.iter().map(|w| w.form.as_str()).collect::<Vec<_>>().join(" "), "Domine iam fetet quadriduanus enim est");
    let (unit, _) = s.load_unit(id("John 11:39", 2)).unwrap();
    assert_eq!(unit.lead.len(), 8, "what is joined is not also shown around it");

    // Practice never sets a scrap that has nothing to be joined to.
    for _ in 0..40 {
        let sid = crate::select::pick_adaptive(&s, &[]).unwrap();
        let (unit, ids) = s.load_unit(sid).unwrap();
        assert!(unit.words.len() >= 5 || ids.len() > 1 || !unit.before.is_empty() || !unit.after.is_empty(), "{}", unit.text);
    }
    // And what it sets is a whole thought, for a beginner as for anyone: not the words that
    // introduce a speech, and not a clause cut off at its conjunction.
    for level in [learner::START_LEVEL, 20.0, 50.0] {
        s.set_ability(level).unwrap();
        let whole = (0..40).filter(|_| s.load_unit(crate::select::pick_adaptive(&s, &[]).unwrap()).unwrap().0.stands()).count();
        assert!(whole >= 38, "at level {level}, only {whole} of 40 sentences were whole thoughts");
    }
    s.set_ability(20.0).unwrap();

    // A word met once in the whole text is never put into review; an ordinary new one is.
    assert!(s.rare("quadriduanus") && !s.rare("lapis") && !s.rare("Martha"));
    crate::learner::lapse_lemma(&s, "quadriduanus").unwrap();
    assert_eq!(s.lemmas_tracked(), 0);

    // A new word is closed like any other. Looking it up costs nothing, since there was
    // nothing to recall, and puts it into review.
    let mut found = None;
    for _ in 0..30 {
        let (_, v) = act(&s, r, Action::Practise);
        assert!(v["session"]["exercise"]["given"].is_null(), "no meanings come with the sentence");
        let sess = State::load(&s).session.unwrap();
        let words = sess.ex.unwrap().words;
        if let Some(i) = words.iter().position(|w| sess.free.contains(&w.lemma) && !s.rare(&w.lemma)) {
            assert!(v["session"]["exercise"]["words"][i]["gloss"].is_null());
            found = Some((i, words[i].lemma.clone()));
            break;
        }
        act(&s, r, Action::Close);
    }
    let (i, lemma) = found.expect("a sentence with a new word");
    let (_, v) = act(&s, r, Action::Gloss { word: i });
    assert!(v["session"]["exercise"]["words"][i]["gloss"].is_string());
    answered(&s, r, 4, vec![]);
    let score = s.uq("SELECT score FROM attempts WHERE user_id=?1 ORDER BY id DESC LIMIT 1", vals![])[0].f(0);
    assert!((score - 1.0).abs() < 1e-9, "looking up a word never met costs nothing: {score}");
    assert!(s.tracked(&lemma), "and the word is stored for review");
    assert_eq!(s.scalar("SELECT ok FROM vocab WHERE user_id=?1 AND lemma=?2", vals![lemma.clone()]), 0, "it was not shown to be known");
}
