//! End-to-end tests that drive the interface against the real corpus with an in-memory learner database.
//! They are skipped when the corpus has not been built.

use crate::ai::{Grade, GradeError, SkillResult};
use crate::app::{App, Job, Phase, Screen};
use crate::config::Config;
use crate::paths;
use crate::store::Store;
use crate::ui;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use std::path::Path;

fn app() -> Option<App> {
    if !paths::corpus_db().exists() {
        eprintln!("corpus not built; skipping");
        return None;
    }
    let store = Store::open_at(&paths::corpus_db(), Path::new(":memory:")).unwrap();
    let cfg = Config { api_key: None, ..Config::default() };
    let mut a = App::new(store, cfg);
    a.ai = None;
    Some(a)
}

fn key(a: &mut App, c: KeyCode) {
    a.on_key(KeyEvent::new(c, KeyModifiers::NONE));
}
fn ctrl(a: &mut App, c: char) {
    a.on_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL));
}
fn typed(a: &mut App, s: &str) {
    for ch in s.chars() {
        key(a, KeyCode::Char(ch));
    }
}

fn render(a: &App, w: u16, h: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| ui::draw(f, a)).unwrap();
    let buf = t.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..h {
        for x in 0..w {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn show(name: &str, a: &App) {
    if std::env::var("SHOW").is_ok() {
        println!("===== {name} =====\n{}", render(a, 118, 34));
    }
    // Every screen must also render at a small size without panicking.
    let _ = render(a, 60, 16);
}

fn phase(a: &App) -> Phase {
    a.session.as_ref().unwrap().phase
}

#[test]
fn offline_session_runs_to_summary() {
    let Some(mut a) = app() else { return };
    a.probe_rate = 0.0;
    assert_eq!(a.screen, Screen::Placement);
    show("placement", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Home);
    assert_eq!(a.store.ability(), Some(20.0));
    show("home", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Session);
    for i in 0..10 {
        assert_eq!(phase(&a), Phase::Answering, "sentence {i}");
        if i == 0 {
            // Look up the second word and its parse.
            key(&mut a, KeyCode::Tab);
            key(&mut a, KeyCode::Right);
            key(&mut a, KeyCode::Char('p'));
            show("answering with lookup", &a);
            key(&mut a, KeyCode::Tab);
        }
        typed(&mut a, "and he said to them");
        key(&mut a, KeyCode::Enter);
        assert_eq!(phase(&a), Phase::SelfGrade);
        if i == 0 {
            show("self grade", &a);
        }
        key(&mut a, KeyCode::Char(if i % 2 == 0 { '4' } else { '2' }));
        assert_eq!(phase(&a), Phase::Feedback);
        if i == 0 {
            show("feedback offline", &a);
        }
        key(&mut a, KeyCode::Enter);
    }
    assert_eq!(phase(&a), Phase::Summary);
    show("summary", &a);
    assert_eq!(a.store.counted_attempts(), 10);
    assert!(a.store.lemmas_tracked() >= 1, "looked-up word should be queued for review");
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Home);
    // Progress screen renders with data.
    a.home_idx = 6;
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Stats);
    show("progress", &a);
}

#[test]
fn level_rises_with_success_and_falls_with_failure() {
    let Some(mut a) = app() else { return };
    a.probe_rate = 0.0;
    key(&mut a, KeyCode::Enter);
    let start = a.ability();
    key(&mut a, KeyCode::Enter);
    for _ in 0..10 {
        typed(&mut a, "x");
        key(&mut a, KeyCode::Enter);
        key(&mut a, KeyCode::Char('4'));
        key(&mut a, KeyCode::Enter);
    }
    key(&mut a, KeyCode::Enter);
    let up = a.ability();
    assert!(up > start + 5.0, "level should rise: {start} -> {up}");
    key(&mut a, KeyCode::Enter);
    for _ in 0..10 {
        ctrl(&mut a, 'r');
        assert_eq!(phase(&a), Phase::Feedback);
        key(&mut a, KeyCode::Enter);
    }
    assert!(a.ability() < up - 5.0, "level should fall after giving up: {up} -> {}", a.ability());
    assert!(!a.store.db.query_row("SELECT count(*) FROM review", [], |r| r.get::<_, i64>(0)).map(|n| n == 0).unwrap(), "failures are queued for review");
}

#[test]
fn graded_answer_updates_skills_and_shows_errors() {
    let Some(mut a) = app() else { return };
    a.probe_rate = 1.0;
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Enter);
    let (seq, skills, lemma) = {
        let s = a.session.as_mut().unwrap();
        // Pretend a grading request is in flight.
        s.answer = "he says to them".into();
        s.seq += 1;
        s.phase = Phase::Grading;
        let ex = s.ex.as_ref().unwrap();
        (s.seq, ex.skills.clone(), ex.words[0].lemma.clone())
    };
    show("grading", &a);
    let g = Grade {
        score: 85,
        verdict: "minor_errors".into(),
        skill_results: skills.iter().enumerate().map(|(i, k)| SkillResult { skill: k.clone(), result: if i == 0 { "wrong".into() } else { "correct".into() } }).collect(),
        errors: vec![GradeError { token_indices: vec![0], latin: "dixit".into(), learner_wrote: "says".into(), should_be: "said".into(), explanation: "dixit is perfect, so 'said', not 'says'.".into(), kind: "tense".into() }],
        missed_lemmas: vec![lemma.clone()],
        feedback: "You have the sense of the sentence. Watch the tense of the main verb.".into(),
        good_translation: "And he said to them.".into(),
        from_memory_suspected: false,
    };
    // A stale reply is ignored.
    a.on_job(Job::Graded(seq - 1, Ok(g.clone())));
    assert_eq!(phase(&a), Phase::Grading);
    a.on_job(Job::Graded(seq, Ok(g)));
    assert_eq!(phase(&a), Phase::Feedback);
    show("feedback graded", &a);
    let states = a.store.skill_states();
    if let Some(first) = skills.first() {
        assert!(states[first].1 > 0.0, "wrong skill recorded as failure");
    }
    assert_eq!(a.store.db.query_row("SELECT count(*) FROM lemma_state WHERE lemma=?1", [&lemma], |r| r.get::<_, i64>(0)).unwrap(), 1);
    // Good score with probe_rate 1 leads to a quick check.
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Probe);
    show("probe", &a);
    key(&mut a, KeyCode::Char('1'));
    assert_eq!(phase(&a), Phase::ProbeDone);
    show("probe answered", &a);
    assert_eq!(a.store.db.query_row("SELECT count(*) FROM probes", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Answering);
}

#[test]
fn grading_failure_falls_back_to_self_grade() {
    let Some(mut a) = app() else { return };
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Enter);
    let seq = {
        let s = a.session.as_mut().unwrap();
        s.answer = "x".into();
        s.seq += 1;
        s.phase = Phase::Grading;
        s.seq
    };
    a.on_job(Job::Graded(seq, Err("The Claude API is unavailable (529): overloaded.".into())));
    assert_eq!(phase(&a), Phase::SelfGrade);
    show("grading failed", &a);
}

#[test]
fn drill_contains_only_the_skill_and_climbs() {
    let Some(mut a) = app() else { return };
    key(&mut a, KeyCode::Enter);
    a.home_idx = 2;
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Skills);
    show("skills", &a);
    let target = a.drill_rows().iter().position(|r| r.skill.id == "syn.abl_absolute").unwrap();
    a.skill_idx = target;
    key(&mut a, KeyCode::Char('f'));
    assert_eq!(a.store.focus(), vec!["syn.abl_absolute".to_string()]);
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Card);
    show("drill card", &a);
    let ids: Vec<i64> = a.session.as_ref().unwrap().queue.iter().map(|q| q.1).collect();
    assert_eq!(ids.len(), 10);
    let mut last = -1.0;
    for id in &ids {
        let ex = a.store.load(crate::store::Source::Vulgate, *id).unwrap();
        assert!(ex.skills.iter().any(|s| s == "syn.abl_absolute"), "{}", ex.text);
        assert!(ex.difficulty >= last, "drill should climb in difficulty");
        last = ex.difficulty;
    }
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Answering);
    show("drill first sentence", &a);
}

#[test]
fn sources_narrow_practice_and_read_through_keeps_a_bookmark() {
    let Some(mut a) = app() else { return };
    a.probe_rate = 0.0;
    key(&mut a, KeyCode::Enter);
    a.home_idx = 5;
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Sources);
    key(&mut a, KeyCode::Down); // Mark
    key(&mut a, KeyCode::Char(' '));
    key(&mut a, KeyCode::Char('-'));
    show("sources", &a);
    key(&mut a, KeyCode::Enter);
    let scope = a.store.scope();
    assert_eq!(scope.items.len(), 1);
    assert_eq!(scope.items[0].to, 15);
    // Adaptive picks stay inside Mark 1-15.
    a.home_idx = 0;
    key(&mut a, KeyCode::Enter);
    for _ in 0..5 {
        let ex = a.session.as_ref().unwrap().ex.clone().unwrap();
        assert!(ex.citation.starts_with("Mark "), "{}", ex.citation);
        typed(&mut a, "x");
        key(&mut a, KeyCode::Enter);
        key(&mut a, KeyCode::Char('3'));
        key(&mut a, KeyCode::Enter);
    }
    key(&mut a, KeyCode::Esc);
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Home);
    // Read through John: consecutive sentences, bookmark advances.
    a.home_idx = 1;
    key(&mut a, KeyCode::Enter);
    a.src_idx = 3;
    show("read through picker", &a);
    key(&mut a, KeyCode::Enter);
    let first = a.session.as_ref().unwrap().ex.clone().unwrap();
    assert!(first.citation.starts_with("John 1:"), "{}", first.citation);
    typed(&mut a, "x");
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('4'));
    key(&mut a, KeyCode::Enter);
    let second = a.session.as_ref().unwrap().ex.clone().unwrap();
    assert_eq!(second.id, first.id + 1);
    assert_eq!(a.store.bookmark(first.book_id), Some(first.id));
}

#[test]
fn word_drill_finds_forms_and_lemmas() {
    let Some(mut a) = app() else { return };
    key(&mut a, KeyCode::Enter);
    a.home_idx = 2;
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('/'));
    typed(&mut a, "loquor");
    show("word drill prompt", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Session);
    let ex = a.session.as_ref().unwrap().ex.clone().unwrap();
    assert!(ex.words.iter().any(|w| w.lemma == "loquor"));
}

#[test]
fn compose_without_key_explains_itself() {
    let Some(mut a) = app() else { return };
    key(&mut a, KeyCode::Enter);
    a.home_idx = 3;
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Home);
    assert!(a.status.contains("API key"));
}

#[test]
fn composed_sentences_become_a_labelled_session() {
    let Some(mut a) = app() else { return };
    key(&mut a, KeyCode::Enter);
    let json = r#"[{"latin":"Pastor oves suas in montem ducit.","translation":"The shepherd leads his sheep onto the mountain.","note":"Reflexive possessive.","skills":["pron.reflexive"],"words":[{"form":"Pastor","lemma":"pastor","parse":"noun: nominative sg. masc.","gloss":"shepherd"},{"form":"oves","lemma":"ovis","parse":"noun: accusative pl. fem.","gloss":"sheep"},{"form":"suas","lemma":"suus","parse":"reflexive possessive: accusative pl. fem.","gloss":"his own"},{"form":"in","lemma":"in","parse":"preposition","gloss":"into"},{"form":"montem","lemma":"mons","parse":"noun: accusative sg. masc.","gloss":"mountain"},{"form":"ducit","lemma":"duco","parse":"verb: 3rd sg. present indicative active","gloss":"to lead"}]}]"#;
    let list: Vec<crate::ai::Composed> = serde_json::from_str(json).unwrap();
    a.on_job(Job::Composed("a shepherd".into(), Ok(list)));
    assert_eq!(a.screen, Screen::Session);
    let before = a.ability();
    show("composed", &a);
    let text = render(&a, 118, 34);
    assert!(text.contains("not Scripture"));
    typed(&mut a, "the shepherd leads his sheep to the mountain");
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('4'));
    assert_eq!(a.ability(), before, "composed sentences do not move the level");
    assert!(a.store.skill_states().contains_key("pron.reflexive"));
}

/// Live check of the remaining model calls. Needs a key; run with `cargo test live -- --ignored --nocapture`.
#[test]
#[ignore]
fn live_compose_focus_ask_and_gloss() {
    let Some(a) = app() else { return };
    let ai = crate::ai::Ai::from_config(&Config::load()).expect("no API key configured");
    let vocab = a.store.top_lemmas(600);
    let list = ai.compose("a storm at sea", 25.0, &["tense.imperfect".to_string()], &[], &vocab, 3).unwrap();
    assert_eq!(list.len(), 3);
    for c in &list {
        println!("{}\n  {}\n  skills {:?}  words {}\n  {}", c.latin, c.translation, c.skills, c.words.len(), c.note);
        assert!(!c.words.is_empty());
    }
    let plan = ai.plan_focus("I keep mixing up the perfect and imperfect, and leave gerundives for later").unwrap();
    println!("focus {:?} avoid {:?}\n  {}", plan.focus, plan.avoid, plan.reply);
    assert!(plan.focus.iter().any(|s| s == "tense.imperfect"));
    assert!(plan.avoid.iter().any(|s| s == "form.gerundive"));
    let id: i64 = a.store.db.query_row("SELECT id FROM c.sentences WHERE text = 'quo audito dixerunt illi'", [], |r| r.get(0)).unwrap();
    let ex = a.store.load(crate::store::Source::Vulgate, id).unwrap();
    let ans = ai.ask(&ex, "when they heard this they said", "why is audito ablative?").unwrap();
    println!("ask: {ans}");
    assert!(ans.len() > 40);
    let g = ai.gloss("clarifico", "verb").unwrap();
    println!("gloss: {g}");
    assert!(!g.is_empty() && g.len() < 80);
}
