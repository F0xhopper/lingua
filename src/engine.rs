//! The tutor as a state machine for the web service. Each request loads the learner's saved
//! state, applies one action and saves it again, so a session can be left on one device and
//! picked up on another. Work for the model is handed back as a `Job`, run without holding
//! any lock, and folded in afterwards with `complete`.

use crate::ai::{Ai, Composed, Easier, FocusPlan, Grade, PQuestion, PResult};
use crate::learner::{self, Applied, Outcome, Recommendation, Status, CONTRASTS};
use crate::paths::{self, DAY};
use crate::select;
use crate::skills::{self, SKILLS};
use crate::store::{Exercise, Scope, ScopeItem, SkillState, Source, Store};
use crate::vals;
use anyhow::{bail, Result};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Card,
    Spot,
    Answering,
    Grading,
    SelfGrade,
    Feedback,
    AskWaiting,
    Fix,
    FixDone,
    Probe,
    ProbeDone,
    Summary,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PPhase {
    Reading,
    Questions,
    Checking,
    Results,
    Mark,
    /// The passage once more at the end, now that it has been worked through, with the
    /// English there to be shown.
    Again,
    /// Finished: what the reading came to, before going on.
    Done,
}

/// What a finished passage came to, shown when it is done.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Recap {
    pub words: usize,
    pub lookups: usize,
    pub asked: usize,
    pub right: f64,
    /// The level before and after, when the reading moved it.
    pub before: f64,
    pub after: f64,
    /// Sentences translated afterwards, and their average score (0 to 1).
    pub translated: usize,
    pub average: f64,
    /// The chapter this passage brought to an end ("John 1"), and the book, if it did.
    pub chapter: Option<String>,
    pub book: Option<String>,
    pub words_today: i64,
    pub words_total: i64,
    pub streak: i64,
    /// Look-ups per hundred words in this passage, and over the five before it.
    pub rate: f64,
    pub usual: Option<f64>,
    /// Milestones this passage reached.
    pub milestones: Vec<String>,
    /// True when it was read in easier Latin first.
    #[serde(default)]
    pub eased: bool,
    /// Words a minute in this passage, and over the five before it, where they were timed.
    #[serde(default)]
    pub pace: Option<f64>,
    #[serde(default)]
    pub usual_pace: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Probe {
    pub word: usize,
    pub question: String,
    pub options: Vec<String>,
    pub correct: usize,
    pub skill: String,
    pub chosen: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Card {
    pub title: String,
    pub text: String,
    pub example: Option<Exercise>,
    /// True for a card shown in the middle of a session, the first time a construction is
    /// met: the sentence that has it is already chosen and follows the card.
    #[serde(default)]
    pub intro: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FixItem {
    pub tokens: Vec<usize>,
    pub latin: String,
    pub expected: String,
    pub whole: bool,
    pub typed: Option<String>,
    pub matched: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub mode: String,
    pub label: String,
    pub queue: VecDeque<(Source, i64)>,
    pub target: usize,
    pub done: usize,
    pub ex: Option<Exercise>,
    pub phase: Phase,
    pub glossed: BTreeSet<usize>,
    pub parsed: BTreeSet<usize>,
    /// Words marked "not sure" without looking them up.
    pub unsure: BTreeSet<usize>,
    pub retry: bool,
    pub gave_up: bool,
    pub grade: Option<Grade>,
    pub applied: Option<Applied>,
    pub answer: String,
    pub qa: Vec<(String, String)>,
    pub probe: Option<Probe>,
    pub scores: Vec<f64>,
    pub start_ability: f64,
    pub seen: Vec<i64>,
    pub card: Option<Card>,
    pub seq: u64,
    pub error: Option<String>,
    pub probes_right: usize,
    pub probes_asked: usize,
    pub tag: Option<String>,
    pub contrast: Option<String>,
    pub note: Option<(bool, String)>,
    pub fixes: Vec<FixItem>,
    pub fix_idx: usize,
    pub fixes_done: bool,
    pub learned: Vec<String>,
    pub new_words: Vec<String>,
    /// The words in the sentence never met before: looking one of them up costs nothing.
    #[serde(default)]
    pub free: Vec<String>,
    /// Words put into the review schedule during this session.
    pub stored: Vec<String>,
    /// When the current wait for the model began (grading, or a question).
    #[serde(default)]
    pub waiting_since: i64,
    /// In the placement check: the difficulty being tried now.
    #[serde(default)]
    pub place: Option<f64>,
    /// When writing Latin: true once the learner has asked to see the words to use.
    #[serde(default)]
    pub bank: bool,
    /// The passage these sentences came from, to be read through once more when they are done.
    #[serde(default)]
    pub after: Option<Box<Passage>>,
    /// How many constructions have been explained on first meeting in this session.
    #[serde(default)]
    pub intros: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Passage {
    pub book_id: i64,
    pub title: String,
    pub sents: Vec<Exercise>,
    pub phase: PPhase,
    pub glossed: BTreeSet<usize>,
    pub parsed: BTreeSet<usize>,
    /// None while the questions are still being written.
    pub questions: Option<Result<Vec<PQuestion>, String>>,
    pub waiting: bool,
    pub answers: Vec<String>,
    pub results: Vec<PResult>,
    pub seq: u64,
    /// True when this passage has been read before and is being read again.
    pub reread: bool,
    /// When the passage was opened, or its answers sent for checking.
    #[serde(default)]
    pub since: i64,
    /// Reading on: no questions and nothing to translate, one passage after another.
    #[serde(default)]
    pub free: bool,
    /// What the questions are kept under, for every learner who reads the same passage.
    #[serde(default)]
    pub qkey: Option<String>,
    #[serde(default)]
    pub recap: Option<Recap>,
    /// The passage in easier Latin, to be read first when the original is too much: None
    /// until it is asked for, and an empty list while it is being written.
    #[serde(default)]
    pub easier: Option<Result<Vec<Easier>, String>>,
    /// When the passage was opened, and how long it was before the learner said they had
    /// read it: the reading itself, before any questions.
    #[serde(default)]
    pub opened: i64,
    #[serde(default)]
    pub secs: Option<i64>,
}

impl Passage {
    fn locate(&self, pos: usize) -> Option<(usize, usize)> {
        let mut left = pos;
        for (i, ex) in self.sents.iter().enumerate() {
            if left < ex.words.len() {
                return Some((i, left));
            }
            left -= ex.words.len();
        }
        None
    }
    /// The sentences to be translated after the questions: those whose question was answered
    /// wrongly, in order, and no more than `PASSAGE_REDO` of them. A partly right answer
    /// is not one.
    fn to_redo(&self) -> Vec<usize> {
        let mut out: Vec<usize> = Vec::new();
        for (q, r) in self.questions().iter().zip(&self.results) {
            // A question on the whole passage points at no one sentence to translate.
            let Some(i) = q.at() else { continue };
            if r.result == "wrong" && i < self.sents.len() && !out.contains(&i) && out.len() < PASSAGE_REDO {
                out.push(i);
            }
        }
        out
    }
    fn questions(&self) -> &[PQuestion] {
        match &self.questions {
            Some(Ok(q)) => q,
            _ => &[],
        }
    }
}

/// Everything saved between requests.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    pub session: Option<Session>,
    pub passage: Option<Passage>,
    /// A one-off message for the learner, shown once.
    pub notice: Option<String>,
    /// True while sentences are being composed.
    #[serde(default)]
    pub composing: bool,
    #[serde(default)]
    pub pseq: u64,
    /// Which compose request the app is waiting for.
    #[serde(default)]
    pub compose_seq: u64,
    /// The conversation with the tutor.
    #[serde(default)]
    pub tutor: Vec<crate::tutor::Turn>,
}

impl State {
    pub fn load(store: &Store) -> State {
        store.session_state().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self, store: &Store) -> Result<()> {
        store.save_session_state(&serde_json::to_string(self)?)
    }
}

/// The longest translation or correction accepted, in characters. The longest sentence in
/// the corpus translates in well under this.
const MAX_ANSWER: usize = 2000;
/// The longest question accepted.
const MAX_QUESTION: usize = 600;
/// How long a request to the model may be outstanding before the wait is given up on.
const WAIT_LIMIT: i64 = 300;

/// What the learner asks the tutor to do.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    // Starting something.
    /// The next step of today's plan, or the one at `index` when a particular step is chosen.
    Step {
        #[serde(default)]
        index: Option<usize>,
    },
    /// A few sentences of rising difficulty, to find where to start.
    Placement,
    /// English sentences to put into Latin.
    Write,
    Practise,
    Review,
    Warmup,
    Recommended,
    Drill { skill: String },
    Contrast { id: String },
    Word { text: String },
    Read { book_id: Option<i64> },
    /// Read on with no questions: the next passage of a book, then the one after, until the
    /// learner stops.
    ReadOn {
        #[serde(default)]
        book_id: Option<i64>,
    },
    ReadSentences { book_id: i64 },
    Reread,
    Compose { topic: String },
    FocusText { text: String },
    // In a sentence.
    CardContinue,
    Spot { choice: usize },
    Gloss { word: usize },
    Parse { word: usize },
    Unsure { word: usize },
    /// When writing Latin: show the dictionary forms of the words the sentence needs.
    WordBank,
    /// A first-time explanation has been read and should not be shown again.
    Seen { guide: String },
    Answer { text: String },
    Reveal,
    /// In the placement check: how well a sentence was read, from 1 (lost) to 4 (fully).
    Rate { rating: usize },
    GiveUp,
    Skip,
    CancelWait,
    Next,
    Retry,
    Ask { question: String },
    Fix { text: String },
    FixNext,
    FixSkip,
    Probe { choice: usize },
    ProbeNext,
    End,
    Continue,
    Close,
    // In a passage.
    PGloss { pos: usize },
    PParse { pos: usize },
    PProceed,
    /// Ask for the passage in easier Latin, to read before the original.
    PEasier,
    PAnswers { answers: Vec<String> },
    PMark { sentences: Vec<usize> },
    /// Leave the results. `unsure` are sentences no question was asked about that the
    /// learner did not follow: they are translated along with the ones answered wrongly.
    PFinish {
        #[serde(default)]
        unsure: Vec<usize>,
    },
    /// The last read-through is finished.
    PDone,
}

/// Work for the model.
pub enum Job {
    Grade { seq: u64, ex: Box<Exercise>, answer: String, hints: Vec<String> },
    GradeLatin { seq: u64, ex: Box<Exercise>, answer: String },
    Ask { seq: u64, ex: Box<Exercise>, answer: String, question: String },
    Questions { seq: u64, sents: Vec<Exercise>, n: usize },
    Easier { seq: u64, sents: Vec<Exercise> },
    Check { seq: u64, sents: Vec<Exercise>, qs: Vec<PQuestion>, answers: Vec<String> },
    Compose { seq: u64, topic: String, ability: f64, focus: Vec<String>, avoid: Vec<String>, vocab: Vec<String> },
    Focus { wish: String },
    Gloss { lemma: String, parse: String },
}

impl Job {
    /// Jobs the learner does not wait for: the reply is folded in when it arrives.
    pub fn background(&self) -> bool {
        matches!(self, Job::Questions { .. } | Job::Gloss { .. } | Job::Easier { .. })
    }

    /// For tests: what a job comes to with no model. An answer is given the score written in
    /// it (the first number, or 90), with one error to correct when that is under 80. The
    /// rest fail as they do when the model cannot be reached.
    pub fn stub(self) -> Done {
        let canned = |ex: &Exercise, answer: &str| {
            let digits: String = answer.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
            let score = digits.parse::<i64>().unwrap_or(90).clamp(0, 100);
            let good = score >= 80;
            Grade {
                score,
                verdict: if good { "correct" } else { "major_errors" }.into(),
                skill_results: ex.skills.iter().map(|k| crate::ai::SkillResult { skill: k.clone(), result: if good { "correct" } else { "wrong" }.into() }).collect(),
                errors: if good {
                    Vec::new()
                } else {
                    let first = ex.words.first().map(|w| w.form.clone()).unwrap_or_default();
                    vec![crate::ai::GradeError { token_indices: vec![0], latin: first, learner_wrote: String::new(), should_be: "the right words".into(), explanation: "A canned correction.".into(), kind: "vocabulary".into() }]
                },
                missed_lemmas: Vec::new(),
                feedback: "A canned grade.".into(),
                good_translation: "A canned translation.".into(),
                from_memory_suspected: false,
            }
        };
        let off = || "The model is not available on this server.".to_string();
        match self {
            Job::Grade { seq, ex, answer, .. } | Job::GradeLatin { seq, ex, answer } => Done::Graded { seq, res: Ok(canned(&ex, &answer)) },
            Job::Ask { seq, .. } => Done::Answer { seq, res: Ok("A canned answer.".into()) },
            // "offline" is what a passage is given when no questions are to be asked of it.
            Job::Questions { seq, .. } => Done::Questions { seq, res: Err("offline".into()) },
            Job::Easier { seq, .. } => Done::Easier { seq, res: Err(off()) },
            Job::Check { seq, .. } => Done::Checked { seq, res: Err(off()) },
            Job::Compose { seq, topic, .. } => Done::Composed { seq, topic, res: Err(off()) },
            Job::Focus { .. } => Done::Focus { res: Err(off()) },
            Job::Gloss { lemma, .. } => Done::Gloss { lemma, res: Err(off()) },
        }
    }

    /// Run the job. This blocks on the network, so call it off the request thread.
    pub fn run(self, ai: &Ai) -> Done {
        let s = |e: anyhow::Error| e.to_string();
        match self {
            Job::Grade { seq, ex, answer, hints } => Done::Graded { seq, res: ai.grade(&ex, &answer, &hints).map_err(s) },
            Job::GradeLatin { seq, ex, answer } => Done::Graded { seq, res: ai.grade_latin(&ex, &answer).map_err(s) },
            Job::Ask { seq, ex, answer, question } => Done::Answer { seq, res: ai.ask(&ex, &answer, &question).map_err(s) },
            Job::Questions { seq, sents, n } => Done::Questions { seq, res: ai.passage_questions(&sents, n).map_err(s) },
            Job::Easier { seq, sents } => Done::Easier { seq, res: ai.easier(&sents).map_err(s) },
            Job::Check { seq, sents, qs, answers } => Done::Checked { seq, res: ai.check_answers(&sents, &qs, &answers).map_err(s) },
            Job::Compose { seq, topic, ability, focus, avoid, vocab } => {
                let res = ai.compose(&topic, ability, &focus, &avoid, &vocab, 5).map_err(s);
                Done::Composed { seq, topic, res }
            }
            Job::Focus { wish } => Done::Focus { res: ai.plan_focus(&wish).map_err(s) },
            Job::Gloss { lemma, parse } => {
                let res = ai.gloss(&lemma, &parse).map_err(s);
                Done::Gloss { lemma, res }
            }
        }
    }
}

/// The result of a job.
pub enum Done {
    Graded { seq: u64, res: Result<Grade, String> },
    Answer { seq: u64, res: Result<String, String> },
    Questions { seq: u64, res: Result<Vec<PQuestion>, String> },
    Easier { seq: u64, res: Result<Vec<Easier>, String> },
    Checked { seq: u64, res: Result<Vec<PResult>, String> },
    Composed { seq: u64, topic: String, res: Result<Vec<Composed>, String> },
    Focus { res: Result<FocusPlan, String> },
    Gloss { lemma: String, res: Result<String, String> },
}

#[derive(Clone)]
enum StepKind {
    Review,
    Practise,
    Drill(Recommendation),
    Read,
    Reread,
}

#[derive(Clone)]
struct Step {
    kind: StepKind,
    title: String,
    reason: String,
    done: bool,
}

impl Step {
    fn code(&self) -> &'static str {
        match self.kind {
            StepKind::Review => "review",
            StepKind::Practise => "practise",
            StepKind::Drill(_) => "drill",
            StepKind::Read => "read",
            StepKind::Reread => "reread",
        }
    }
    fn json(&self) -> Value {
        json!({"kind": self.code(), "title": self.title, "reason": self.reason, "done": self.done})
    }
}

pub struct Engine<'a> {
    pub store: &'a Store,
    pub ai_on: bool,
    /// Sentences in a drill or a review.
    pub session_length: usize,
    /// Sentences in a reading passage.
    pub passage_length: usize,
    /// Passages to read each day: the main part of the plan.
    pub passages_per_day: usize,
    /// Sentences to translate each day: the short accuracy check beside the reading.
    pub practice_goal: usize,
    /// Probability of a follow-up question after a good answer. Tests set this to 0 or 1.
    pub probe_rate: f64,
    /// Whether a construction is explained the first time a sentence brings it. On unless
    /// the learner has turned it off.
    pub explain_new: bool,
}

/// The most sentences of a passage translated after it: reading is not to turn into a test.
const PASSAGE_REDO: usize = 2;
/// The most constructions explained on first meeting in one session.
const INTROS_PER_SESSION: usize = 2;

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

impl<'a> Engine<'a> {
    pub fn new(store: &'a Store, ai_on: bool) -> Engine<'a> {
        let num = |key: &str, default: usize, lo: usize, hi: usize| store.pref(key).and_then(|v| v.parse::<usize>().ok()).unwrap_or(default).clamp(lo, hi);
        Engine {
            store,
            ai_on,
            session_length: num("session_length", 10, 3, 30),
            passage_length: num("passage_length", 6, 3, 12),
            passages_per_day: num("passages_per_day", 2, 1, 6),
            practice_goal: num("practice_goal", 5, 3, 20),
            probe_rate: 0.4,
            explain_new: store.pref("explain_new").as_deref() != Some("off"),
        }
    }

    fn ability(&self) -> f64 {
        self.store.ability().unwrap_or(learner::START_LEVEL)
    }

    // ---------------------------------------------------------------- today's plan

    /// Today's steps. Reading is the main thing: a set number of passages in the book being
    /// read. Review of what is due, a short practice and a drill support it.
    fn plan(&self) -> Vec<Step> {
        let mut steps = Vec::new();

        // Read: the next passages of the current book, or of the recommended one.
        let read_today = self.store.done_today("reading") as usize;
        let goal = self.passages_per_day;
        let count = |n: usize| if n == 1 { "a passage".to_string() } else { format!("{n} passages") };
        steps.push(match self.store.recommended_book() {
            Some(b) => {
                let place = self.store.bookmark(b.id).and_then(|id| self.store.load(Source::Vulgate, id).ok()).map(|ex| ex.citation);
                Step {
                    kind: StepKind::Read,
                    title: format!("Read {} in {}", count(goal), b.name),
                    reason: match (read_today, place) {
                        (0, Some(p)) => format!("carrying on after {p}"),
                        (0, None) => "from the beginning: the easiest book to start with".into(),
                        (n, _) => format!("{} of {goal} read today", n.min(goal)),
                    },
                    done: read_today >= goal,
                }
            }
            None => Step { kind: StepKind::Read, title: "Read".into(), reason: "you have read every book: choose one to read again".into(), done: true },
        });

        if let Some((_, first, _)) = self.store.reread_due() {
            let place = self.store.load(Source::Vulgate, first).map(|e| e.citation).unwrap_or_default();
            steps.push(Step { kind: StepKind::Reread, title: "Read a passage again".into(), reason: format!("from {place}, read a few days ago"), done: false });
        }

        let due = select::reviews_waiting(self.store);
        let reviewed = self.store.done_today("review");
        if due > 0 || reviewed > 0 {
            let n = due.min(self.session_length);
            steps.push(Step {
                kind: StepKind::Review,
                title: if due > 0 { format!("Review {n} sentence{} and words that are due", plural(n)) } else { "Review".into() },
                reason: if due > 0 { "they are due again today".into() } else { format!("{reviewed} reviewed today") },
                done: due == 0,
            });
        }

        let practised = self.store.done_today("adaptive") as usize;
        let goal = self.practice_goal;
        steps.push(Step {
            kind: StepKind::Practise,
            title: format!("Translate {goal} sentences"),
            reason: if practised == 0 { "a short check on accuracy, mostly from what you are reading".into() } else { format!("{} of {goal} done today", practised.min(goal)) },
            done: practised >= goal,
        });

        let drilled = self.store.drilled_today();
        if let Some(tag) = drilled.first() {
            // One drill a day is the plan; further ones stay available under Practise.
            let name = learner::contrast(tag).map(|c| c.name).or_else(|| skills::skill(tag).map(|s| s.name)).unwrap_or("a skill");
            steps.push(Step { kind: StepKind::Practise, title: format!("Drill: {name}"), reason: "drilled today".into(), done: true });
        } else if let Some(rec) = learner::recommend(self.store) {
            steps.push(Step { title: rec.title(), reason: rec.reason(), kind: StepKind::Drill(rec), done: false });
        }
        steps
    }

    fn run_step(&self, st: &mut State, step: Step) -> Result<Option<Job>> {
        match step.kind {
            StepKind::Review => self.start_review(st),
            StepKind::Practise => self.start_adaptive(st),
            StepKind::Drill(rec) => self.start_recommended(st, &rec),
            StepKind::Reread => return self.start_reread(st),
            StepKind::Read => return self.start_reading(st, false),
        }
        Ok(None)
    }

    /// Open the next passage of the book being read. When that book is finished, move on
    /// to the next one on the path and say so.
    fn start_reading(&self, st: &mut State, free: bool) -> Result<Option<Job>> {
        let Some(book) = self.store.recommended_book() else {
            st.notice = Some("You have read every book. Choose one on the Read page to start again.".into());
            return Ok(None);
        };
        let moved = self.store.last_book().filter(|id| *id != book.id && self.store.book_finished(*id)).map(|id| self.book_name(id));
        let job = self.start_passage(st, book.id, None, free)?;
        if let (Some(done), true) = (moved, st.passage.is_some()) {
            st.notice = Some(format!("You have finished {done}. Next on the path is {}.", book.name));
        }
        Ok(job)
    }

    // ---------------------------------------------------------------- starting sessions

    fn start_session(&self, st: &mut State, mode: &str, label: String, queue: VecDeque<(Source, i64)>, target: usize, card: Option<Card>) {
        let has_card = card.is_some();
        st.passage = None;
        st.session = Some(Session {
            mode: mode.to_string(),
            label,
            queue,
            target,
            done: 0,
            ex: None,
            phase: Phase::Card,
            glossed: BTreeSet::new(),
            parsed: BTreeSet::new(),
            unsure: BTreeSet::new(),
            retry: false,
            gave_up: false,
            grade: None,
            applied: None,
            answer: String::new(),
            qa: Vec::new(),
            probe: None,
            scores: Vec::new(),
            start_ability: self.ability(),
            seen: Vec::new(),
            card,
            seq: 0,
            error: None,
            probes_right: 0,
            probes_asked: 0,
            tag: None,
            contrast: None,
            note: None,
            fixes: Vec::new(),
            fix_idx: 0,
            fixes_done: false,
            learned: Vec::new(),
            new_words: Vec::new(),
            free: Vec::new(),
            stored: Vec::new(),
            waiting_since: 0,
            place: None,
            bank: false,
            after: None,
            intros: 0,
        });
        if !has_card {
            self.next_exercise(st);
        }
    }

    fn start_adaptive(&self, st: &mut State) {
        self.start_session(st, "adaptive", "Practice".into(), VecDeque::new(), self.practice_goal, None);
    }

    /// Six short sentences, each harder or easier than the last according to how the one
    /// before went. Nothing is recorded but where the learner ends up.
    fn start_placement(&self, st: &mut State) {
        self.start_session(st, "placement", "Placement check".into(), VecDeque::new(), PLACEMENT_STEPS.len(), None);
    }

    /// English to put into Latin: short sentences whose English says just what the Latin does.
    fn start_write(&self, st: &mut State) {
        let ids = select::to_write(self.store, self.session_length.min(5));
        if ids.is_empty() {
            st.notice = Some("No sentences short enough to write in the current sources. Widen them in Settings.".into());
            return;
        }
        let n = ids.len();
        let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
        self.start_session(st, "write", "Write Latin".into(), q, n, None);
    }

    fn start_warmup(&self, st: &mut State) {
        self.start_session(st, "warmup", "Forms warm-up".into(), VecDeque::new(), 8, None);
    }

    fn start_review(&self, st: &mut State) {
        let due = select::reviews(self.store, self.session_length);
        if due.is_empty() {
            st.notice = Some("Nothing is due for review.".into());
        } else {
            let n = due.len();
            self.start_session(st, "review", "Review".into(), due.into(), n, None);
        }
    }

    fn start_recommended(&self, st: &mut State, rec: &Recommendation) {
        match rec.contrast {
            Some(c) => self.start_contrast(st, c.id),
            None => self.start_skill_drill(st, rec.skill.id),
        }
    }

    fn start_skill_drill(&self, st: &mut State, id: &str) {
        let Some(skill) = skills::skill(id) else {
            st.notice = Some("That skill is not one the tutor knows.".into());
            return;
        };
        let ids = select::drill_skill(self.store, skill.id, self.session_length);
        if ids.is_empty() {
            st.notice = Some(format!("No sentences with {} in the current sources. Widen them in Settings.", skill.name));
            return;
        }
        let n = ids.len();
        if n < self.session_length {
            st.notice = Some(format!("Only {n} sentences with {} in the current sources.", skill.name));
        }
        let example = select::example_for(self.store, skill.id).and_then(|id| self.store.load(Source::Vulgate, id).ok());
        let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
        let card = Card { title: skill.name.to_string(), text: skill.card.to_string(), example, intro: false };
        self.start_session(st, "drill", format!("Drill: {}", skill.name), q, n, Some(card));
        if let Some(s) = st.session.as_mut() {
            s.tag = Some(skill.id.to_string());
        }
    }

    fn start_contrast(&self, st: &mut State, id: &str) {
        let Some(c) = learner::contrast(id) else {
            st.notice = Some("That drill is not one the tutor knows.".into());
            return;
        };
        let ids = select::drill_contrast(self.store, c, self.session_length);
        if ids.len() < 4 {
            st.notice = Some(format!("Too few sentences for \"{}\" in the current sources. Widen them in Settings.", c.name));
            return;
        }
        let n = ids.len();
        let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
        let card = Card { title: c.name.to_string(), text: c.card.to_string(), example: None, intro: false };
        self.start_session(st, "contrast", c.name.to_string(), q, n, Some(card));
        if let Some(s) = st.session.as_mut() {
            s.tag = Some(c.id.to_string());
            s.contrast = Some(c.id.to_string());
        }
    }

    fn start_word_drill(&self, st: &mut State, text: &str) {
        let text = text.trim();
        let ids = select::drill_lemma(self.store, text, self.session_length);
        if ids.is_empty() {
            st.notice = Some(format!("No sentences with \"{text}\" in the current sources."));
        } else {
            let n = ids.len();
            let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
            self.start_session(st, "drill", format!("Word drill: {text}"), q, n, None);
        }
    }

    fn start_read_sentences(&self, st: &mut State, book_id: i64) {
        let ids = select::read_through(self.store, book_id, self.session_length);
        let name = self.book_name(book_id);
        if ids.is_empty() {
            st.notice = Some(format!("You have reached the end of {name}. Start it again from the Read page."));
        } else {
            let n = ids.len();
            let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
            self.start_session(st, "readthrough", format!("Reading {name}"), q, n, None);
        }
    }

    fn start_composed(&self, st: &mut State, topic: &str, list: Vec<Composed>) {
        let ability = self.ability();
        let mut q = VecDeque::new();
        for c in &list {
            let known: Vec<String> = c.skills.iter().filter(|s| skills::skill(s).is_some()).cloned().collect();
            if let Ok(id) = self.store.save_generated(topic, &c.latin, &c.translation, &c.note, &known, &c.words(), ability) {
                q.push_back((Source::Generated, id));
            }
        }
        if q.is_empty() {
            st.notice = Some("The composed sentences could not be saved.".into());
            return;
        }
        let n = q.len();
        self.start_session(st, "compose", "Composed practice (not Scripture)".into(), q, n, None);
    }

    fn book_name(&self, book_id: i64) -> String {
        self.store.books().unwrap_or_default().iter().find(|b| b.id == book_id).map(|b| b.name.clone()).unwrap_or_default()
    }

    // ---------------------------------------------------------------- the sentence loop

    fn next_exercise(&self, st: &mut State) {
        let Some(s) = st.session.as_mut() else { return };
        if s.done >= s.target {
            return self.enter_summary(st);
        }
        if s.mode == "warmup" {
            return self.next_warmup(st);
        }
        let next = match s.mode.as_str() {
            "adaptive" => select::pick_adaptive(self.store, &s.seen).map(|id| (Source::Vulgate, id)),
            "placement" => {
                let at = *s.place.get_or_insert(PLACEMENT_START);
                select::near(self.store, at, &s.seen).map(|id| (Source::Vulgate, id))
            }
            _ => s.queue.pop_front(),
        };
        let Some((source, id)) = next else {
            return self.enter_summary(st);
        };
        // A sentence set on its own is joined with its neighbours where it is too slight to
        // stand alone. One read in its place in a book or a passage is left as it is, and so
        // is one being put into Latin.
        let joined = source == Source::Vulgate && !matches!(s.mode.as_str(), "placement" | "write" | "readthrough");
        let loaded = if joined { self.store.load_unit(id) } else { self.store.load(source, id).map(|ex| (ex, vec![id])) };
        match loaded {
            Ok((ex, ids)) => {
                if source == Source::Vulgate {
                    // None of the sentences in it comes round again by itself in this session.
                    s.seen.extend(ids);
                }
                let lemmas: Vec<String> = ex.words.iter().map(|w| w.lemma.clone()).collect();
                // Words are only flagged as new where the Latin is in front of the learner to read.
                let flag = source == Source::Vulgate && !matches!(s.mode.as_str(), "placement" | "write");
                s.new_words = if flag { select::unknown_words(self.store, &lemmas) } else { Vec::new() };
                // A word never met before costs nothing to look up. One already in review
                // does: recalling it is the review.
                s.free = s.new_words.iter().filter(|l| ex.words.iter().any(|w| &w.lemma == *l && !w.gloss.is_empty()) && !self.store.tracked(l)).cloned().collect();
                let spot = s.contrast.as_deref().and_then(learner::contrast).map(|c| {
                    let has_a = ex.skills.iter().any(|k| k == c.a);
                    Probe {
                        word: 0,
                        question: "Before you translate: which of these is in this sentence?".into(),
                        options: vec![skills::skill_name(c.a).to_string(), skills::skill_name(c.b).to_string()],
                        correct: if has_a { 0 } else { 1 },
                        skill: (if has_a { c.a } else { c.b }).to_string(),
                        chosen: None,
                    }
                });
                // The placement check asks what the sentence says, with the English of the
                // verses round it to choose from. Nobody is asked to judge their own reading.
                let spot = if s.mode == "placement" {
                    use rand::seq::SliceRandom;
                    let mut options = self.store.nearby_english(&ex, 3);
                    options.push(ex.reference.clone());
                    options.shuffle(&mut rand::thread_rng());
                    let correct = options.iter().position(|o| *o == ex.reference).unwrap_or(0);
                    options.push(CANNOT_TELL.into());
                    Some(Probe { word: 0, question: "Which of these says what the Latin says?".into(), options, correct, skill: String::new(), chosen: None })
                } else {
                    spot
                };
                let intro = (s.intros < INTROS_PER_SESSION).then(|| self.new_construction(&s.mode, &ex)).flatten();
                s.ex = Some(ex);
                reset_for_exercise(s, false);
                if let Some(p) = spot {
                    s.probe = Some(p);
                    s.phase = Phase::Spot;
                } else if let Some(skill) = intro {
                    // The sentence is chosen; its explanation comes first.
                    s.intros += 1;
                    s.card = Some(Card { title: skill.name.to_string(), text: skill.card.to_string(), example: None, intro: true });
                    s.phase = Phase::Card;
                }
            }
            Err(e) => {
                s.error = Some(e.to_string());
                self.enter_summary(st);
            }
        }
    }

    /// A construction in this sentence that the learner has never met, to be explained before
    /// the sentence is shown. Each is explained once. Only where a sentence is being read on
    /// its own merits: a drill has its own card, and a check or an exercise in writing is
    /// not the place. A learner placed up the scale is not told what a genitive is.
    fn new_construction(&self, mode: &str, ex: &Exercise) -> Option<&'static skills::Skill> {
        if !self.explain_new || ex.source != Source::Vulgate || !matches!(mode, "adaptive" | "review" | "readthrough") {
            return None;
        }
        let states = self.store.skill_states();
        let told = self.store.pref("introduced").unwrap_or_default();
        let told: Vec<&str> = told.split(',').collect();
        let ability = self.ability();
        let skill = ex
            .skills
            .iter()
            .filter_map(|id| skills::skill(id))
            .filter(|k| k.tagged && !states.contains_key(k.id) && !told.contains(&k.id) && !learner::assumed_grammar(ability, k.weight))
            .max_by(|a, b| a.weight.partial_cmp(&b.weight).unwrap())?;
        let mut all: Vec<&str> = told.into_iter().filter(|t| !t.is_empty()).collect();
        all.push(skill.id);
        self.store.set_pref("introduced", &all.join(",")).ok()?;
        Some(skill)
    }

    /// The warm-up asks one quick question about a form in each sentence, with no translation.
    fn next_warmup(&self, st: &mut State) {
        let states = self.store.skill_states();
        let focus = self.store.focus();
        let Some(s) = st.session.as_mut() else { return };
        for _ in 0..8 {
            let Some(id) = select::pick_adaptive(self.store, &s.seen) else { break };
            s.seen.push(id);
            let Ok(ex) = self.store.load(Source::Vulgate, id) else { continue };
            if let Some(p) = build_probe(&ex, &states, &focus) {
                s.ex = Some(ex);
                reset_for_exercise(s, false);
                s.new_words.clear();
                s.free.clear();
                s.probe = Some(p);
                s.phase = Phase::Probe;
                return;
            }
        }
        self.enter_summary(st);
    }

    fn enter_summary(&self, st: &mut State) {
        if let Some(s) = st.session.as_mut() {
            s.phase = Phase::Summary;
        }
        self.read_again(st);
    }

    /// If the sentences just finished came from a passage, bring the passage back to be
    /// read through once more. The summary of the session waits behind it.
    fn read_again(&self, st: &mut State) {
        if let Some(p) = st.session.as_mut().and_then(|s| s.after.take()) {
            st.passage = Some(*p);
        }
    }

    /// Words whose meaning was looked up: they are told to the grader and stored for review.
    fn hint_lemmas(s: &Session) -> Vec<String> {
        lemmas_at(s.ex.as_ref(), &s.glossed)
    }

    /// What the help taken costs the score. Asking for a parse is help with the grammar and
    /// costs the same as a meaning, but it says nothing about whether the word is known.
    /// A word never met before costs nothing to look up: there was nothing to recall.
    fn help_penalty(s: &Session) -> f64 {
        let helped: BTreeSet<usize> = s.glossed.union(&s.parsed).copied().collect();
        let paid = lemmas_at(s.ex.as_ref(), &helped).into_iter().filter(|l| !s.free.contains(l)).count();
        (0.05 * paid as f64).min(0.25)
    }

    fn submit(&self, st: &mut State, text: &str) -> Option<Job> {
        let s = st.session.as_mut()?;
        if s.phase != Phase::Answering {
            return None;
        }
        let answer: String = text.trim().chars().take(MAX_ANSWER).collect();
        if answer.is_empty() {
            return None;
        }
        s.answer = answer.clone();
        let ex = s.ex.clone()?;
        if s.mode == "placement" {
            // Placement is quick: the learner compares and says how it went.
            s.phase = Phase::SelfGrade;
            return None;
        }
        s.error = None;
        s.seq += 1;
        s.phase = Phase::Grading;
        s.waiting_since = paths::now();
        let seq = s.seq;
        if s.mode == "write" && same_latin(&answer, &ex.text) {
            // Word for word the Vulgate's own: nothing for the tutor to judge.
            s.note = Some((true, "The same words as the Vulgate.".into()));
            let same = Grade {
                score: 100,
                verdict: "correct".into(),
                skill_results: ex.skills.iter().map(|k| crate::ai::SkillResult { skill: k.clone(), result: "correct".into() }).collect(),
                ..Grade::default()
            };
            self.on_graded(st, seq, Ok(same));
            return None;
        }
        if !self.ai_on {
            // Every answer is checked by the tutor: without it there is nothing to do but say so.
            s.phase = Phase::Answering;
            st.notice = Some("Checking an answer needs the tutor's model, which is not configured on this server.".into());
            return None;
        }
        if s.mode == "write" {
            return Some(Job::GradeLatin { seq, ex: Box::new(ex), answer });
        }
        Some(Job::Grade { seq, ex: Box::new(ex), answer, hints: Self::hint_lemmas(s) })
    }

    fn on_graded(&self, st: &mut State, seq: u64, res: Result<Grade, String>) {
        let Some(s) = st.session.as_mut() else { return };
        if s.seq != seq || s.phase != Phase::Grading {
            return;
        }
        match res {
            Err(e) => {
                // Nothing is recorded: the answer is kept, to be sent again.
                s.error = Some(format!("{e} Your answer is kept: send it again."));
                s.phase = Phase::Answering;
            }
            Ok(g) => {
                let Some(ex) = s.ex.clone() else { return };
                let write = s.mode == "write";
                let hints = Self::hint_lemmas(s);
                // Asking for the words to use costs a little, as a look-up does.
                let penalty = if write { if s.bank { 0.1 } else { 0.0 } } else { Self::help_penalty(s) };
                let score = (g.score as f64 / 100.0 - penalty).max(0.0);
                let mut skills_out = Vec::new();
                for r in &g.skill_results {
                    let credit = match r.result.as_str() {
                        "correct" => 1.0,
                        "partial" => 0.5,
                        "wrong" => 0.0,
                        _ => continue,
                    };
                    if ex.skills.contains(&r.skill) {
                        skills_out.push((r.skill.clone(), credit, 1.0));
                    }
                }
                let mut missed = hints.clone();
                for l in g.missed_lemmas.iter().chain(lemmas_at(Some(&ex), &s.unsure).iter()) {
                    // A word not found when writing is not a word that could not be read.
                    if !write && ex.words.iter().any(|w| &w.lemma == l) && !missed.contains(l) {
                        missed.push(l.clone());
                    }
                }
                // Writing Latin trains the skills but says nothing about reading level.
                let counted = !s.retry && !write && ex.source == Source::Vulgate;
                let out = Outcome { score, counted, skills: skills_out, missed, hints: hints.len(), evidence: 1.0, tag: s.tag.clone(), retry: s.retry };
                let detail = serde_json::to_string(&g).unwrap_or_default();
                s.grade = Some(g);
                self.finish_attempt(st, out, &detail);
            }
        }
    }

    /// The placement check is the one place where the learner says how a sentence went:
    /// it is over in two minutes and leaves nothing behind but a level.
    fn rate(&self, st: &mut State, rating: usize) {
        let Some(s) = st.session.as_mut() else { return };
        if s.phase != Phase::SelfGrade || s.mode != "placement" || !(1..=4).contains(&rating) {
            return;
        }
        self.placement_step(st, rating, [0.1, 0.45, 0.75, 1.0][rating - 1]);
    }

    /// One sentence of the placement check has been rated: move up or down, and at the end
    /// set the level. Nothing else is recorded, so the check leaves no mark on the record.
    fn placement_step(&self, st: &mut State, rating: usize, score: f64) {
        let Some(s) = st.session.as_mut() else { return };
        let step = PLACEMENT_STEPS[s.done.min(PLACEMENT_STEPS.len() - 1)];
        let at = s.place.unwrap_or(PLACEMENT_START);
        let moved = at + step * [-1.0, -0.5, 0.5, 1.0][rating - 1];
        s.place = Some(moved.clamp(2.0, 80.0));
        s.scores.push(score);
        s.done += 1;
        if s.done >= s.target {
            // Where the sentences stopped being comfortable, with a little in hand; someone
            // who could not follow the easiest ones starts at the very beginning.
            // Choosing the right English is easier than translating, which is what the
            // level is a measure of, so the level is set a little under where the check ended.
            let level = if moved < 12.0 { PLACEMENTS[0].2 } else { (moved - PLACEMENT_MARGIN).clamp(PLACEMENTS[0].2, 72.0) };
            let _ = self.store.place(level);
            let _ = self.store.set_pref("welcomed", "1");
            s.start_ability = level;
        }
        self.next_exercise(st);
    }

    fn give_up(&self, st: &mut State) {
        let Some(s) = st.session.as_mut() else { return };
        if s.phase != Phase::Answering {
            return;
        }
        if s.mode == "placement" {
            // Not being able to say anything is an answer: the sentence was too hard.
            s.phase = Phase::SelfGrade;
            return self.rate(st, 1);
        }
        let Some(ex) = s.ex.clone() else { return };
        s.gave_up = true;
        let mut missed = Self::hint_lemmas(s);
        let hints = missed.len();
        for l in lemmas_at(Some(&ex), &s.unsure) {
            if !missed.contains(&l) {
                missed.push(l);
            }
        }
        let skills_out = learner::attribute(self.store, &ex.skills, 0.0, !missed.is_empty());
        let out = Outcome { score: 0.0, counted: !s.retry && ex.source == Source::Vulgate, skills: skills_out, missed, hints, evidence: 0.0, tag: s.tag.clone(), retry: s.retry };
        self.finish_attempt(st, out, "{\"gave_up\":true}");
    }

    fn finish_attempt(&self, st: &mut State, out: Outcome, detail: &str) {
        let Some(s) = st.session.as_mut() else { return };
        let Some(ex) = s.ex.clone() else { return };
        match learner::apply(self.store, &ex, &s.mode, &s.answer, detail, &out) {
            Ok(a) => {
                for w in &a.learned {
                    if !s.learned.contains(w) {
                        s.learned.push(w.clone());
                    }
                }
                s.applied = Some(a);
            }
            Err(e) => s.error = Some(format!("Could not save this attempt: {e}")),
        }
        for w in &out.missed {
            if !s.stored.contains(w) && !self.store.rare(w) {
                s.stored.push(w.clone());
            }
        }
        if !s.retry {
            s.scores.push(out.score);
            s.done += 1;
            if s.mode == "readthrough" {
                let _ = self.store.set_bookmark(ex.book_id, ex.id);
                let _ = self.store.set_pref("read_day", &self.store.day_start().to_string());
            }
            // Decide what, if anything, should be translated again before moving on.
            s.fixes.clear();
            s.fix_idx = 0;
            s.fixes_done = false;
            let item = |tokens: Vec<usize>, latin: String, expected: String, whole: bool| FixItem { tokens, latin, expected, whole, typed: None, matched: false };
            match &s.grade {
                // What is corrected is an English rendering, so there is nothing to redo
                // after writing Latin: the corrected Latin is shown instead.
                _ if s.mode == "write" => {}
                // A sentence from a passage is translated once and left: the passage is
                // about to be read again with its English.
                _ if s.mode == "passage" => {}
                Some(g) if g.score < 80 => {
                    for e in g.errors.iter().filter(|e| !e.latin.trim().is_empty() && !e.should_be.trim().is_empty()).take(2) {
                        let tokens = e.token_indices.iter().filter(|i| **i >= 0 && (**i as usize) < ex.words.len()).map(|i| *i as usize).collect();
                        s.fixes.push(item(tokens, e.latin.clone(), e.should_be.clone(), false));
                    }
                    if s.fixes.is_empty() && g.score < 60 && !g.good_translation.is_empty() {
                        s.fixes.push(item(Vec::new(), ex.text.clone(), g.good_translation.clone(), true));
                    }
                }
                _ => {}
            }
        }
        s.phase = Phase::Feedback;
    }

    fn after_feedback(&self, st: &mut State) {
        let Some(s) = st.session.as_mut() else { return };
        if s.phase != Phase::Feedback {
            return;
        }
        if !s.retry && !s.fixes_done && !s.fixes.is_empty() {
            s.fix_idx = 0;
            s.phase = Phase::Fix;
            return;
        }
        self.advance(st);
    }

    /// After feedback and any corrections: sometimes a quick check, then the next sentence.
    fn advance(&self, st: &mut State) {
        let states = self.store.skill_states();
        let focus = self.store.focus();
        let Some(s) = st.session.as_mut() else { return };
        let good = s.scores.last().copied().unwrap_or(0.0) >= 0.7 && !s.retry && !s.gave_up;
        // The last sentence ends the session: a check after it would come when the count says done.
        if good && s.done < s.target && s.contrast.is_none() && !matches!(s.mode.as_str(), "write" | "passage") && rand::thread_rng().gen::<f64>() < self.probe_rate {
            if let Some(p) = s.ex.as_ref().and_then(|ex| build_probe(ex, &states, &focus)) {
                s.probe = Some(p);
                s.phase = Phase::Probe;
                return;
            }
        }
        self.next_exercise(st);
    }

    fn finish_early(&self, st: &mut State) {
        // A placement check left half-way has decided nothing, so there is nothing to sum up.
        let placing = st.session.as_ref().map(|s| s.mode == "placement").unwrap_or(false);
        match st.session.as_ref().map(|s| s.done).unwrap_or(0) {
            _ if placing => st.session = None,
            0 => {
                // Nothing was translated, but the passage is still there to be read again.
                self.read_again(st);
                st.session = None;
            }
            _ => self.enter_summary(st),
        }
    }

    // ---------------------------------------------------------------- passages

    fn start_passage(&self, st: &mut State, book_id: i64, again: Option<(i64, i64)>, free: bool) -> Result<Option<Job>> {
        let ids = match again {
            Some((first, last)) => select::passage_range(self.store, book_id, first, last),
            // A beginner reads a little at a time.
            None => select::read_through(self.store, book_id, if self.ability() < 22.0 { self.passage_length.min(4) } else { self.passage_length }),
        };
        let name = self.book_name(book_id);
        let sents: Vec<Exercise> = ids.iter().filter_map(|id| self.store.load(Source::Vulgate, *id).ok()).collect();
        if sents.is_empty() {
            st.notice = Some(format!("You have reached the end of {name}. Start it again from the Read page."));
            return Ok(None);
        }
        let first = sents.first().map(|e| e.citation.clone()).unwrap_or_default();
        st.pseq += 1;
        let seq = st.pseq;
        let reread = again.is_some();
        let ask = self.ai_on && !reread && !free;
        // Reading stays reading: one question on the passage as a whole, answered by
        // choosing, and one on a detail (two in a long passage), answered in words. While
        // the questions keep being answered correctly the detail is dropped.
        let share = learner::question_share(self.store);
        let details = if share <= 0.4 { 0 } else if share > 0.6 && sents.len() >= 8 { 2 } else { 1 };
        // Questions on a passage are the same for everyone who reads it, so they are written
        // once and kept: the next reader does not wait for them.
        let qkey = passage_key(&sents, details);
        let kept: Option<Vec<PQuestion>> = if ask { self.store.cached_questions(&qkey).and_then(|j| serde_json::from_str(&j).ok()) } else { None };
        let kept = kept.map(|qs| crate::ai::arrange_questions(qs, sents.len(), details)).filter(|qs| !qs.is_empty());
        let job = (ask && kept.is_none()).then(|| Job::Questions { seq, sents: sents.clone(), n: details });
        st.session = None;
        st.passage = Some(Passage {
            book_id,
            title: format!("{name}, from {first}"),
            sents,
            phase: PPhase::Reading,
            glossed: BTreeSet::new(),
            parsed: BTreeSet::new(),
            questions: match kept {
                Some(qs) => Some(Ok(qs)),
                None if ask => None,
                None => Some(Err("offline".into())),
            },
            waiting: false,
            answers: Vec::new(),
            results: Vec::new(),
            seq,
            reread,
            since: paths::now(),
            free,
            qkey: ask.then_some(qkey),
            recap: None,
            easier: None,
            opened: paths::now(),
            secs: None,
        });
        Ok(job)
    }

    fn start_reread(&self, st: &mut State) -> Result<Option<Job>> {
        match self.store.reread_due() {
            Some((book, first, last)) => self.start_passage(st, book, Some((first, last)), false),
            None => {
                st.notice = Some("No passage is due to be read again.".into());
                Ok(None)
            }
        }
    }

    fn passage_proceed(&self, st: &mut State) {
        let Some(p) = st.passage.as_mut() else { return };
        if p.phase != PPhase::Reading {
            return;
        }
        if p.secs.is_none() && p.opened > 0 {
            p.secs = Some(paths::now() - p.opened);
        }
        if p.reread || p.free {
            return self.finish_passage(st, Vec::new());
        }
        match &p.questions {
            None => p.waiting = true,
            Some(Ok(_)) => {
                p.waiting = false;
                p.phase = PPhase::Questions;
                p.answers.clear();
            }
            Some(Err(e)) => {
                if e != "offline" {
                    st.notice = Some(format!("{e} Mark the sentences you did not follow yourself."));
                }
                p.waiting = false;
                p.phase = PPhase::Mark;
            }
        }
    }

    fn passage_lookup(&self, st: &mut State, pos: usize, parse: bool) -> Option<Job> {
        let p = st.passage.as_mut()?;
        // Words are looked up while reading. On the last read-through they are all open already.
        if !matches!(p.phase, PPhase::Reading | PPhase::Questions) {
            return None;
        }
        let (si, wi) = p.locate(pos)?;
        // A parse is help with the form, not the meaning: the word is not stored for it.
        if parse {
            p.parsed.insert(pos);
            return None;
        }
        let first = p.glossed.insert(pos);
        let w = p.sents[si].words[wi].clone();
        if first {
            let _ = learner::lapse_lemma(self.store, &w.lemma);
        }
        (w.gloss.is_empty() && self.ai_on).then_some(Job::Gloss { lemma: w.lemma, parse: w.parse })
    }

    /// Record what the passage showed, move the bookmark, and hand any sentences that were
    /// not followed to an ordinary translation session.
    fn finish_passage(&self, st: &mut State, stumbles: Vec<usize>) {
        let Some(p) = st.passage.clone() else { return };
        let looked_up: Vec<String> = p.glossed.iter().filter_map(|pos| p.locate(*pos)).map(|(si, wi)| p.sents[si].words[wi].lemma.clone()).collect();
        let credit_words = |ex: &Exercise, amount: f64| {
            let mut seen: Vec<&str> = Vec::new();
            for w in &ex.words {
                // A word whose meaning was asked for was not shown to be known.
                if !looked_up.contains(&w.lemma) && !seen.contains(&w.lemma.as_str()) {
                    seen.push(&w.lemma);
                    let _ = learner::credit_lemma(self.store, &w.lemma, amount);
                }
            }
        };
        let n = p.sents.len();
        // What was there before, to tell what this passage adds.
        let reached: Vec<String> = if p.free { Vec::new() } else { self.milestones().iter().filter(|m| m.done).map(|m| m.title.clone()).collect() };
        let chapters_before = self.store.bookmark(p.book_id).map(|m| self.store.chapters_read(p.book_id, m)).unwrap_or(0);
        let finished_before = self.store.book_finished(p.book_id);
        let usual = learner::lookup_rate(&learner::readings(self.store, 0), 0, 5);
        let usual_pace = learner::pace(&learner::readings(self.store, 0), 0, 5);
        let mut distinct = looked_up.clone();
        distinct.sort();
        distinct.dedup();
        let right: f64 = p.results.iter().map(|r| match r.result.as_str() {
            "correct" => 1.0,
            "partial" => 0.5,
            _ => 0.0,
        }).sum();
        let reading = learner::Reading {
            eased: matches!(&p.easier, Some(Ok(l)) if !l.is_empty()),
            secs: p.secs.and_then(|t| learner::reading_time(t, p.sents.iter().map(|e| e.words.len()).sum())),
            sentences: n,
            followed: n - stumbles.len().min(n),
            words: p.sents.iter().map(|e| e.words.len()).sum(),
            lookups: distinct.len(),
            asked: p.results.len(),
            right,
            again: p.reread,
        };
        let difficulty = if n == 0 { 0.0 } else { p.sents.iter().map(|e| e.difficulty).sum::<f64>() / n as f64 };
        let saved = self.store.transaction(|| {
            if p.results.is_empty() {
                // Self-marked or read again: weak evidence, words only.
                for (i, ex) in p.sents.iter().enumerate() {
                    if !stumbles.contains(&i) {
                        credit_words(ex, 0.25);
                    }
                }
            } else {
                // The verdict on each sentence a question was put about, and on the passage.
                let mut verdict: HashMap<usize, &str> = HashMap::new();
                let mut whole: Option<bool> = None;
                for (q, r) in p.questions().iter().zip(&p.results) {
                    match q.at() {
                        Some(i) => {
                            verdict.insert(i, r.result.as_str());
                        }
                        None => whole = Some(r.result == "correct"),
                    }
                }
                // With no question on the whole, the details stand for it.
                let followed = whole.unwrap_or_else(|| verdict.values().all(|v| *v == "correct"));
                for (i, ex) in p.sents.iter().enumerate() {
                    match verdict.get(&i).copied() {
                        Some("wrong") => {
                            // A question answered wrongly is evidence too, shared among the
                            // sentence's skills like any miss with no named cause, at lower weight.
                            let vocab = ex.words.iter().any(|w| looked_up.contains(&w.lemma));
                            for (k, credit, weight) in learner::attribute(self.store, &ex.skills, 0.0, vocab) {
                                let _ = learner::record_skill(self.store, &k, credit, weight * 0.6);
                            }
                        }
                        _ if stumbles.contains(&i) => {}
                        Some("correct") => {
                            credit_words(ex, 0.5);
                            for k in &ex.skills {
                                let _ = learner::record_skill(self.store, k, 1.0, 0.3);
                            }
                        }
                        Some(_) => credit_words(ex, 0.25),
                        // Reading is the main thing, so it counts: a sentence nobody asked
                        // about, in a passage that was followed, is taken as read. It is
                        // weaker evidence than an answer, and moves no review along.
                        None if followed => credit_words(ex, 0.34),
                        None => {}
                    }
                }
            }
            let (first, last) = (p.sents.first().map(|e| e.id).unwrap_or(0), p.sents.last().map(|e| e.id).unwrap_or(0));
            if p.reread {
                self.store.reread_done(p.book_id, first)?;
            } else {
                self.store.set_bookmark(p.book_id, last)?;
                self.store.add_reread(p.book_id, first, last)?;
                self.store.set_pref("read_day", &self.store.day_start().to_string())?;
            }
            let moved = if p.free { None } else { Some(learner::apply_reading(self.store, difficulty, &reading)?) };
            learner::record_reading(self.store, first, difficulty, &reading)?;
            Ok(moved)
        });
        let moved = match saved {
            Ok(m) => m,
            Err(e) => {
                eprintln!("error: saving a finished passage: {e:#}");
                st.notice = Some("That could not be saved, so your place has not moved. Please try again.".into());
                return;
            }
        };
        st.passage = None;
        if p.free {
            // Reading on: straight to the next passage. At the end of the book the notice says so.
            let _ = self.start_passage(st, p.book_id, None, true);
            return;
        }
        // The first few of what was not followed, in the order given: the rest is met
        // again in the last read-through, with its English.
        let mut to_translate: Vec<usize> = Vec::new();
        // A slight sentence is set with its neighbours, so two that would be set together
        // are translated once.
        let mut covered: Vec<i64> = Vec::new();
        for i in stumbles.iter().copied().filter(|i| *i < n) {
            let id = p.sents[i].id;
            if to_translate.len() < PASSAGE_REDO && !covered.contains(&id) {
                covered.extend(self.store.load_unit(id).map(|(_, ids)| ids).unwrap_or_else(|_| vec![id]));
                to_translate.push(i);
            }
        }
        to_translate.sort();
        // With no questions to answer, the learner's own marking is all there is. One of the
        // sentences they said they followed is picked to translate, as a check on that.
        let mut spot = None;
        if p.results.is_empty() && !p.reread {
            let followed: Vec<usize> = (0..n).filter(|i| !stumbles.contains(i) && !covered.contains(&p.sents[*i].id)).collect();
            if !followed.is_empty() && to_translate.len() < PASSAGE_REDO {
                let pick = followed[rand::thread_rng().gen_range(0..followed.len())];
                spot = Some(pick);
                to_translate.push(pick);
                to_translate.sort();
            }
        }
        let rows = learner::readings(self.store, 0);
        let day = self.store.day_start();
        let chapters_after = if p.reread { chapters_before } else { self.store.chapters_read(p.book_id, p.sents.last().map(|e| e.id).unwrap_or(0)) };
        let name = self.book_name(p.book_id);
        let (before, after) = moved.unwrap_or((self.ability(), self.ability()));
        let recap = Recap {
            words: reading.words,
            lookups: reading.lookups,
            asked: reading.asked,
            right: reading.right,
            before,
            after,
            translated: 0,
            average: 0.0,
            chapter: (chapters_after > chapters_before).then(|| format!("{name} {chapters_after}")),
            book: (!finished_before && self.store.book_finished(p.book_id)).then(|| name.clone()),
            words_today: rows.iter().filter(|r| r.ts >= day).map(|r| r.words).sum(),
            words_total: rows.iter().map(|r| r.words).sum(),
            streak: self.activity().1,
            rate: if reading.words == 0 { 0.0 } else { 100.0 * reading.lookups as f64 / reading.words as f64 },
            usual,
            eased: reading.eased,
            pace: reading.secs.filter(|_| !reading.eased && !p.reread).map(|t| 60.0 * reading.words as f64 / t as f64),
            usual_pace,
            milestones: self.milestones().into_iter().filter(|m| m.done && !reached.contains(&m.title)).map(|m| m.title).collect(),
        };
        // A passage read for the first time ends with reading it through once more; one read
        // again is simply done.
        let mut again = p.clone();
        again.phase = if p.reread { PPhase::Done } else { PPhase::Again };
        again.waiting = false;
        again.recap = Some(recap);
        let again = Some(Box::new(again));
        if to_translate.is_empty() {
            st.passage = again.map(|a| *a);
        } else {
            let q: VecDeque<(Source, i64)> = to_translate.iter().map(|i| (Source::Vulgate, p.sents[*i].id)).collect();
            let k = q.len();
            let label = match (spot, k) {
                (Some(_), 1) => "From the passage: one to translate, as a check".to_string(),
                (Some(_), _) => format!("From the passage: {k} to translate, one as a check"),
                (None, _) => format!("From the passage: {k} to translate"),
            };
            self.start_session(st, "passage", label, q, k, None);
            if let Some(s) = st.session.as_mut() {
                s.after = again;
            }
        }
    }

    // ---------------------------------------------------------------- actions

    /// Apply one action. Returns work for the model when there is some.
    pub fn act(&self, st: &mut State, action: Action) -> Result<Option<Job>> {
        st.notice = None;
        let need_ai = |st: &mut State, what: &str| {
            st.notice = Some(format!("{what} needs the tutor's model, which is not configured on this server."));
        };
        match action {
            Action::Step { index } => {
                let mut plan = self.plan();
                // A step chosen by hand can be done again, whether or not it is ticked off.
                let chosen = match index {
                    Some(i) if i < plan.len() => Some(plan.swap_remove(i)),
                    Some(_) => None,
                    None => plan.into_iter().find(|s| !s.done),
                };
                if let Some(step) = chosen {
                    return self.run_step(st, step);
                }
                st.notice = Some("Today's plan is done. Anything else is extra.".into());
            }
            Action::Placement => self.start_placement(st),
            Action::Write => self.start_write(st),
            Action::Practise => self.start_adaptive(st),
            Action::Review => self.start_review(st),
            Action::Warmup => self.start_warmup(st),
            Action::Recommended => match learner::recommend(self.store) {
                Some(rec) => self.start_recommended(st, &rec),
                None => st.notice = Some("Nothing stands out to drill right now.".into()),
            },
            Action::Drill { skill } => self.start_skill_drill(st, &skill),
            Action::Contrast { id } => self.start_contrast(st, &id),
            Action::Word { text } => self.start_word_drill(st, &text),
            Action::Read { book_id } => match book_id {
                Some(b) => return self.start_passage(st, b, None, false),
                None => return self.start_reading(st, false),
            },
            Action::ReadOn { book_id } => match book_id {
                Some(b) => return self.start_passage(st, b, None, true),
                None => return self.start_reading(st, true),
            },
            Action::ReadSentences { book_id } => self.start_read_sentences(st, book_id),
            Action::Reread => return self.start_reread(st),
            Action::Compose { topic } => {
                if !self.ai_on {
                    need_ai(st, "Composing");
                } else {
                    let ability = self.ability();
                    st.composing = true;
                    st.pseq += 1;
                    st.compose_seq = st.pseq;
                    return Ok(Some(Job::Compose {
                        seq: st.pseq,
                        topic: topic.trim().chars().take(200).collect(),
                        ability,
                        focus: self.store.focus(),
                        avoid: self.store.avoid(),
                        vocab: self.store.top_lemmas((150.0 + ability * 22.0) as i64),
                    }));
                }
            }
            Action::FocusText { text } => {
                if !self.ai_on {
                    need_ai(st, "Describing a focus in your own words");
                } else if !text.trim().is_empty() {
                    return Ok(Some(Job::Focus { wish: text.trim().chars().take(500).collect() }));
                }
            }

            Action::CardContinue => {
                match st.session.as_mut().filter(|s| s.phase == Phase::Card) {
                    // A construction explained on first meeting: its sentence is waiting.
                    Some(s) if s.ex.is_some() => {
                        s.card = None;
                        s.phase = Phase::Answering;
                    }
                    Some(_) => self.next_exercise(st),
                    None => {}
                }
            }
            Action::Spot { choice } => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                if s.phase != Phase::Spot {
                    return Ok(None);
                }
                let Some(p) = s.probe.take() else { return Ok(None) };
                let right = choice == p.correct;
                if s.mode == "placement" {
                    // Right: a harder one next. Wrong, or no telling: an easier one.
                    self.placement_step(st, if right { 4 } else { 1 }, if right { 1.0 } else { 0.0 });
                    return Ok(None);
                }
                s.probes_asked += 1;
                s.probes_right += right as usize;
                let _ = learner::record_probe(self.store, &p.skill, right);
                let name = &p.options[p.correct];
                s.note = Some((right, if right { format!("Right: {name}.") } else { format!("Not this time: this one has {name}.") }));
                s.phase = Phase::Answering;
            }
            Action::Gloss { word } | Action::Parse { word } => {
                let parse = matches!(action, Action::Parse { .. });
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                // When writing Latin the words are the answer: there is nothing to look up.
                if s.phase != Phase::Answering || s.mode == "write" {
                    return Ok(None);
                }
                let Some(w) = s.ex.as_ref().and_then(|e| e.words.get(word)).cloned() else { return Ok(None) };
                // A parse is help with the form, not the meaning: the word is not stored for it.
                if parse {
                    s.parsed.insert(word);
                    return Ok(None);
                }
                s.glossed.insert(word);
                if w.gloss.is_empty() && self.ai_on {
                    return Ok(Some(Job::Gloss { lemma: w.lemma, parse: w.parse }));
                }
            }
            Action::Unsure { word } => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                if s.phase == Phase::Answering && s.mode != "write" && s.ex.as_ref().map(|e| word < e.words.len()).unwrap_or(false) && !s.unsure.remove(&word) {
                    s.unsure.insert(word);
                }
            }
            Action::WordBank => {
                if let Some(s) = st.session.as_mut().filter(|s| s.mode == "write" && s.phase == Phase::Answering) {
                    s.bank = true;
                }
            }
            Action::Seen { guide } => {
                if GUIDES.contains(&guide.as_str()) {
                    let mut seen = self.seen();
                    if !seen.contains(&guide) {
                        seen.push(guide);
                        self.store.set_pref("seen", &seen.join(","))?;
                    }
                }
            }
            Action::Answer { text } => return Ok(self.submit(st, &text)),
            Action::Reveal => {
                if let Some(s) = st.session.as_mut() {
                    // Only the placement check is read and rated; everything else is checked.
                    if s.phase == Phase::Answering && s.mode == "placement" {
                        s.answer.clear();
                        s.phase = Phase::SelfGrade;
                    }
                }
            }
            Action::Rate { rating } => self.rate(st, rating),
            Action::GiveUp => self.give_up(st),
            Action::Skip => {
                if let Some(s) = st.session.as_mut().filter(|s| matches!(s.phase, Phase::Answering | Phase::Probe | Phase::Spot)) {
                    // A sentence skipped after looking words up still leaves those words for review.
                    let marked: BTreeSet<usize> = s.glossed.iter().chain(s.unsure.iter()).copied().collect();
                    for l in lemmas_at(s.ex.as_ref(), &marked) {
                        let _ = learner::lapse_lemma(self.store, &l);
                        if !s.stored.contains(&l) && !self.store.rare(&l) {
                            s.stored.push(l);
                        }
                    }
                    // Skipping a practice sentence unseen is weak evidence that it was too hard.
                    if s.mode == "adaptive" && s.phase == Phase::Answering {
                        if let Some(ex) = s.ex.as_ref().filter(|ex| ex.source == Source::Vulgate) {
                            let _ = learner::skipped(self.store, ex);
                        }
                    }
                    self.next_exercise(st);
                }
            }
            Action::CancelWait => {
                if let Some(s) = st.session.as_mut() {
                    // A late reply is ignored through the sequence number.
                    match s.phase {
                        Phase::Grading => {
                            s.seq += 1;
                            s.phase = Phase::Answering;
                        }
                        Phase::AskWaiting => {
                            s.seq += 1;
                            s.qa.pop();
                            s.phase = Phase::Feedback;
                        }
                        _ => {}
                    }
                }
                if let Some(p) = st.passage.as_mut() {
                    if p.phase == PPhase::Checking {
                        st.pseq += 1;
                        p.seq = st.pseq;
                        p.phase = PPhase::Questions;
                    }
                    p.waiting = false;
                }
                st.composing = false;
            }
            Action::Next => self.after_feedback(st),
            Action::Retry => {
                if let Some(s) = st.session.as_mut() {
                    if s.phase == Phase::Feedback {
                        s.fixes_done = true;
                        reset_for_exercise(s, true);
                    }
                }
            }
            Action::Ask { question } => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                let q: String = question.trim().chars().take(MAX_QUESTION).collect();
                if s.phase != Phase::Feedback || q.is_empty() {
                    return Ok(None);
                }
                if !self.ai_on {
                    need_ai(st, "Asking a question");
                    return Ok(None);
                }
                let Some(ex) = s.ex.clone() else { return Ok(None) };
                s.qa.push((q.clone(), String::new()));
                s.seq += 1;
                s.phase = Phase::AskWaiting;
                s.waiting_since = paths::now();
                return Ok(Some(Job::Ask { seq: s.seq, ex: Box::new(ex), answer: s.answer.clone(), question: q }));
            }
            Action::Fix { text } => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                let typed: String = text.trim().chars().take(MAX_ANSWER).collect();
                if s.phase != Phase::Fix || typed.is_empty() {
                    return Ok(None);
                }
                if let Some(f) = s.fixes.get_mut(s.fix_idx) {
                    f.matched = close_enough(&typed, &f.expected);
                    f.typed = Some(typed);
                }
                s.phase = Phase::FixDone;
            }
            Action::FixNext => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                if s.phase != Phase::FixDone {
                    return Ok(None);
                }
                s.fix_idx += 1;
                if s.fix_idx < s.fixes.len() {
                    s.phase = Phase::Fix;
                } else {
                    s.fixes_done = true;
                    self.advance(st);
                }
            }
            Action::FixSkip => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                if matches!(s.phase, Phase::Fix | Phase::FixDone) {
                    s.fixes_done = true;
                    self.advance(st);
                }
            }
            Action::Probe { choice } => {
                let Some(s) = st.session.as_mut() else { return Ok(None) };
                if s.phase != Phase::Probe {
                    return Ok(None);
                }
                let Some(p) = s.probe.as_mut() else { return Ok(None) };
                if choice >= p.options.len() {
                    return Ok(None);
                }
                p.chosen = Some(choice);
                let right = choice == p.correct;
                s.probes_asked += 1;
                s.probes_right += right as usize;
                let _ = learner::record_probe(self.store, &p.skill, right);
                if s.mode == "warmup" {
                    s.done += 1;
                    s.scores.push(if right { 1.0 } else { 0.0 });
                }
                s.phase = Phase::ProbeDone;
            }
            Action::ProbeNext => {
                if st.session.as_ref().map(|s| s.phase) == Some(Phase::ProbeDone) {
                    self.next_exercise(st);
                }
            }
            Action::End => self.finish_early(st),
            Action::Continue => {
                st.session = None;
                st.passage = None;
                if let Some(step) = self.plan().into_iter().find(|s| !s.done) {
                    return self.run_step(st, step);
                }
            }
            Action::Close => {
                st.session = None;
                st.passage = None;
                st.composing = false;
            }

            Action::PGloss { pos } => return Ok(self.passage_lookup(st, pos, false)),
            Action::PParse { pos } => return Ok(self.passage_lookup(st, pos, true)),
            Action::PProceed => self.passage_proceed(st),
            Action::PEasier => {
                let Some(p) = st.passage.as_mut() else { return Ok(None) };
                if p.phase != PPhase::Reading || matches!(p.easier, Some(Ok(_))) {
                    return Ok(None);
                }
                if !self.ai_on {
                    need_ai(st, "An easier version");
                    return Ok(None);
                }
                // Written once for a passage and kept for whoever reads it next.
                let key = format!("easy:{}", passage_key(&p.sents, 0));
                let kept: Option<Vec<Easier>> = self.store.cached_questions(&key).and_then(|j| serde_json::from_str(&j).ok());
                if let Some(list) = kept.filter(|l| l.len() == p.sents.len()) {
                    p.easier = Some(Ok(list));
                    return Ok(None);
                }
                p.easier = Some(Ok(Vec::new()));
                p.since = paths::now();
                return Ok(Some(Job::Easier { seq: p.seq, sents: p.sents.clone() }));
            }
            Action::PAnswers { answers } => {
                let Some(p) = st.passage.as_mut() else { return Ok(None) };
                if p.phase != PPhase::Questions || !self.ai_on {
                    return Ok(None);
                }
                let n = p.questions().len();
                p.answers = (0..n).map(|i| answers.get(i).map(|a| a.trim().chars().take(600).collect()).unwrap_or_default()).collect();
                st.pseq += 1;
                p.seq = st.pseq;
                // Only answers given in the learner's own words need a judge.
                let (qs, typed): (Vec<PQuestion>, Vec<String>) = p.questions().iter().zip(&p.answers).filter(|(q, _)| !q.choice()).map(|(q, a)| (q.clone(), a.clone())).unzip();
                if qs.is_empty() {
                    p.results = merge_results(p, Vec::new());
                    p.phase = PPhase::Results;
                    return Ok(None);
                }
                p.phase = PPhase::Checking;
                p.since = paths::now();
                return Ok(Some(Job::Check { seq: p.seq, sents: p.sents.clone(), qs, answers: typed }));
            }
            Action::PMark { sentences } => {
                if st.passage.as_ref().map(|p| p.phase) == Some(PPhase::Mark) {
                    let mut v = sentences;
                    v.sort();
                    v.dedup();
                    self.finish_passage(st, v);
                }
            }
            Action::PFinish { unsure } => {
                let Some(p) = st.passage.as_ref() else { return Ok(None) };
                if p.phase != PPhase::Results {
                    return Ok(None);
                }
                // What is translated first: the sentences whose questions were missed, then
                // any the learner says they did not follow.
                let mut v = p.to_redo();
                let wrong = p.questions().iter().zip(&p.results).filter(|(_, r)| r.result == "wrong").filter_map(|(q, _)| q.at());
                for i in wrong.chain(unsure).filter(|i| *i < p.sents.len()) {
                    if !v.contains(&i) {
                        v.push(i);
                    }
                }
                self.finish_passage(st, v);
            }
            Action::PDone => {
                // The passage is done: what it came to is shown, with the sentences translated
                // after it folded in, so there is one ending and not two.
                let session = st.session.take();
                match st.passage.as_mut().filter(|p| p.phase == PPhase::Again) {
                    Some(p) => {
                        p.phase = PPhase::Done;
                        if let (Some(s), Some(r)) = (session.as_ref(), p.recap.as_mut()) {
                            r.translated = s.scores.len();
                            r.average = if s.scores.is_empty() { 0.0 } else { s.scores.iter().sum::<f64>() / s.scores.len() as f64 };
                            // Translating moves the level too: show where it ended up.
                            r.after = self.ability();
                        }
                    }
                    None => st.session = session,
                }
            }
        }
        Ok(None)
    }

    /// Give up on waits whose reply has not come: the server was restarted, the request was
    /// refused, or the connection was lost. Each falls back to what the learner can do alone.
    pub fn expire(&self, st: &mut State) {
        let now = paths::now();
        if let Some(s) = st.session.as_mut() {
            // A sentence left waiting to be self-rated, from before every answer was checked.
            if s.phase == Phase::SelfGrade && s.mode != "placement" {
                s.phase = Phase::Answering;
            }
            if now - s.waiting_since > WAIT_LIMIT {
                match s.phase {
                    Phase::Grading => {
                        s.seq += 1;
                        s.error = Some("The tutor did not answer in time. Your answer is kept: send it again.".into());
                        s.phase = Phase::Answering;
                    }
                    Phase::AskWaiting => {
                        s.seq += 1;
                        if let Some(last) = s.qa.last_mut() {
                            last.1 = "(No answer arrived. Ask again if you like.)".into();
                        }
                        s.phase = Phase::Feedback;
                    }
                    _ => {}
                }
            }
        }
        if let Some(p) = st.passage.as_mut() {
            if now - p.since > WAIT_LIMIT {
                if matches!(&p.easier, Some(Ok(l)) if l.is_empty()) {
                    p.easier = Some(Err("The easier version did not arrive.".into()));
                }
                if p.questions.is_none() {
                    p.questions = Some(Err("The questions did not arrive.".into()));
                    if p.waiting {
                        self.passage_proceed(st);
                    }
                } else if p.phase == PPhase::Checking {
                    st.pseq += 1;
                    p.seq = st.pseq;
                    p.phase = PPhase::Mark;
                    st.notice = Some("Your answers could not be checked in time. Mark the sentences you did not follow yourself.".into());
                }
            }
        }
    }

    /// A request for the model was refused (the day's allowance is used up) or could not be
    /// started: undo the wait it began, so nothing is left hanging.
    pub fn refuse(&self, st: &mut State, job: &Job) {
        match job {
            Job::Questions { seq, .. } => self.complete(st, Done::Questions { seq: *seq, res: Err("offline".into()) }),
            Job::Easier { seq, .. } => self.complete(st, Done::Easier { seq: *seq, res: Err("The easier version could not be written just now.".into()) }),
            _ => {
                let _ = self.act(st, Action::CancelWait);
            }
        }
    }

    /// Fold the result of a job into the state.
    pub fn complete(&self, st: &mut State, done: Done) {
        match done {
            Done::Graded { seq, res } => self.on_graded(st, seq, res),
            Done::Answer { seq, res } => {
                if let Some(s) = st.session.as_mut() {
                    if s.seq == seq && s.phase == Phase::AskWaiting {
                        let text = res.unwrap_or_else(|e| format!("(No answer: {e})"));
                        if let Some(last) = s.qa.last_mut() {
                            last.1 = text;
                        }
                        s.phase = Phase::Feedback;
                    }
                }
            }
            Done::Questions { seq, res } => {
                if let Some(p) = st.passage.as_mut() {
                    if p.seq == seq && p.questions.is_none() {
                        if let (Ok(qs), Some(key)) = (&res, &p.qkey) {
                            if let Ok(j) = serde_json::to_string(qs) {
                                let _ = self.store.cache_questions(key, &j);
                            }
                        }
                        p.questions = Some(res);
                        if p.waiting {
                            self.passage_proceed(st);
                        }
                    }
                }
            }
            Done::Easier { seq, res } => {
                let Some(p) = st.passage.as_mut().filter(|p| p.seq == seq) else { return };
                if let Ok(list) = &res {
                    if let Ok(j) = serde_json::to_string(list) {
                        let _ = self.store.cache_questions(&format!("easy:{}", passage_key(&p.sents, 0)), &j);
                    }
                }
                p.easier = Some(res);
            }
            Done::Checked { seq, res } => {
                let Some(p) = st.passage.as_mut() else { return };
                if p.seq != seq || p.phase != PPhase::Checking {
                    return;
                }
                match res {
                    Ok(r) => {
                        p.results = merge_results(p, r);
                        p.phase = PPhase::Results;
                    }
                    Err(e) => {
                        st.notice = Some(format!("{e} Mark the sentences you did not follow yourself."));
                        p.phase = PPhase::Mark;
                    }
                }
            }
            Done::Composed { seq, topic, res } => {
                // Cancelled, or superseded by a newer request.
                if !st.composing || st.compose_seq != seq {
                    return;
                }
                st.composing = false;
                match res {
                    Ok(list) => self.start_composed(st, &topic, list),
                    Err(e) => st.notice = Some(e),
                }
            }
            Done::Focus { res } => match res {
                Ok(plan) => {
                    let _ = self.store.set_focus(&plan.focus);
                    let _ = self.store.set_avoid(&plan.avoid);
                    st.notice = Some(plan.reply);
                }
                Err(e) => st.notice = Some(e),
            },
            Done::Gloss { lemma, res } => {
                if let Ok(g) = res {
                    let _ = self.store.cache_gloss(&lemma, &g);
                    if let Some(ex) = st.session.as_mut().and_then(|s| s.ex.as_mut()) {
                        for w in ex.words.iter_mut().filter(|w| w.lemma == lemma && w.gloss.is_empty()) {
                            w.gloss = g.clone();
                        }
                    }
                    if let Some(p) = st.passage.as_mut() {
                        for w in p.sents.iter_mut().flat_map(|e| e.words.iter_mut()).filter(|w| w.lemma == lemma && w.gloss.is_empty()) {
                            w.gloss = g.clone();
                        }
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- views

    /// The state as the client sees it. Answers stay on the server until they are earned.
    pub fn view(&self, st: &State) -> Value {
        json!({
            "session": st.session.as_ref().map(|s| self.session_view(s)),
            "passage": st.passage.as_ref().map(|p| self.passage_view(p)),
            "notice": st.notice,
            "notice_link": link_json(st.notice.as_deref()),
            "composing": st.composing,
            "ai": self.ai_on,
            // How much is waiting for review, for the count beside Practise.
            "due": select::reviews_waiting(self.store),
            "seen": self.seen(),
        })
    }

    /// The first-time explanations this learner has already read.
    fn seen(&self) -> Vec<String> {
        self.store.pref("seen").map(|v| v.split(',').filter(|g| !g.is_empty()).map(String::from).collect()).unwrap_or_default()
    }

    fn session_view(&self, s: &Session) -> Value {
        let open = matches!(s.phase, Phase::SelfGrade | Phase::Feedback | Phase::AskWaiting);
        let write = s.mode == "write";
        // Nothing stands round the sentence when the Latin is the answer, or when the
        // placement check asks which verse it is: the verses beside it are the other choices.
        let bare = write || s.mode == "placement";
        let around = |w: &crate::store::Word| json!({"form": w.form, "glue": w.glue, "after": w.after, "gloss": w.gloss, "lemma": w.lemma, "long": w.long, "parse": w.parse, "glossed": false, "unsure": false});
        let exercise = s.ex.as_ref().filter(|_| s.phase != Phase::Card && s.phase != Phase::Summary).map(|ex| {
            let words: Vec<Value> = ex
                .words
                .iter()
                .enumerate()
                // When writing Latin, the Latin is the answer: it stays back until it is earned.
                .filter(|_| !write || open)
                .map(|(i, w)| {
                    // Nothing is shown until it is asked for.
                    let g = open || s.glossed.contains(&i);
                    // Looking a word up shows what it means and what form it is, together.
                    let p = g || s.parsed.contains(&i);
                    json!({
                        "form": w.form,
                        "glue": w.glue,
                        "after": w.after,
                        "gloss": g.then(|| w.gloss.clone()),
                        "lemma": g.then(|| w.lemma.clone()),
                        "long": g.then(|| w.long.clone()),
                        "parse": p.then(|| w.parse.clone()),
                        "glossed": s.glossed.contains(&i),
                        "unsure": s.unsure.contains(&i),
                    })
                })
                .collect();
            // The words the sentence needs, in dictionary form and in no telling order.
            let bank = (write && s.bank && !open).then(|| {
                let mut seen: Vec<&str> = Vec::new();
                let mut list: Vec<Value> = Vec::new();
                for w in &ex.words {
                    if !seen.contains(&w.lemma.as_str()) {
                        seen.push(&w.lemma);
                        list.push(json!({"lemma": w.lemma, "long": w.long, "gloss": w.gloss}));
                    }
                }
                list.sort_by_key(|v| v["lemma"].as_str().unwrap_or("").to_lowercase());
                list
            });
            json!({
                "source": ex.source,
                "id": ex.id,
                "citation": ex.citation,
                // The sentence before, when this one opens its verse or is the whole of it.
                "context": if bare || !ex.before.is_empty() { None } else { ex.context.clone() },
                // The rest of the verse, when the sentence is only part of one: the English
                // it is checked against is the whole verse's.
                "verse": (!bare && !(ex.before.is_empty() && ex.after.is_empty())).then(|| json!({"before": ex.before, "after": ex.after})),
                // The same, as words that open freely: what stands around the sentence is there
                // to be understood, not to be worked out.
                "lead": if bare || (ex.before.is_empty() && !matches!(s.phase, Phase::Answering | Phase::Spot)) { Vec::new() } else { ex.lead.iter().map(around).collect::<Vec<_>>() },
                "trail": if bare { Vec::new() } else { ex.trail.iter().map(around).collect::<Vec<_>>() },
                "difficulty": ex.difficulty,
                "words": words,
                // The English to be put into Latin is the question, so it is shown from the start.
                "prompt": write.then(|| ex.reference.clone()),
                "bank": bank,
                "reference": open.then(|| ex.reference.clone()),
                "skills": open.then(|| ex.skills.iter().map(|k| skills::skill_name(k).to_string()).collect::<Vec<_>>()),
                "new_words": s.new_words.len(),
            })
        });
        let probe = s.probe.as_ref().map(|p| {
            json!({
                "question": p.question, "options": p.options, "word": p.word, "chosen": p.chosen,
                "correct": p.chosen.map(|_| p.correct),
            })
        });
        let fix = s.fixes.get(s.fix_idx).filter(|_| matches!(s.phase, Phase::Fix | Phase::FixDone)).map(|f| {
            json!({
                "index": s.fix_idx, "count": s.fixes.len(), "tokens": f.tokens, "latin": f.latin, "whole": f.whole,
                "typed": f.typed, "matched": f.matched, "expected": f.typed.as_ref().map(|_| f.expected.clone()),
            })
        });
        let summary = (s.phase == Phase::Summary).then(|| {
            let plan = self.plan();
            let next = plan.iter().find(|st| !st.done).map(Step::json);
            let offer = learner::recommend(self.store).map(|r| json!({"title": r.title(), "reason": r.reason()}));
            let avg = if s.scores.is_empty() { 0.0 } else { s.scores.iter().sum::<f64>() / s.scores.len() as f64 };
            json!({
                "placed": s.mode == "placement",
                "average": avg, "scores": s.scores, "start_level": s.start_ability, "level": self.ability(),
                "level_label": learner::level_label(self.ability()),
                "level_band": learner::band_for(self.ability()).0,
                "cefr": learner::cefr(self.store),
                "learned": s.learned, "stored": s.stored.iter().map(|l| json!({"lemma": l, "gloss": self.store.gloss(l)})).collect::<Vec<_>>(),
                "probes_right": s.probes_right, "probes_asked": s.probes_asked, "next": next, "offer": offer,
            })
        });
        json!({
            "mode": s.mode, "label": s.label, "target": s.target, "done": s.done, "phase": s.phase,
            "card": s.card.as_ref().filter(|_| s.phase == Phase::Card).map(|c| json!({
                "title": c.title, "text": c.text, "intro": c.intro,
                "example": c.example.as_ref().map(|e| json!({"latin": e.text, "citation": e.citation, "translation": e.reference})),
            })),
            "exercise": exercise,
            "probe": probe,
            "note": s.note.as_ref().map(|n| json!({"right": n.0, "text": n.1})),
            "answer": s.answer,
            "grade": s.grade.as_ref().filter(|_| !matches!(s.phase, Phase::Answering | Phase::Grading)),
            "applied": s.applied,
            "qa": s.qa.iter().map(|(q, a)| json!({"q": q, "a": a})).collect::<Vec<_>>(),
            "fix": fix,
            "has_fixes": !s.retry && !s.fixes_done && !s.fixes.is_empty(),
            "retry": s.retry, "gave_up": s.gave_up, "error": s.error,
            "summary": summary,
        })
    }

    fn passage_view(&self, p: &Passage) -> Value {
        let again = matches!(p.phase, PPhase::Again | PPhase::Done);
        // After the questions, the English is shown for the sentences that were asked about.
        // One that is about to be translated keeps its English back, so that translating it
        // is a test of the Latin and not of memory; so does one that was never asked about,
        // which the learner may still say they did not follow.
        let redo = p.to_redo();
        let asked = |i: usize| p.questions().iter().zip(&p.results).any(|(q, _)| q.sentence as usize == i + 1);
        let mut pos = 0usize;
        let sents: Vec<Value> = p
            .sents
            .iter()
            .enumerate()
            .map(|(i, ex)| {
                let words: Vec<Value> = ex
                    .words
                    .iter()
                    .map(|w| {
                        // On the last read-through every word opens freely.
                        let g = again || p.glossed.contains(&pos);
                        // Looking a word up shows what it means and what form it is, together.
                        let pr = g || p.parsed.contains(&pos);
                        let v = json!({
                            "pos": pos, "form": w.form, "glue": w.glue, "after": w.after, "glossed": p.glossed.contains(&pos),
                            "gloss": g.then(|| w.gloss.clone()), "lemma": g.then(|| w.lemma.clone()), "long": g.then(|| w.long.clone()),
                            "parse": pr.then(|| w.parse.clone()),
                        });
                        pos += 1;
                        v
                    })
                    .collect();
                let understood = p.phase == PPhase::Results && asked(i) && !redo.contains(&i);
                // The English is a verse's: where the next sentence is of the same verse, it
                // is given once, under the last of them.
                let repeated = again && p.sents.get(i + 1).is_some_and(|next| next.reference == ex.reference && !ex.reference.is_empty());
                json!({
                    "n": i + 1, "citation": ex.citation, "words": words,
                    "reference": ((again && !repeated) || understood).then(|| ex.reference.clone()),
                    // True when a question was asked about this sentence.
                    "asked": p.phase == PPhase::Results && asked(i),
                })
            })
            .collect();
        let questions: Vec<Value> = p.questions().iter().map(|q| json!({"question": q.question, "sentence": q.sentence, "options": q.options})).collect();
        let results: Vec<Value> = p
            .questions()
            .iter()
            .zip(&p.results)
            .enumerate()
            .map(|(i, (q, r))| {
                // The right answer would give away a sentence that is about to be translated.
                let right = q.at().is_none_or(|i| !redo.contains(&i));
                json!({"question": q.question, "sentence": q.sentence, "yours": p.answers.get(i), "model": right.then(|| q.answer.clone()),
                       "result": r.result, "comment": right.then(|| r.comment.clone())})
            })
            .collect();
        json!({
            "title": p.title, "phase": p.phase, "sentences": sents, "questions": questions, "results": results,
            "waiting": p.waiting, "reread": p.reread, "free": p.free, "lookups": p.glossed.len(),
            // The easier version, sentence for sentence: its words open freely, and are not stored.
            "easier": p.easier.as_ref().filter(|_| matches!(p.phase, PPhase::Reading | PPhase::Questions)).map(|e| match e {
                Ok(list) if list.is_empty() => json!({"waiting": true}),
                Ok(list) => json!({"sentences": list.iter().map(|s| json!({
                    "words": punctuated(&s.latin, &s.words).into_iter().map(|(w, after)| json!({
                        "form": w.form, "glue": false, "after": after, "gloss": w.gloss, "lemma": w.lemma, "long": "", "parse": w.parse, "glossed": false,
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>()}),
                Err(e) => json!({"error": e}),
            }),
            "recap": p.recap.as_ref().filter(|_| p.phase == PPhase::Done).map(|r| {
                let plan = self.plan();
                json!({
                    "words": r.words, "lookups": r.lookups, "asked": r.asked, "right": r.right,
                    "level_before": r.before, "level_after": r.after, "translated": r.translated, "average": r.average,
                    "chapter": r.chapter, "book": r.book, "words_today": r.words_today, "words_total": r.words_total,
                    "streak": r.streak, "rate": r.rate, "usual": r.usual, "milestones": r.milestones, "eased": r.eased, "pace": r.pace, "usual_pace": r.usual_pace,
                    "cefr": learner::cefr(self.store),
                    "next": plan.iter().find(|s| !s.done).map(Step::json),
                })
            }),
        })
    }

    // ---------------------------------------------------------------- pages

    /// The home page: placement, today's plan, the activity chart and the headline numbers.
    pub fn today(&self, st: &State) -> Value {
        // A new learner starts at the bottom, with no placement to choose.
        if self.store.ability().is_none() {
            let _ = self.store.set_ability(learner::START_LEVEL);
        }
        let ability = self.store.ability();
        let plan = self.plan();
        let now = paths::now();
        let today = self.store.day_of(now);
        let (counts, streak, _, spare) = self.activity();
        let cov = self.store.coverage();
        self.snapshot(&cov);
        let rows = learner::readings(self.store, 0);
        let day = self.store.day_start();
        // Someone who has done nothing yet is asked, once, whether they have Latin already.
        let welcome = counts.is_empty() && self.store.pref("welcomed").is_none();
        let active = st
            .session
            .as_ref()
            .filter(|s| s.phase != Phase::Summary)
            .map(|s| json!({"kind": "session", "label": s.label, "done": s.done, "target": s.target}))
            .or_else(|| st.passage.as_ref().filter(|p| p.phase != PPhase::Done).map(|p| json!({"kind": "passage", "label": p.title})));
        json!({
            "level": ability.unwrap_or(learner::START_LEVEL),
            "level_label": learner::level_label(ability.unwrap_or(learner::START_LEVEL)),
            "cefr": learner::cefr(self.store),
            "plan": plan.iter().map(Step::json).collect::<Vec<_>>(),
            "all_done": plan.iter().all(|s| s.done),
            "streak": streak,
            // Days off in hand: a missed day uses one and the run goes on.
            "spare": spare,
            "words_today": rows.iter().filter(|r| r.ts >= day).map(|r| r.words).sum::<i64>(),
            "words_week": rows.iter().filter(|r| r.ts >= day - 6 * DAY).map(|r| r.words).sum::<i64>(),
            "words_total": rows.iter().map(|r| r.words).sum::<i64>(),
            "lookup_rate": learner::lookup_rate(&rows, 0, 5),
            "today": today,
            "today_count": counts.get(&today).copied().unwrap_or(0),
            "activity": counts.iter().map(|(d, n)| json!([d, n])).collect::<Vec<_>>(),
            "year_total": counts.values().sum::<i64>(),
            "steps_done": plan.iter().filter(|s| s.done).count(),
            "due": select::reviews_waiting(self.store),
            "tracked_words": self.store.lemmas_tracked(),
            "coverage": {"known": cov.known, "total": cov.total, "of_text": cov.of_text, "shown": cov.evidenced, "shown_of_text": cov.evidenced_of_text},
            "active": active,
            "notice": st.notice,
            "notice_link": link_json(st.notice.as_deref()),
            "ai": self.ai_on,
            "welcome": welcome,
            "placements": PLACEMENTS.iter().map(|p| json!({"title": p.0, "detail": p.1, "level": p.2})).collect::<Vec<_>>(),
        })
    }

    /// Work done on each of the learner's days in the past year, the run of days up to
    /// today, the longest run in that year, and the days off still in hand.
    fn activity(&self) -> (HashMap<i64, i64>, i64, i64, i64) {
        let now = paths::now();
        let today = self.store.day_of(now);
        let mut counts: HashMap<i64, i64> = HashMap::new();
        for (ts, _, _, _) in self.store.attempts_since(now - 372 * DAY) {
            *counts.entry(self.store.day_of(ts)).or_default() += 1;
        }
        let mut days: Vec<i64> = counts.keys().copied().collect();
        days.sort();
        let (streak, best, spare) = learner::streak(&days, today);
        (counts, streak, best, spare)
    }

    /// The milestones: each a number to reach, in the order they come within their kind.
    fn milestones(&self) -> Vec<Milestone> {
        let books = self.store.books().unwrap_or_default();
        let (mut chapters_read, mut finished) = (0i64, 0i64);
        for (book, mark) in &self.store.bookmarks() {
            if books.iter().any(|b| b.id == *book) {
                chapters_read += self.store.chapters_read(*book, *mark);
                finished += self.store.book_finished(*book) as i64;
            }
        }
        let chapters_total: i64 = books.iter().map(|b| b.chapters).sum();
        let words: i64 = learner::readings(self.store, 0).iter().map(|r| r.words).sum();
        let cefr = learner::cefr(self.store);
        let band = cefr.index as i64;
        let mut out: Vec<Milestone> = Vec::new();
        let mut ladder = |kind: &'static str, have: i64, steps: &[(i64, &str)]| {
            for (goal, title) in steps {
                out.push(Milestone { kind, title: title.to_string(), goal: *goal, have: have.min(*goal), done: have >= *goal });
            }
        };
        ladder("read", words, &[(500, "500 words of Latin read"), (2_500, "2,500 words read"), (10_000, "10,000 words read"), (40_000, "40,000 words read"), (100_000, "100,000 words: as much as the New Testament")]);
        ladder("passages", self.store.passages_read(), &[(1, "Your first passage"), (10, "10 passages read"), (50, "50 passages read"), (150, "150 passages read"), (400, "400 passages read")]);
        ladder("chapters", chapters_read, &[(1, "A whole chapter read"), (5, "5 chapters read"), (21, "21 chapters: the length of John"), (60, "60 chapters read"), (chapters_total.max(61), "The whole New Testament")]);
        ladder("books", finished, &[(1, "A whole book finished"), (4, "Four books finished")]);
        ladder("sentences", self.store.sentences_done(), &[(25, "25 sentences translated"), (100, "100 sentences translated"), (500, "500 sentences translated"), (2000, "2,000 sentences translated")]);
        ladder("words", self.store.coverage().evidenced as i64, &[(25, "25 words shown"), (100, "100 words shown"), (300, "300 words shown"), (750, "750 words shown"), (1500, "1,500 words shown")]);
        ladder("streak", self.activity().2, &[(3, "Three days running"), (7, "A week without a gap"), (30, "Thirty days running"), (100, "A hundred days running")]);
        ladder("level", band, &[(2, "Gradus III: elementary reader"), (3, "Gradus IV: intermediate reader"), (4, "Gradus V: upper intermediate reader")]);
        out
    }

    /// Note today's level and the number of words shown, once a day, so that Progress can
    /// draw how they have moved. Only the last four hundred days are kept.
    fn snapshot(&self, cov: &crate::store::Coverage) {
        let today = self.store.day_of(paths::now());
        let mut days = self.history();
        let entry = (today, cov.evidenced as i64, (self.ability() * 10.0).round() / 10.0);
        match days.last_mut() {
            Some(last) if last.0 == today => {
                if *last == entry {
                    return;
                }
                *last = entry;
            }
            _ => days.push(entry),
        }
        let keep = days.len().saturating_sub(400);
        let _ = self.store.set_pref("history", &serde_json::to_string(&days[keep..]).unwrap_or_default());
    }

    /// (day, words shown, level) for each day the learner opened the app.
    fn history(&self) -> Vec<(i64, i64, f64)> {
        self.store.pref("history").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
    }

    /// The grammar reference: every skill with its explanation and a worked example from
    /// the text, and the pairs that are easily confused.
    pub fn grammar(&self) -> Value {
        let states = self.store.skill_states();
        let counts = self.store.skill_counts(&self.store.scope());
        json!({
            "skills": SKILLS.iter().map(|s| {
                let example = select::example_for(self.store, s.id).and_then(|id| self.store.load(Source::Vulgate, id).ok());
                json!({
                    "id": s.id, "name": s.name, "group": s.group, "tagged": s.tagged, "card": s.card,
                    "count": counts.get(s.id).copied().unwrap_or(0),
                    "status": learner::status_now(states.get(s.id)).label(),
                    "example": example.map(|e| json!({"citation": e.citation, "translation": e.reference, "words": e.words.iter().map(|w| json!({
                        "form": w.form, "glue": w.glue, "after": w.after, "gloss": w.gloss, "lemma": w.lemma, "long": w.long, "parse": w.parse, "glossed": false,
                    })).collect::<Vec<_>>()})),
                })
            }).collect::<Vec<_>>(),
            "contrasts": CONTRASTS.iter().map(|c| json!({"id": c.id, "name": c.name, "card": c.card, "a": skills::skill_name(c.a), "b": skills::skill_name(c.b)})).collect::<Vec<_>>(),
        })
    }

    /// Words in the review schedule.
    pub fn words(&self) -> Value {
        // Anything due by the end of the learner's day is due now.
        let now = self.store.day_end();
        let words = self.store.tracked_words();
        let due = words.iter().filter(|w| w.due <= now).count();
        json!({"now": now, "due": due, "words": words})
    }

    /// The drill page: confusable pairs and single skills, with how each stands.
    pub fn skills(&self) -> Value {
        let counts = self.store.skill_counts(&self.store.scope());
        let states = self.store.skill_states();
        let (focus, avoid) = (self.store.focus(), self.store.avoid());
        let count = |id: &str| counts.get(id).copied().unwrap_or(0);
        let rec = learner::recommend(self.store);
        json!({
            "recommended": rec.as_ref().map(|r| json!({"title": r.title(), "reason": r.reason(), "tag": r.tag(), "contrast": r.contrast.is_some()})),
            "contrasts": CONTRASTS.iter().map(|c| json!({"id": c.id, "name": c.name, "count": count(c.a).min(count(c.b)), "card": c.card})).collect::<Vec<_>>(),
            "skills": SKILLS.iter().map(|s| {
                let st = states.get(s.id);
                json!({
                    "id": s.id, "name": s.name, "group": s.group, "tagged": s.tagged, "card": s.card, "count": count(s.id),
                    "status": learner::status_now(st).label(),
                    "mastery": learner::mastery(st, paths::now()),
                    "ok": st.map(|x| x.ok).unwrap_or(0.0), "bad": st.map(|x| x.bad).unwrap_or(0.0),
                    "focus": focus.iter().any(|f| f == s.id), "avoid": avoid.iter().any(|f| f == s.id),
                })
            }).collect::<Vec<_>>(),
            "ai": self.ai_on,
        })
    }

    /// Put a skill on, or take it off, the focus or avoid list.
    pub fn toggle_skill(&self, id: &str, list: &str) -> Result<()> {
        if skills::skill(id).is_none() {
            bail!("unknown skill");
        }
        let (mut focus, mut avoid) = (self.store.focus(), self.store.avoid());
        if list == "clear" {
            focus.retain(|s| s != id);
            avoid.retain(|s| s != id);
        } else {
            let (on, off) = if list == "focus" { (&mut focus, &mut avoid) } else { (&mut avoid, &mut focus) };
            if let Some(p) = on.iter().position(|s| s == id) {
                on.remove(p);
            } else {
                on.push(id.to_string());
                off.retain(|s| s != id);
            }
        }
        self.store.set_focus(&focus)?;
        self.store.set_avoid(&avoid)
    }

    /// Books, where the learner is in each, and which are chosen as sources.
    /// Books in the order worth reading them, how hard each is for this learner, where the
    /// learner is in each, and which are chosen as sources for practice.
    pub fn books(&self) -> Value {
        let scope = self.store.scope();
        let path = self.store.reading_path();
        let hard = self.store.book_difficulty();
        let last = self.store.last_book();
        let level = self.ability();
        let recommended = self.store.recommended_book().map(|b| b.id);
        json!({
            "label": self.store.scope_label(&scope),
            "sentences": self.store.count_scope(&scope),
            "last_book": last,
            "recommended": recommended,
            "reread_due": self.store.reread_due().and_then(|(_, first, _)| self.store.load(Source::Vulgate, first).ok()).map(|e| e.citation),
            "books": path.iter().map(|b| {
                let item = scope.items.iter().find(|i| i.book_id == b.id);
                let mark = self.store.bookmark(b.id);
                let read: i64 = mark.map(|m| self.store.corpus.query_row("SELECT count(*) FROM sentences WHERE book_id=?1 AND id <= ?2", rusqlite::params![b.id, m], |r| r.get(0)).unwrap_or(0)).unwrap_or(0);
                let difficulty = hard.get(&b.id).copied().unwrap_or(50.0);
                // Reading allows lookups, so a book can be well above the level and still be readable.
                let fit = if difficulty <= level + 18.0 { "comfortable" } else if difficulty <= level + 36.0 { "a stretch" } else { "hard for now" };
                json!({
                    "id": b.id, "name": b.name, "chapters": b.chapters, "sentences": b.sentences,
                    "selected": item.is_some(), "from": item.map(|i| i.from).unwrap_or(1), "to": item.map(|i| i.to).unwrap_or(b.chapters),
                    "place": mark.and_then(|m| self.store.load(Source::Vulgate, m).ok()).map(|e| e.citation),
                    "read": read,
                    "difficulty": difficulty,
                    "fit": fit,
                    "partial": b.sentences < 150,
                    "finished": self.store.book_finished(b.id),
                })
            }).collect::<Vec<_>>(),
        })
    }

    pub fn set_scope(&self, items: Vec<ScopeItem>) -> Result<()> {
        let books = self.store.books()?;
        let mut clean: Vec<ScopeItem> = items
            .into_iter()
            .filter_map(|i| {
                let b = books.iter().find(|b| b.id == i.book_id)?;
                let from = i.from.clamp(1, b.chapters);
                Some(ScopeItem { book_id: b.id, from, to: i.to.clamp(from, b.chapters) })
            })
            .collect();
        clean.sort_by_key(|i| i.book_id);
        clean.dedup_by_key(|i| i.book_id);
        // Every book in full is the same as no restriction.
        if clean.len() == books.len() && clean.iter().all(|i| i.from == 1 && books.iter().any(|b| b.id == i.book_id && b.chapters == i.to)) {
            clean.clear();
        }
        self.store.set_scope(&Scope { items: clean })
    }

    /// Level, vocabulary, skills and the week in review.
    pub fn progress(&self) -> Value {
        let now = paths::now();
        let ability = self.ability();
        let cov = self.store.coverage();
        let states = self.store.skill_states();
        let week = self.store.attempts_since(now - 7 * DAY);
        let counted: Vec<f64> = week.iter().filter(|a| a.3).map(|a| a.2).collect();
        let mut days: Vec<i64> = week.iter().map(|a| self.store.day_of(a.0)).collect();
        days.sort();
        days.dedup();
        let learned = self.store.scalar("SELECT count(*) FROM vocab WHERE user_id=?1 AND ok >= 3 AND last_ts >= ?2", vals![now - 7 * DAY]);
        let stored = self.store.scalar("SELECT count(*) FROM lemma_state WHERE user_id=?1 AND last_ts >= ?2", vals![now - 7 * DAY]);
        let probes = self.store.uq("SELECT count(*), CAST(coalesce(sum(correct), 0) AS BIGINT) FROM probes WHERE user_id=?1 AND ts >= ?2", vals![now - 7 * DAY]);
        let rec = learner::recommend(self.store);
        let mut tally: HashMap<&str, usize> = HashMap::new();
        for s in SKILLS {
            *tally.entry(learner::status_now(states.get(s.id)).label()).or_default() += 1;
        }
        let mut recent = self.store.recent_scores(30);
        recent.reverse();
        self.snapshot(&cov);
        let cefr = learner::cefr(self.store);
        let (_, streak, best_streak, spare) = self.activity();
        let rows = learner::readings(self.store, 0);

        // The last twelve weeks, oldest first: what was done in each.
        let today = self.store.day_of(now);
        let mut weeks = [(0i64, 0i64); 12];
        for (ts, mode, _, _) in self.store.attempts_since(now - 84 * DAY) {
            let back = ((today - self.store.day_of(ts)) / 7) as usize;
            if back < 12 {
                let w = &mut weeks[11 - back];
                if mode == "reading" || mode == "rereading" { w.1 += 1 } else { w.0 += 1 }
            }
        }

        // Reading: how far through each book, and through the whole.
        let books = self.store.books().unwrap_or_default();
        let marks = self.store.bookmarks();
        let (mut chapters_read, mut finished) = (0i64, Vec::new());
        for (book, mark) in &marks {
            if let Some(b) = books.iter().find(|b| b.id == *book) {
                chapters_read += self.store.chapters_read(*book, *mark);
                if self.store.book_finished(*book) {
                    finished.push(b.name.clone());
                }
            }
        }
        let chapters_total: i64 = books.iter().map(|b| b.chapters).sum();
        let passages = self.store.passages_read();
        let sentences = self.store.sentences_done();

        let milestones = self.milestones();

        json!({
            "streak": streak, "best_streak": best_streak, "spare": spare,
            "weeks": weeks.iter().map(|w| json!({"sentences": w.0, "passages": w.1})).collect::<Vec<_>>(),
            "history": self.history().iter().map(|h| json!({"day": h.0, "words": h.1, "level": h.2})).collect::<Vec<_>>(),
            "today": today,
            "reading": {
                "passages": passages, "chapters": chapters_read, "chapters_total": chapters_total, "finished": finished, "sentences": sentences,
                "words": rows.iter().map(|r| r.words).sum::<i64>(),
                "words_week": rows.iter().filter(|r| r.ts >= now - 7 * DAY).map(|r| r.words).sum::<i64>(),
                // Look-ups per hundred words: over the last five passages, and the five before.
                "lookup_rate": learner::lookup_rate(&rows, 0, 5),
                "lookup_rate_before": learner::lookup_rate(&rows, 5, 5),
                // Words a minute, over the same two stretches.
                "pace": learner::pace(&rows, 0, 5),
                "pace_before": learner::pace(&rows, 5, 5),
            },
            "milestones": milestones,
            // What moves the level, and by how much: said in one place, beside the numbers.
            "influence": learner::INFLUENCE.iter().map(|(what, share, why)| json!({"what": what, "share": share, "why": why})).collect::<Vec<_>>(),
            "level": ability, "level_label": learner::level_label(ability),
            "cefr": cefr,
            "attempts": self.store.counted_attempts(),
            "coverage": {"known": cov.known, "total": cov.total, "of_text": cov.of_text, "shown": cov.evidenced, "shown_of_text": cov.evidenced_of_text},
            "tracked_words": self.store.lemmas_tracked(),
            "recent_scores": recent,
            "statuses": tally,
            "skills": SKILLS.iter().map(|s| {
                let st = states.get(s.id);
                json!({"id": s.id, "name": s.name, "group": s.group, "tagged": s.tagged, "status": learner::status_now(st).label(),
                       "mastery": learner::mastery(st, now),
                       "ok": st.map(|x| x.ok).unwrap_or(0.0), "bad": st.map(|x| x.bad).unwrap_or(0.0)})
            }).collect::<Vec<_>>(),
            "week": {
                "sentences": week.iter().filter(|a| a.1 != "reading").count(),
                "passages": week.iter().filter(|a| a.1 == "reading").count(),
                "average": if counted.is_empty() { Value::Null } else { json!(counted.iter().sum::<f64>() / counted.len() as f64) },
                "days": days.len(),
                "words_learned": learned,
                "words_stored": stored,
                "checks": probes.first().map(|r| r.i(0)).unwrap_or(0),
                "checks_right": probes.first().map(|r| r.i(1)).unwrap_or(0),
                "focus": rec.map(|r| json!({"title": r.title(), "reason": r.reason()})),
            },
        })
    }

    /// Go back to the bottom of Gradus II, keeping the history of what was done. Whatever is in
    /// progress is closed, since it was chosen for the old level.
    pub fn restart_level(&self, st: &mut State) -> Result<()> {
        self.store.place(learner::START_LEVEL)?;
        st.session = None;
        st.passage = None;
        st.notice = Some("Your level is back at the start of Gradus II. The sentences will be short and simple again, and get harder as you do.".into());
        Ok(())
    }

    pub fn settings(&self) -> Value {
        json!({
            "session_length": self.session_length, "passage_length": self.passage_length,
            "passages_per_day": self.passages_per_day, "practice_goal": self.practice_goal, "explain_new": self.explain_new,
            "level": self.ability(), "level_label": learner::level_label(self.ability()), "ai": self.ai_on,
            "cefr": learner::cefr(self.store),
            "reading": self.reading(),
            "reminder": self.reminder(),
            "focus": self.store.focus().iter().map(|s| skills::skill_name(s).to_string()).collect::<Vec<_>>(),
            "avoid": self.store.avoid().iter().map(|s| skills::skill_name(s).to_string()).collect::<Vec<_>>(),
        })
    }

    /// The daily reminder: whether it is on, and the hour (0 to 23, on the learner's clock).
    fn reminder(&self) -> Value {
        let r = crate::remind::Reminder::load(self.store);
        json!({"on": r.on, "hour": r.hour, "email": r.email})
    }

    /// How the learner likes the Latin set (face, size, spacing, weight), or null if they
    /// have never chosen. Kept with the account so it follows them between devices.
    fn reading(&self) -> Value {
        let Some(raw) = self.store.pref("reading") else { return Value::Null };
        let parts: Vec<&str> = raw.split(',').collect();
        // Choices saved before a setting existed are kept, with the default for the new one.
        if parts.len() > READING.len() || parts.len() < 4 || !parts.iter().zip(READING).all(|(p, (_, allowed))| allowed.contains(p)) {
            return Value::Null;
        }
        Value::Object(READING.iter().enumerate().map(|(i, (key, allowed))| (key.to_string(), json!(parts.get(i).copied().unwrap_or(allowed[0])))).collect())
    }

    pub fn set_settings(&self, v: &Value) -> Result<()> {
        if v["reading"].is_object() {
            // Only the offered choices are stored; anything else falls back to the default.
            let chosen: Vec<&str> = READING.iter().map(|(key, allowed)| v["reading"][key].as_str().and_then(|c| allowed.iter().find(|a| **a == c).copied()).unwrap_or(allowed[0])).collect();
            self.store.set_pref("reading", &chosen.join(","))?;
        }
        if let Some(n) = v["session_length"].as_u64() {
            self.store.set_pref("session_length", &n.clamp(3, 30).to_string())?;
        }
        if let Some(n) = v["passages_per_day"].as_u64() {
            self.store.set_pref("passages_per_day", &n.clamp(1, 6).to_string())?;
        }
        if let Some(n) = v["practice_goal"].as_u64() {
            self.store.set_pref("practice_goal", &n.clamp(3, 20).to_string())?;
        }
        if let Some(n) = v["passage_length"].as_u64() {
            self.store.set_pref("passage_length", &n.clamp(3, 12).to_string())?;
        }
        if let Some(on) = v["explain_new"].as_bool() {
            self.store.set_pref("explain_new", if on { "on" } else { "off" })?;
        }
        if let Some(l) = v["level"].as_f64() {
            // Placement: only the offered starting points are accepted.
            if PLACEMENTS.iter().any(|p| (p.2 - l).abs() < 1e-6) {
                self.store.place(l)?;
                self.store.set_pref("welcomed", "1")?;
            }
        }
        if v["welcomed"].as_bool() == Some(true) {
            self.store.set_pref("welcomed", "1")?;
        }
        if v["reminder"].is_object() {
            let mut r = crate::remind::Reminder::load(self.store);
            if let Some(on) = v["reminder"]["on"].as_bool() {
                r.on = on;
            }
            if let Some(h) = v["reminder"]["hour"].as_u64() {
                r.hour = h.min(23) as i64;
            }
            // Filled in by the server from the sign-in and the browser's clock, never by the page.
            if let Some(e) = v["reminder"]["email"].as_str() {
                r.email = e.to_string();
            }
            if let Some(tz) = v["reminder"]["tz"].as_i64() {
                r.tz = tz;
            }
            r.save(self.store)?;
        }
        Ok(())
    }
}

/// The reading choices offered, each with its allowed values (the first is the default).
const READING: [(&str, &[&str]); 7] = [
    ("font", &["garamond", "lora", "sans"]),
    ("size", &["m", "s", "l", "xl"]),
    ("spacing", &["normal", "tight", "loose"]),
    ("weight", &["regular", "medium"]),
    ("punctuation", &["on", "off"]),
    ("macrons", &["off", "on"]),
    ("audio", &["off", "on"]),
];

/// The difficulty the placement check starts at, and how far each of its sentences moves
/// from the one before: large steps first, to cover the ground, then small ones.
const PLACEMENT_START: f64 = 18.0;
const PLACEMENT_STEPS: [f64; 8] = [14.0, 12.0, 10.0, 8.0, 6.0, 5.0, 4.0, 4.0];
/// How far under the difficulty the check ended at the level is set.
const PLACEMENT_MARGIN: f64 = 6.0;
/// The answer for someone who cannot say: it counts as wrong, and saves a guess.
const CANNOT_TELL: &str = "I cannot tell";

/// First-time explanations that can be marked as read.
const GUIDES: [&str; 3] = ["reading", "sentence", "write"];

/// True when two pieces of Latin are the same words in the same order, whatever their
/// capitals, punctuation, long marks, or use of j and v.
fn same_latin(a: &str, b: &str) -> bool {
    let norm = |s: &str| -> Vec<String> {
        crate::corpus::plain(s)
            .to_lowercase()
            .replace('j', "i")
            .replace('v', "u")
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect()
    };
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a == b
}

/// The words of an easier sentence, each with the punctuation that follows it in the
/// sentence as written. The model gives the words bare; the marks are found by walking the
/// text. A word that cannot be found keeps no mark.
fn punctuated<'a>(latin: &str, words: &'a [crate::ai::ComposedWord]) -> Vec<(&'a crate::ai::ComposedWord, String)> {
    let mut rest = latin;
    words
        .iter()
        .map(|w| {
            let mut after = String::new();
            if let Some(at) = rest.find(w.form.as_str()) {
                rest = &rest[at + w.form.len()..];
                after = rest.chars().take_while(|c| !c.is_alphanumeric() && !c.is_whitespace()).collect();
                rest = &rest[after.len()..];
            }
            (w, after)
        })
        .collect()
}

/// A number to reach.
#[derive(Clone, Debug, Serialize)]
pub struct Milestone {
    pub kind: &'static str,
    pub title: String,
    pub goal: i64,
    pub have: i64,
    pub done: bool,
}

/// What a passage's questions are kept under: its words and how many detail questions were
/// asked for. It goes by the text, not by sentence numbers, which change when the corpus is
/// rebuilt. (FNV-1a, written out so that the key is the same on every build.)
fn passage_key(sents: &[Exercise], details: usize) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in sents.iter().flat_map(|e| e.text.bytes().chain(std::iter::once(b'|'))) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}:{}:{details}", sents.len())
}

/// Where a message points, when it tells the learner to go somewhere: (label, address).
fn link_json(notice: Option<&str>) -> Value {
    match notice.and_then(notice_link) {
        Some((label, href)) => json!({"label": label, "href": href}),
        None => Value::Null,
    }
}

fn notice_link(text: &str) -> Option<(&'static str, &'static str)> {
    if text.contains("in Settings") {
        Some(("Open sources", "/settings#sources"))
    } else if text.contains("Read page") {
        Some(("Go to Read", "/read"))
    } else if text.contains("Nothing is due") || text.contains("Today's plan is done") {
        Some(("Read on", "/read"))
    } else {
        None
    }
}

fn lemmas_at(ex: Option<&Exercise>, idx: &BTreeSet<usize>) -> Vec<String> {
    let Some(ex) = ex else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for &i in idx {
        if let Some(w) = ex.words.get(i) {
            if !out.contains(&w.lemma) {
                out.push(w.lemma.clone());
            }
        }
    }
    out
}

/// The verdict on every question of a passage, in order: a chosen answer is right or wrong
/// by what was chosen, and the rest take the judge's verdicts as they come.
fn merge_results(p: &Passage, judged: Vec<PResult>) -> Vec<PResult> {
    let mut judged = judged.into_iter();
    p.questions()
        .iter()
        .zip(&p.answers)
        .map(|(q, a)| {
            if q.choice() {
                PResult { result: if *a == q.answer { "correct" } else { "wrong" }.into(), comment: String::new() }
            } else {
                judged.next().unwrap_or(PResult { result: "wrong".into(), comment: String::new() })
            }
        })
        .collect()
}

fn reset_for_exercise(s: &mut Session, retry: bool) {
    if !retry {
        s.glossed.clear();
        s.parsed.clear();
        s.unsure.clear();
        s.note = None;
        s.bank = false;
    }
    s.retry = retry;
    s.gave_up = false;
    s.grade = None;
    s.applied = None;
    s.answer.clear();
    s.qa.clear();
    s.probe = None;
    s.error = None;
    s.seq += 1;
    s.phase = Phase::Answering;
}

/// Where a learner may say they stand, with the ability each starts from.
pub const PLACEMENTS: &[(&str, &str, f64)] = &[
    ("New to Latin", "You know a few words and the idea of cases", 6.0),
    ("Working through a primer", "You know the common endings and are meeting the subjunctive", 20.0),
    ("Reading with help", "You can read simple Gospel passages with a dictionary", 40.0),
    ("Comfortable reader", "You read the Gospels and want harder syntax", 62.0),
];

/// Lenient comparison for the correction step: most of the expected content words are present.
pub fn close_enough(typed: &str, expected: &str) -> bool {
    const SKIP: &[&str] = &["the", "a", "an", "and", "of", "to", "that", "is", "was", "be", "it", "in", "on", "or"];
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|w| !w.is_empty() && !SKIP.contains(w))
            .map(String::from)
            .collect()
    };
    let want = words(expected);
    let got = words(typed);
    if want.is_empty() {
        return !got.is_empty();
    }
    // Compare on a short stem so "saying" matches "say" and "threatened" matches "threaten".
    let stem = |w: &str| w.chars().take(4).collect::<String>();
    let hits = want.iter().filter(|w| got.iter().any(|g| g == *w || (w.len() >= 4 && stem(g) == stem(w)))).count();
    hits as f64 / want.len() as f64 >= 0.7
}

const CASES: [(&str, char, &str); 6] = [
    ("Nominative", 'n', "case.nomacc"),
    ("Accusative", 'a', "case.nomacc"),
    ("Genitive", 'g', "case.gen"),
    ("Dative", 'd', "case.dat"),
    ("Ablative", 'b', "case.abl"),
    ("Vocative", 'v', "case.voc"),
];
const TENSES: [(&str, char, &str); 6] = [
    ("Present", 'p', "tense.present"),
    ("Imperfect", 'i', "tense.imperfect"),
    ("Future", 'f', "tense.future"),
    ("Perfect", 'r', "tense.perfect"),
    ("Pluperfect", 'l', "tense.pluperfect"),
    ("Future perfect", 't', "tense.futperf"),
];
const MOODS: [(&str, char, &str); 5] = [
    ("Indicative", 'i', "mood.subjunctive"),
    ("Subjunctive", 's', "mood.subjunctive"),
    ("Imperative", 'm', "mood.imperative"),
    ("Infinitive", 'n', "mood.infinitive"),
    ("Participle", 'p', "mood.participle"),
];

/// Build a quick question about one word, answered from the treebank without the model.
pub fn build_probe(ex: &Exercise, states: &HashMap<String, SkillState>, focus: &[String]) -> Option<Probe> {
    if ex.source != Source::Vulgate {
        return None;
    }
    // (word index, kind, option index, skill)
    let mut cands: Vec<(usize, u8, usize, &'static str)> = Vec::new();
    for (i, w) in ex.words.iter().enumerate() {
        let m: Vec<char> = w.morph.chars().collect();
        if m.len() < 10 {
            continue;
        }
        if w.pos == "V-" {
            if matches!(m[3], 'i' | 's') {
                if let Some(p) = TENSES.iter().position(|t| t.1 == m[2]) {
                    cands.push((i, 1, p, TENSES[p].2));
                }
            }
            if let Some(p) = MOODS.iter().position(|t| t.1 == m[3]) {
                cands.push((i, 2, p, MOODS[p].2));
            }
        } else if matches!(w.pos.as_str(), "Nb" | "A-" | "Pp" | "Pd" | "Pr") {
            if let Some(p) = CASES.iter().position(|t| t.1 == m[6]) {
                cands.push((i, 0, p, CASES[p].2));
            }
        }
    }
    if cands.is_empty() {
        return None;
    }
    let weights: Vec<f64> = cands
        .iter()
        .map(|c| {
            let mut w = match learner::status_now(states.get(c.3)) {
                Status::Weak => 4.0,
                Status::Rusty => 3.0,
                Status::Shaky => 2.5,
                Status::Untested => 2.0,
                Status::Strong => 1.0,
            };
            if focus.iter().any(|f| f == c.3) {
                w += 4.0;
            }
            w
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let mut roll = rand::thread_rng().gen::<f64>() * total;
    let mut pick = cands.len() - 1;
    for (i, w) in weights.iter().enumerate() {
        roll -= w;
        if roll <= 0.0 {
            pick = i;
            break;
        }
    }
    let (word, kind, correct, skill) = cands[pick];
    let form = &ex.words[word].form;
    let (question, options): (String, Vec<&str>) = match kind {
        0 => (format!("In this sentence, what case is \"{form}\"?"), CASES.iter().map(|c| c.0).collect()),
        1 => (format!("What tense is \"{form}\"?"), TENSES.iter().map(|c| c.0).collect()),
        _ => (format!("What form of the verb is \"{form}\"?"), MOODS.iter().map(|c| c.0).collect()),
    };
    Some(Probe { word, question, options: options.into_iter().map(String::from).collect(), correct, skill: skill.to_string(), chosen: None })
}
