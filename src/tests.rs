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
        if std::env::var("LINGUA_SKIP_CORPUS_TESTS").is_ok() {
            eprintln!("corpus not built; skipping (LINGUA_SKIP_CORPUS_TESTS is set)");
            return None;
        }
        panic!("No corpus at {}. Run `cargo run -- build-corpus` first, or set LINGUA_SKIP_CORPUS_TESTS=1 to skip these tests.", paths::corpus_db().display());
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

/// Open an item of the lower menu by its number (1-based).
fn menu(a: &mut App, n: usize) {
    a.home_idx = a.plan.len() + n - 1;
    key(a, KeyCode::Enter);
}

/// Leave the feedback screen, skipping any correction step.
fn on(a: &mut App) {
    key(a, KeyCode::Enter);
    while a.session.as_ref().map(|s| matches!(s.phase, Phase::Fix | Phase::FixDone)).unwrap_or(false) {
        key(a, KeyCode::Esc);
    }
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
        on(&mut a);
    }
    assert_eq!(phase(&a), Phase::Summary);
    show("summary", &a);
    assert_eq!(a.store.counted_attempts(), 10);
    assert!(a.store.lemmas_tracked() >= 1, "looked-up word should be queued for review");
    key(&mut a, KeyCode::Esc);
    assert_eq!(a.screen, Screen::Home);
    // Practise is ticked off and the cursor has moved to the next step.
    assert!(a.plan.iter().any(|s| s.title.starts_with("Practise") && s.done));
    assert!(!a.plan[a.home_idx].done);
    show("home after practice", &a);
    // Progress screen renders with data.
    menu(&mut a, 7);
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
        on(&mut a);
    }
    key(&mut a, KeyCode::Esc);
    let up = a.ability();
    assert!(up > start + 5.0, "level should rise: {start} -> {up}");
    menu(&mut a, 1);
    for _ in 0..10 {
        ctrl(&mut a, 'r');
        assert_eq!(phase(&a), Phase::Feedback);
        on(&mut a);
    }
    assert!(a.ability() < up - 5.0, "level should fall after giving up: {up} -> {}", a.ability());
    assert!(!(a.store.scalar("SELECT count(*) FROM review WHERE user_id=?1", vec![]) == 0), "failures are queued for review");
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
        assert!(states[first].bad > 0.0, "wrong skill recorded as failure");
    }
    assert_eq!(a.store.scalar("SELECT count(*) FROM lemma_state WHERE user_id=?1 AND lemma=?2", crate::vals![&lemma]), 1);
    // Good score with probe_rate 1 leads to a quick check.
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Probe);
    show("probe", &a);
    key(&mut a, KeyCode::Char('1'));
    assert_eq!(phase(&a), Phase::ProbeDone);
    show("probe answered", &a);
    assert_eq!(a.store.scalar("SELECT count(*) FROM probes WHERE user_id=?1", vec![]), 1);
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
    menu(&mut a, 3);
    assert_eq!(a.screen, Screen::Skills);
    show("skills", &a);
    let target = a.drill_rows().iter().position(|r| matches!(r, crate::app::DrillRow::Skill(r) if r.skill.id == "syn.abl_absolute")).unwrap();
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
    menu(&mut a, 6);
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
    menu(&mut a, 1);
    for _ in 0..5 {
        let ex = a.session.as_ref().unwrap().ex.clone().unwrap();
        assert!(ex.citation.starts_with("Mark "), "{}", ex.citation);
        typed(&mut a, "x");
        key(&mut a, KeyCode::Enter);
        key(&mut a, KeyCode::Char('3'));
        on(&mut a);
    }
    key(&mut a, KeyCode::Esc);
    key(&mut a, KeyCode::Esc);
    assert_eq!(a.screen, Screen::Home);
    // Read John sentence by sentence: consecutive sentences, bookmark advances.
    menu(&mut a, 2);
    a.src_idx = 3;
    show("read through picker", &a);
    key(&mut a, KeyCode::Char('s'));
    let first = a.session.as_ref().unwrap().ex.clone().unwrap();
    assert!(first.citation.starts_with("John 1:"), "{}", first.citation);
    typed(&mut a, "x");
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('4'));
    on(&mut a);
    let second = a.session.as_ref().unwrap().ex.clone().unwrap();
    assert_eq!(second.id, first.id + 1);
    assert_eq!(a.store.bookmark(first.book_id), Some(first.id));
}

#[test]
fn word_drill_finds_forms_and_lemmas() {
    let Some(mut a) = app() else { return };
    key(&mut a, KeyCode::Enter);
    menu(&mut a, 3);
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
    menu(&mut a, 4);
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

fn fresh() -> Option<App> {
    let mut a = app()?;
    a.probe_rate = 0.0;
    key(&mut a, KeyCode::Enter); // placement
    Some(a)
}

fn grade(score: i64, skills: &[String], wrong_first: bool) -> Grade {
    Grade {
        score,
        verdict: if score >= 90 { "correct".into() } else { "major_errors".into() },
        skill_results: skills.iter().enumerate().map(|(i, k)| SkillResult { skill: k.clone(), result: if wrong_first && i == 0 { "wrong".into() } else { "correct".into() } }).collect(),
        errors: if score >= 80 {
            vec![]
        } else {
            vec![GradeError { token_indices: vec![0, 1], latin: "quo audito".into(), learner_wrote: "who heard".into(), should_be: "when they heard this".into(), explanation: "An ablative absolute.".into(), kind: "syntax".into() }]
        },
        missed_lemmas: vec![],
        feedback: "Feedback.".into(),
        good_translation: "When they heard this, they said.".into(),
        from_memory_suspected: false,
    }
}

/// Submit the current sentence as if the model had graded it.
fn graded(a: &mut App, score: i64, wrong_first: bool) {
    let (seq, skills) = {
        let s = a.session.as_mut().unwrap();
        s.answer = "an answer".into();
        s.seq += 1;
        s.phase = Phase::Grading;
        (s.seq, s.ex.as_ref().unwrap().skills.clone())
    };
    a.on_job(Job::Graded(seq, Ok(grade(score, &skills, wrong_first))));
}

#[test]
fn fresh_plan_points_at_practice_then_reading() {
    let Some(a) = fresh() else { return };
    assert_eq!(a.plan.len(), 2);
    assert!(a.plan[0].title.starts_with("Practise"));
    assert!(a.plan[1].title.starts_with("Read"));
    assert_eq!(a.home_idx, 0);
    show("home fresh", &a);
}

#[test]
fn words_become_known_after_three_successes_and_unknown_after_a_lookup() {
    let Some(mut a) = fresh() else { return };
    // A lemma well outside the assumed range for level 20.
    let lemma: String = a.store.corpus.query_row("SELECT lemma FROM lemmas WHERE rank = 900", [], |r| r.get(0)).unwrap();
    assert!(!a.store.known_lemmas().contains(&lemma));
    for _ in 0..3 {
        crate::learner::credit_lemma(&a.store, &lemma, 1.0).unwrap();
    }
    assert!(a.store.known_lemmas().contains(&lemma));
    crate::learner::lapse_lemma(&a.store, &lemma).unwrap();
    assert!(!a.store.known_lemmas().contains(&lemma), "a looked-up word is no longer known");
    // A common word is assumed known until it is looked up.
    assert!(a.store.known_lemmas().contains("dico"));
    crate::learner::lapse_lemma(&a.store, "dico").unwrap();
    assert!(!a.store.known_lemmas().contains("dico"));
    let cov = a.store.coverage();
    assert!(cov.of_text > 0.5 && cov.of_text < 1.0, "{}", cov.of_text);
    // Practice keeps unknown words to a couple per sentence.
    let mut few = 0;
    for _ in 0..40 {
        let id = crate::select::pick_adaptive(&a.store, &[]).unwrap();
        let ex = a.store.load(crate::store::Source::Vulgate, id).unwrap();
        let lemmas: Vec<String> = ex.words.iter().map(|w| w.lemma.clone()).collect();
        if crate::select::unknown_words(&a.store, &lemmas).len() <= 2 {
            few += 1;
        }
    }
    assert!(few >= 34, "only {few} of 40 picks had two or fewer unknown words");
    a.quit = true;
}

#[test]
fn a_miss_leads_to_a_correction_step() {
    let Some(mut a) = fresh() else { return };
    key(&mut a, KeyCode::Enter);
    graded(&mut a, 55, true);
    assert_eq!(phase(&a), Phase::Feedback);
    show("feedback before fix", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Fix);
    show("fix", &a);
    typed(&mut a, "when they heard that");
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::FixDone);
    assert!(a.session.as_ref().unwrap().fixes[0].matched);
    show("fix done", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Answering, "moves on after the correction");
    // A good answer has nothing to fix.
    graded(&mut a, 95, false);
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Answering);
}

#[test]
fn correction_matching_is_lenient_but_not_blind() {
    use crate::app::close_enough;
    assert!(close_enough("when they had heard this", "when they heard this"));
    assert!(close_enough("he was saying", "was saying"));
    assert!(!close_enough("who heard him", "when they heard this"));
    assert!(!close_enough("he said", "he will come and destroy"));
}

#[test]
fn repeated_misses_are_named_and_offered_as_a_drill() {
    let Some(mut a) = fresh() else { return };
    assert!(crate::learner::recommend(&a.store).is_none());
    for _ in 0..3 {
        crate::learner::record_skill(&a.store, "tense.imperfect", 0.0, 1.0).unwrap();
    }
    crate::learner::record_skill(&a.store, "tense.imperfect", 1.0, 1.0).unwrap();
    let rec = crate::learner::recommend(&a.store).expect("a recommendation");
    assert_eq!(rec.skill.id, "tense.imperfect");
    assert_eq!((rec.misses, rec.total), (3, 4));
    assert!(rec.contrast.is_none());
    // When the skill it is confused with is slipping too, the mixed drill is suggested.
    for _ in 0..2 {
        crate::learner::record_skill(&a.store, "tense.perfect", 0.0, 1.0).unwrap();
    }
    let rec = crate::learner::recommend(&a.store).unwrap();
    assert_eq!(rec.contrast.map(|c| c.id), Some("perfect-imperfect"));
    // It shows up in today's plan and on the session summary.
    a.refresh_home();
    assert!(a.plan.iter().any(|s| s.title.contains("Perfect or imperfect")));
    show("home with drill", &a);
    key(&mut a, KeyCode::Enter); // practise
    typed(&mut a, "x");
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('4'));
    key(&mut a, KeyCode::Esc); // finish early -> summary
    assert_eq!(phase(&a), Phase::Summary);
    show("summary with offer", &a);
    key(&mut a, KeyCode::Char('d'));
    assert_eq!(phase(&a), Phase::Card);
    assert_eq!(a.session.as_ref().unwrap().mode, crate::app::Mode::Contrast);
}

#[test]
fn contrast_drill_mixes_both_kinds_and_asks_which_first() {
    let Some(mut a) = fresh() else { return };
    menu(&mut a, 3);
    let idx = a.drill_rows().iter().position(|r| matches!(r, crate::app::DrillRow::Contrast(c, _) if c.id == "passive-deponent")).unwrap();
    a.skill_idx = idx;
    show("skills with contrasts", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Card);
    show("contrast card", &a);
    let ids: Vec<i64> = a.session.as_ref().unwrap().queue.iter().map(|q| q.1).collect();
    let (mut pas, mut dep) = (0, 0);
    for id in &ids {
        let ex = a.store.load(crate::store::Source::Vulgate, *id).unwrap();
        let p = ex.skills.iter().any(|s| s == "voice.passive");
        let d = ex.skills.iter().any(|s| s == "verb.deponent");
        assert!(p != d, "each sentence has exactly one of the pair: {}", ex.text);
        pas += p as usize;
        dep += d as usize;
    }
    assert_eq!((pas, dep), (5, 5));
    key(&mut a, KeyCode::Enter);
    assert_eq!(phase(&a), Phase::Spot);
    show("spot", &a);
    let correct = a.session.as_ref().unwrap().probe.as_ref().unwrap().correct;
    key(&mut a, KeyCode::Char(if correct == 0 { '1' } else { '2' }));
    assert_eq!(phase(&a), Phase::Answering);
    assert_eq!(a.session.as_ref().unwrap().note.as_ref().map(|n| n.0), Some(true));
    show("after spot", &a);
    assert_eq!(a.store.scalar("SELECT count(*) FROM probes WHERE user_id=?1 AND correct=1", vec![]), 1);
    // The attempt is stored under the contrast's name, so the plan knows it was drilled today.
    typed(&mut a, "x");
    key(&mut a, KeyCode::Enter);
    key(&mut a, KeyCode::Char('4'));
    assert_eq!(a.store.drilled_today(), vec!["passive-deponent".to_string()]);
}

#[test]
fn passage_offline_translates_only_marked_sentences() {
    let Some(mut a) = fresh() else { return };
    menu(&mut a, 2);
    a.src_idx = 1; // Mark
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Passage);
    let (n, second, last, book) = {
        let p = a.passage.as_ref().unwrap();
        (p.sents.len(), p.sents[1].id, p.sents.last().unwrap().id, p.book_id)
    };
    assert_eq!(n, 6);
    key(&mut a, KeyCode::Right);
    key(&mut a, KeyCode::Char('p'));
    key(&mut a, KeyCode::Down);
    show("passage reading", &a);
    assert_eq!(a.store.lemmas_tracked(), 1, "a lookup while reading queues the word");
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.passage.as_ref().unwrap().phase, crate::app::PPhase::Mark);
    typed(&mut a, "2");
    show("passage mark", &a);
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.screen, Screen::Session);
    let s = a.session.as_ref().unwrap();
    assert_eq!(s.mode, crate::app::Mode::Passage);
    assert_eq!((s.target, s.ex.as_ref().unwrap().id), (1, second));
    assert_eq!(a.store.bookmark(book), Some(last));
    // Reading is ticked off for today and the next passage starts where this one ended.
    key(&mut a, KeyCode::Esc);
    assert!(a.plan.iter().any(|s| s.title.starts_with("Read on in Mark") && s.done));
    a.start_passage(book);
    assert_eq!(a.passage.as_ref().unwrap().sents[0].id, last + 1);
}

#[test]
fn passage_questions_decide_what_is_translated() {
    use crate::ai::{PQuestion, PResult};
    let Some(mut a) = fresh() else { return };
    a.start_passage(4);
    let seq = {
        let p = a.passage.as_mut().unwrap();
        p.questions = Some(Ok(vec![
            PQuestion { question: "Who was with God?".into(), sentence: 2, answer: "The Word".into() },
            PQuestion { question: "What was made through him?".into(), sentence: 4, answer: "All things".into() },
        ]));
        p.seq
    };
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.passage.as_ref().unwrap().phase, crate::app::PPhase::Questions);
    typed(&mut a, "the word");
    show("passage question", &a);
    key(&mut a, KeyCode::Enter);
    typed(&mut a, "light");
    // No model in tests: stand in for the checking request.
    {
        let p = a.passage.as_mut().unwrap();
        p.answers.push("light".into());
        p.phase = crate::app::PPhase::Checking;
    }
    a.on_job(Job::Checked(seq, Ok(vec![
        PResult { result: "correct".into(), comment: "Yes.".into() },
        PResult { result: "wrong".into(), comment: "omnia is 'all things'.".into() },
    ])));
    assert_eq!(a.passage.as_ref().unwrap().phase, crate::app::PPhase::Results);
    show("passage results", &a);
    let fourth = a.passage.as_ref().unwrap().sents[3].id;
    let understood = a.passage.as_ref().unwrap().sents[1].skills.clone();
    key(&mut a, KeyCode::Enter);
    let s = a.session.as_ref().unwrap();
    assert_eq!((s.target, s.ex.as_ref().unwrap().id), (1, fourth), "only the missed sentence is translated");
    if let Some(k) = understood.first() {
        assert!(a.store.skill_states().get(k).map(|st| st.ok > 0.0).unwrap_or(false), "understood sentence earns light skill credit");
    }
}

#[test]
fn every_new_screen_renders_small() {
    let Some(mut a) = fresh() else { return };
    a.start_passage(1);
    let _ = render(&a, 50, 14);
    let _ = render(&a, 200, 60);
}

#[test]
#[ignore]
fn live_questions_only() {
    let Some(a) = app() else { return };
    let ai = crate::ai::Ai::from_config(&Config::load()).expect("no API key configured");
    let book: i64 = std::env::var("BOOK").ok().and_then(|b| b.parse().ok()).unwrap_or(2);
    let sents: Vec<_> = crate::select::read_through(&a.store, book, 6).iter().map(|i| a.store.load(crate::store::Source::Vulgate, *i).unwrap()).collect();
    for s in &sents {
        println!("{} | {}", s.citation, s.text);
    }
    println!("{:?}", ai.passage_questions(&sents, 3).map(|q| q.len()));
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
    let id: i64 = a.store.corpus.query_row("SELECT id FROM sentences WHERE text = 'quo audito dixerunt illi'", [], |r| r.get(0)).unwrap();
    let ex = a.store.load(crate::store::Source::Vulgate, id).unwrap();
    let ans = ai.ask(&ex, "when they heard this they said", "why is audito ablative?").unwrap();
    println!("ask: {ans}");
    assert!(ans.len() > 40);
    let sents: Vec<_> = crate::select::read_through(&a.store, 2, 6).iter().map(|i| a.store.load(crate::store::Source::Vulgate, *i).unwrap()).collect();
    let qs = ai.passage_questions(&sents, 3).unwrap();
    for q in &qs {
        println!("Q (sentence {}): {}\n   model answer: {}", q.sentence, q.question, q.answer);
    }
    assert_eq!(qs.len(), 3);
    let answers = vec![qs[0].answer.clone(), "I have no idea".to_string(), "a purple elephant".to_string()];
    let res = ai.check_answers(&sents, &qs, &answers).unwrap();
    for r in &res {
        println!("   {} : {}", r.result, r.comment);
    }
    assert_eq!(res[0].result, "correct");
    assert_eq!(res[1].result, "wrong");
    assert_eq!(res[2].result, "wrong");
    let g = ai.gloss("clarifico", "verb").unwrap();
    println!("gloss: {g}");
    assert!(!g.is_empty() && g.len() < 80);
}
