//! Application state and behaviour. Rendering lives in `ui.rs`.

use crate::ai::{Ai, Composed, FocusPlan, Grade, PQuestion, PResult};
use crate::config::Config;
use crate::learner::{self, Applied, Contrast, Outcome, Recommendation, Status, CONTRASTS};
use crate::paths;
use crate::select;
use crate::skills::{self, SKILLS};
use crate::store::{Book, Exercise, Scope, ScopeItem, SkillState, Source, Store};
use rand::Rng;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};

/// A single-line text input with a cursor.
#[derive(Default, Clone)]
pub struct Input {
    pub text: String,
    pub cursor: usize,
}

impl Input {
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }
    fn byte(&self, ci: usize) -> usize {
        self.text.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(self.text.len())
    }
    fn len(&self) -> usize {
        self.text.chars().count()
    }
    /// Returns true when the key was consumed.
    pub fn handle(&mut self, k: KeyEvent) -> bool {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Char('u') if ctrl => self.clear(),
            KeyCode::Char('w') if ctrl => {
                let chars: Vec<char> = self.text.chars().collect();
                let mut i = self.cursor;
                while i > 0 && chars[i - 1] == ' ' {
                    i -= 1;
                }
                while i > 0 && chars[i - 1] != ' ' {
                    i -= 1;
                }
                let (a, b) = (self.byte(i), self.byte(self.cursor));
                self.text.replace_range(a..b, "");
                self.cursor = i;
            }
            KeyCode::Char('a') if ctrl => self.cursor = 0,
            KeyCode::Char('e') if ctrl => self.cursor = self.len(),
            KeyCode::Char(c) if !ctrl => {
                let b = self.byte(self.cursor);
                self.text.insert(b, c);
                self.cursor += 1;
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let (a, b) = (self.byte(self.cursor - 1), self.byte(self.cursor));
                    self.text.replace_range(a..b, "");
                    self.cursor -= 1;
                }
            }
            KeyCode::Delete => {
                if self.cursor < self.len() {
                    let (a, b) = (self.byte(self.cursor), self.byte(self.cursor + 1));
                    self.text.replace_range(a..b, "");
                }
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.len(),
            _ => return false,
        }
        true
    }
}

/// Results of background work, sent back to the interface thread.
pub enum Job {
    Graded(u64, Result<Grade, String>),
    Composed(String, Result<Vec<Composed>, String>),
    Focus(Result<FocusPlan, String>),
    Answer(u64, Result<String, String>),
    Gloss(String, Result<String, String>),
    Questions(u64, Result<Vec<PQuestion>, String>),
    Checked(u64, Result<Vec<PResult>, String>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Placement,
    Home,
    Session,
    Sources,
    Skills,
    Stats,
    Passage,
    Prompt(PromptKind),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PromptKind {
    ComposeTopic,
    FocusText,
    WordDrill,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Mode {
    Adaptive,
    ReadThrough,
    Drill,
    Contrast,
    Review,
    Compose,
    Passage,
}

impl Mode {
    /// Name stored with each attempt.
    pub fn code(&self) -> &'static str {
        match self {
            Mode::Adaptive => "adaptive",
            Mode::ReadThrough => "readthrough",
            Mode::Drill => "drill",
            Mode::Contrast => "contrast",
            Mode::Review => "review",
            Mode::Compose => "compose",
            Mode::Passage => "passage",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Card,
    /// Contrast drills: say which of the two features the sentence has before translating.
    Spot,
    Answering,
    Grading,
    SelfGrade,
    Feedback,
    Asking,
    AskWaiting,
    /// Re-translate the part that was missed.
    Fix,
    FixDone,
    Probe,
    ProbeDone,
    Summary,
}

pub struct Probe {
    pub word: usize,
    pub question: String,
    pub options: Vec<&'static str>,
    pub correct: usize,
    pub skill: &'static str,
    pub chosen: Option<usize>,
}

pub struct Card {
    pub title: &'static str,
    pub text: &'static str,
    pub example: Option<Exercise>,
}

/// A part of the sentence to translate again after a miss.
pub struct FixItem {
    pub tokens: Vec<usize>,
    pub latin: String,
    pub expected: String,
    /// True when the whole sentence is to be redone from memory.
    pub whole: bool,
    pub typed: Option<String>,
    pub matched: bool,
}

/// One step of today's plan.
#[derive(Clone)]
pub enum StepKind {
    Review,
    Practise,
    Drill(Recommendation),
    Read,
}

#[derive(Clone)]
pub struct Step {
    pub kind: StepKind,
    pub title: String,
    pub reason: String,
    pub done: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PPhase {
    Reading,
    Questions,
    Checking,
    Results,
    /// Without the model: the learner marks the sentences they did not follow.
    Mark,
}

/// Reading a run of consecutive sentences, then answering questions on them.
pub struct Passage {
    pub book_id: i64,
    pub title: String,
    pub sents: Vec<Exercise>,
    pub phase: PPhase,
    /// Word cursor across the whole passage.
    pub cursor: usize,
    pub on_text: bool,
    pub glossed: BTreeSet<usize>,
    pub parsed: BTreeSet<usize>,
    /// None while the questions are still being written.
    pub questions: Option<Result<Vec<PQuestion>, String>>,
    pub waiting: bool,
    pub q_idx: usize,
    pub answers: Vec<String>,
    pub input: Input,
    pub results: Vec<PResult>,
    pub seq: u64,
    pub scroll: u16,
}

impl Passage {
    /// (sentence index, word index) of a passage-wide word position.
    pub fn locate(&self, pos: usize) -> Option<(usize, usize)> {
        let mut left = pos;
        for (i, ex) in self.sents.iter().enumerate() {
            if left < ex.words.len() {
                return Some((i, left));
            }
            left -= ex.words.len();
        }
        None
    }
    pub fn word_count(&self) -> usize {
        self.sents.iter().map(|e| e.words.len()).sum()
    }
    /// Passage-wide position of the first word of a sentence.
    pub fn offset(&self, sent: usize) -> usize {
        self.sents.iter().take(sent).map(|e| e.words.len()).sum()
    }
    pub fn questions(&self) -> &[PQuestion] {
        match &self.questions {
            Some(Ok(q)) => q,
            _ => &[],
        }
    }
}

pub struct Session {
    pub mode: Mode,
    pub label: String,
    pub queue: VecDeque<(Source, i64)>,
    pub target: usize,
    pub done: usize,
    pub ex: Option<Exercise>,
    pub phase: Phase,
    pub input: Input,
    /// True while the word cursor is on the Latin, not the answer box.
    pub on_passage: bool,
    pub cursor: usize,
    pub glossed: BTreeSet<usize>,
    pub parsed: BTreeSet<usize>,
    pub retry: bool,
    pub gave_up: bool,
    pub grade: Option<Grade>,
    pub self_score: Option<f64>,
    pub applied: Option<Applied>,
    pub answer: String,
    pub qa: Vec<(String, String)>,
    pub probe: Option<Probe>,
    pub scores: Vec<f64>,
    pub start_ability: f64,
    pub seen: Vec<i64>,
    pub card: Option<Card>,
    pub seq: u64,
    pub show_words: bool,
    pub scroll: u16,
    pub error: Option<String>,
    pub probes_right: usize,
    pub probes_asked: usize,
    /// What a drill is about, stored with each attempt.
    pub tag: Option<String>,
    pub contrast: Option<&'static Contrast>,
    /// Result of the "which is it?" question, shown while translating.
    pub note: Option<(bool, String)>,
    pub fixes: Vec<FixItem>,
    pub fix_idx: usize,
    pub fixes_done: bool,
    /// Words that became known during this session.
    pub learned: Vec<String>,
    /// Words in the current sentence not yet taken as known.
    pub new_words: Vec<String>,
    /// What the plan suggests after this session.
    pub next: Option<Step>,
    pub offer: Option<Recommendation>,
}

/// A line on the drill screen: a mixed drill of two confusable skills, or a single skill.
pub enum DrillRow<'a> {
    Contrast(&'static Contrast, i64),
    Skill(&'a SkillRow),
}

pub struct SkillRow {
    pub skill: &'static skills::Skill,
    pub status: Status,
    pub count: i64,
}

pub const HOME_ITEMS: &[(&str, &str)] = &[
    ("Practise", "Sentences chosen for your level, weak points and focus"),
    ("Read a book", "A passage at a time with questions, or sentence by sentence"),
    ("Drill a skill or word", "One construction, a confusable pair, or a word"),
    ("Compose", "New practice sentences written by the model on a subject you choose"),
    ("Review", "Sentences you missed, returning at growing intervals"),
    ("Sources", "Choose which books and chapters to draw from"),
    ("Progress", "Your level and how each skill stands"),
    ("Quit", ""),
];

pub struct App {
    pub store: Store,
    pub cfg: Config,
    pub ai: Option<Ai>,
    tx: Sender<Job>,
    rx: Receiver<Job>,
    pub screen: Screen,
    pub home_idx: usize,
    pub status: String,
    pub busy: Option<String>,
    pub tick: u64,
    pub session: Option<Session>,
    pub books: Vec<Book>,
    pub src_idx: usize,
    pub src_scope: Scope,
    /// When true the Sources screen is choosing a book to read through.
    pub src_pick_book: bool,
    pub skill_rows: Vec<SkillRow>,
    pub skill_idx: usize,
    pub prompt: Input,
    pub place_idx: usize,
    pub plan: Vec<Step>,
    pub passage: Option<Passage>,
    pseq: u64,
    pub quit: bool,
    /// Probability of a follow-up question after a good answer. Tests set this to 0 or 1.
    pub probe_rate: f64,
}

pub const PLACEMENTS: &[(&str, &str, f64)] = &[
    ("New to Latin", "You know a few words and the idea of cases", 6.0),
    ("Working through a primer", "You know the common endings and are meeting the subjunctive", 20.0),
    ("Reading with help", "You can read simple Gospel passages with a dictionary", 40.0),
    ("Comfortable reader", "You read the Gospels and want harder syntax", 62.0),
];

impl App {
    pub fn new(store: Store, cfg: Config) -> App {
        let ai = Ai::from_config(&cfg);
        let (tx, rx) = channel();
        let screen = if store.ability().is_none() { Screen::Placement } else { Screen::Home };
        let books = store.books().unwrap_or_default();
        let src_scope = store.scope();
        let mut app = App {
            store,
            cfg,
            ai,
            tx,
            rx,
            screen,
            home_idx: 0,
            status: String::new(),
            busy: None,
            tick: 0,
            session: None,
            books,
            src_idx: 0,
            src_scope,
            src_pick_book: false,
            skill_rows: Vec::new(),
            skill_idx: 0,
            prompt: Input::default(),
            place_idx: 1,
            plan: Vec::new(),
            passage: None,
            pseq: 0,
            quit: false,
            probe_rate: 0.4,
        };
        app.refresh_home();
        app
    }

    // ---------- today's plan ----------

    /// Work out today's steps from what is due, what has been done today and what keeps going wrong.
    pub fn build_plan(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        let due = self.store.reviews_due().len();
        let reviewed = self.store.done_today("review");
        if due > 0 || reviewed > 0 {
            steps.push(Step {
                kind: StepKind::Review,
                title: if due > 0 { format!("Review {} sentence{} you missed", due.min(self.cfg.session_length), if due == 1 { "" } else { "s" }) } else { "Review".into() },
                reason: if due > 0 { "they are due again today".into() } else { format!("{reviewed} reviewed today") },
                done: due == 0,
            });
        }
        let practised = self.store.done_today("adaptive") as usize;
        let goal = self.cfg.session_length;
        steps.push(Step {
            kind: StepKind::Practise,
            title: format!("Practise {goal} sentences at your level"),
            reason: if practised == 0 { "chosen for your level, weak points and words due".into() } else { format!("{} of {goal} done today", practised.min(goal)) },
            done: practised >= goal,
        });
        if let Some(rec) = learner::recommend(&self.store) {
            steps.push(Step { title: rec.title(), reason: rec.reason(), kind: StepKind::Drill(rec), done: false });
        } else {
            for tag in self.store.drilled_today() {
                let name = learner::contrast(&tag).map(|c| c.name).or_else(|| skills::skill(&tag).map(|s| s.name));
                if let Some(name) = name {
                    steps.push(Step {
                        kind: StepKind::Practise,
                        title: format!("Drill: {name}"),
                        reason: "drilled today".into(),
                        done: true,
                    });
                    break;
                }
            }
        }
        let read_today = self.store.pref("read_day").map(|d| d == paths::day_start().to_string()).unwrap_or(false);
        let book = self.store.last_book().and_then(|id| self.books.iter().find(|b| b.id == id));
        steps.push(match book {
            Some(b) => {
                let place = self.store.bookmark(b.id).and_then(|id| self.store.load(Source::Vulgate, id).ok()).map(|ex| ex.citation);
                Step {
                    kind: StepKind::Read,
                    title: format!("Read on in {}", b.name),
                    reason: match place {
                        Some(p) => format!("after {p}"),
                        None => "from the beginning".into(),
                    },
                    done: read_today,
                }
            }
            None => Step { kind: StepKind::Read, title: "Read a passage".into(), reason: "choose a book to start reading in order".into(), done: read_today },
        });
        steps
    }

    /// Recompute the plan and put the cursor on the next thing to do.
    pub fn refresh_home(&mut self) {
        self.plan = self.build_plan();
        self.home_idx = self.plan.iter().position(|s| !s.done).unwrap_or(self.plan.len());
    }

    fn go_home(&mut self) {
        self.session = None;
        self.passage = None;
        self.screen = Screen::Home;
        self.refresh_skills();
        self.refresh_home();
    }

    fn run_step(&mut self, step: Step) {
        match step.kind {
            StepKind::Review => self.start_review(),
            StepKind::Practise => self.start_adaptive(),
            StepKind::Drill(rec) => self.start_recommended(&rec),
            StepKind::Read => match self.store.last_book() {
                Some(book) => self.start_passage(book),
                None => {
                    self.src_pick_book = true;
                    self.screen = Screen::Sources;
                }
            },
        }
    }

    fn start_review(&mut self) {
        let due = select::reviews(&self.store, self.cfg.session_length);
        if due.is_empty() {
            self.status = "Nothing is due for review.".into();
        } else {
            let n = due.len();
            self.start_session(Mode::Review, "Review".into(), due.into(), n, None);
        }
    }

    fn start_recommended(&mut self, rec: &Recommendation) {
        match rec.contrast {
            Some(c) => self.start_contrast(c),
            None => self.start_skill_drill(rec.skill),
        }
    }

    fn start_skill_drill(&mut self, skill: &'static skills::Skill) {
        let ids = select::drill_skill(&self.store, skill.id, self.cfg.session_length);
        if ids.is_empty() {
            self.status = format!("No sentences with {} in the current sources. Widen them under Sources.", skill.name);
            return;
        }
        let n = ids.len();
        if n < self.cfg.session_length {
            self.status = format!("Only {n} sentences with {} in the current sources.", skill.name);
        }
        let example = select::example_for(&self.store, skill.id).and_then(|id| self.store.load(Source::Vulgate, id).ok());
        let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
        self.start_session(Mode::Drill, format!("Drill: {}", skill.name), q, n, Some(Card { title: skill.name, text: skill.card, example }));
        if let Some(s) = self.session.as_mut() {
            s.tag = Some(skill.id.to_string());
        }
    }

    fn start_contrast(&mut self, c: &'static Contrast) {
        let ids = select::drill_contrast(&self.store, c, self.cfg.session_length);
        if ids.len() < 4 {
            self.status = format!("Too few sentences for \"{}\" in the current sources. Widen them under Sources.", c.name);
            return;
        }
        let n = ids.len();
        let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
        self.start_session(Mode::Contrast, c.name.to_string(), q, n, Some(Card { title: c.name, text: c.card, example: None }));
        if let Some(s) = self.session.as_mut() {
            s.tag = Some(c.id.to_string());
            s.contrast = Some(c);
        }
    }

    pub fn ability(&self) -> f64 {
        self.store.ability().unwrap_or(20.0)
    }

    // ---------- background jobs ----------

    pub fn on_tick(&mut self) {
        self.tick += 1;
        while let Ok(job) = self.rx.try_recv() {
            self.on_job(job);
        }
    }

    pub fn on_job(&mut self, job: Job) {
        match job {
            Job::Graded(seq, res) => self.on_graded(seq, res),
            Job::Composed(topic, res) => {
                self.busy = None;
                match res {
                    Ok(list) => self.start_composed(&topic, list),
                    Err(e) => {
                        self.go_home();
                        self.status = e;
                    }
                }
            }
            Job::Focus(res) => {
                self.busy = None;
                match res {
                    Ok(plan) => {
                        let _ = self.store.set_focus(&plan.focus);
                        let _ = self.store.set_avoid(&plan.avoid);
                        self.status = plan.reply;
                    }
                    Err(e) => self.status = e,
                }
                self.refresh_skills();
            }
            Job::Answer(seq, res) => {
                if let Some(s) = self.session.as_mut() {
                    if s.seq == seq && s.phase == Phase::AskWaiting {
                        let text = res.unwrap_or_else(|e| format!("(No answer: {e})"));
                        if let Some(last) = s.qa.last_mut() {
                            last.1 = text;
                        }
                        s.phase = Phase::Feedback;
                    }
                }
            }
            Job::Gloss(lemma, res) => {
                if let Ok(g) = res {
                    let _ = self.store.cache_gloss(&lemma, &g);
                    if let Some(ex) = self.session.as_mut().and_then(|s| s.ex.as_mut()) {
                        for w in ex.words.iter_mut().filter(|w| w.lemma == lemma && w.gloss.is_empty()) {
                            w.gloss = g.clone();
                        }
                    }
                    if let Some(p) = self.passage.as_mut() {
                        for w in p.sents.iter_mut().flat_map(|e| e.words.iter_mut()).filter(|w| w.lemma == lemma && w.gloss.is_empty()) {
                            w.gloss = g.clone();
                        }
                    }
                }
            }
            Job::Questions(seq, res) => {
                if let Some(p) = self.passage.as_mut() {
                    if p.seq == seq && p.questions.is_none() {
                        p.questions = Some(res);
                        if p.waiting {
                            p.waiting = false;
                            self.passage_proceed();
                        }
                    }
                }
            }
            Job::Checked(seq, res) => {
                let Some(p) = self.passage.as_mut() else { return };
                if p.seq != seq || p.phase != PPhase::Checking {
                    return;
                }
                match res {
                    Ok(r) => {
                        p.results = r;
                        p.phase = PPhase::Results;
                        p.scroll = 0;
                    }
                    Err(e) => {
                        self.status = format!("{e} Mark the sentences you did not follow yourself.");
                        p.input.clear();
                        p.phase = PPhase::Mark;
                    }
                }
            }
        }
    }

    // ---------- keys ----------

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        match self.screen {
            Screen::Placement => self.key_placement(k),
            Screen::Home => self.key_home(k),
            Screen::Session => self.key_session(k),
            Screen::Sources => self.key_sources(k),
            Screen::Skills => self.key_skills(k),
            Screen::Stats => {
                if matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                    self.go_home();
                }
            }
            Screen::Passage => self.key_passage_screen(k),
            Screen::Prompt(kind) => self.key_prompt(kind, k),
        }
    }

    fn key_placement(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.place_idx = self.place_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.place_idx = (self.place_idx + 1).min(PLACEMENTS.len() - 1),
            KeyCode::Enter => {
                let _ = self.store.set_ability(PLACEMENTS[self.place_idx].2);
                self.go_home();
                self.status = "Your level will adjust as you work. Press Enter to begin today's first step.".into();
            }
            _ => {}
        }
    }

    fn key_home(&mut self, k: KeyEvent) {
        if self.busy.is_some() {
            return;
        }
        let rows = self.plan.len() + HOME_ITEMS.len();
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.home_idx = self.home_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.home_idx = (self.home_idx + 1).min(rows - 1),
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let n = c.to_digit(10).unwrap() as usize;
                if (1..=HOME_ITEMS.len()).contains(&n) {
                    self.home_idx = self.plan.len() + n - 1;
                    self.home_select();
                }
            }
            KeyCode::Enter => self.home_select(),
            _ => {}
        }
    }

    fn home_select(&mut self) {
        self.status.clear();
        if let Some(step) = self.plan.get(self.home_idx).cloned() {
            if step.done {
                self.status = "That step is done for today. Choose another, or anything from the list below.".into();
            } else {
                self.run_step(step);
            }
            return;
        }
        match self.home_idx - self.plan.len() {
            0 => self.start_adaptive(),
            1 => {
                self.src_pick_book = true;
                self.src_scope = self.store.scope();
                if let Some(i) = self.store.last_book().and_then(|id| self.books.iter().position(|b| b.id == id)) {
                    self.src_idx = i;
                }
                self.screen = Screen::Sources;
            }
            2 => {
                self.refresh_skills();
                self.screen = Screen::Skills;
            }
            3 => {
                if self.ai.is_none() {
                    self.status = "Composing needs an API key: set ANTHROPIC_API_KEY or api_key in ~/.config/interpres/config.toml.".into();
                } else {
                    self.prompt.clear();
                    self.screen = Screen::Prompt(PromptKind::ComposeTopic);
                }
            }
            4 => self.start_review(),
            5 => {
                self.src_pick_book = false;
                self.src_scope = self.store.scope();
                self.screen = Screen::Sources;
            }
            6 => {
                self.refresh_skills();
                self.screen = Screen::Stats;
            }
            _ => self.quit = true,
        }
    }

    fn key_prompt(&mut self, kind: PromptKind, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => {
                if kind == PromptKind::ComposeTopic {
                    self.go_home();
                } else {
                    self.screen = Screen::Skills;
                }
            }
            KeyCode::Enter => {
                let text = self.prompt.text.trim().to_string();
                match kind {
                    PromptKind::ComposeTopic => self.request_compose(text),
                    PromptKind::FocusText => {
                        if text.is_empty() {
                            self.screen = Screen::Skills;
                        } else if let Some(ai) = self.ai.clone() {
                            self.busy = Some("Working out what to focus on".into());
                            self.screen = Screen::Skills;
                            let tx = self.tx.clone();
                            std::thread::spawn(move || {
                                let _ = tx.send(Job::Focus(ai.plan_focus(&text).map_err(|e| e.to_string())));
                            });
                        }
                    }
                    PromptKind::WordDrill => {
                        let ids = select::drill_lemma(&self.store, &text, self.cfg.session_length);
                        if ids.is_empty() {
                            self.status = format!("No sentences with \"{text}\" in the current sources.");
                            self.screen = Screen::Skills;
                        } else {
                            let n = ids.len();
                            let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
                            self.start_session(Mode::Drill, format!("Word drill: {text}"), q, n, None);
                        }
                    }
                }
            }
            _ => {
                self.prompt.handle(k);
            }
        }
    }

    // ---------- sources ----------

    fn scope_item(&self, book_id: i64) -> Option<usize> {
        self.src_scope.items.iter().position(|i| i.book_id == book_id)
    }

    fn key_sources(&mut self, k: KeyEvent) {
        let Some(book) = self.books.get(self.src_idx).cloned() else {
            self.screen = Screen::Home;
            return;
        };
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.src_idx = self.src_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.src_idx = (self.src_idx + 1).min(self.books.len().saturating_sub(1)),
            KeyCode::Esc => self.go_home(),
            KeyCode::Enter if self.src_pick_book => self.start_passage(book.id),
            KeyCode::Char('s') if self.src_pick_book => {
                let ids = select::read_through(&self.store, book.id, self.cfg.session_length);
                if ids.is_empty() {
                    self.status = format!("You have reached the end of {}. Press x to start it again.", book.name);
                } else {
                    let n = ids.len();
                    let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
                    self.start_session(Mode::ReadThrough, format!("Reading {}", book.name), q, n, None);
                }
            }
            KeyCode::Char('x') if self.src_pick_book => {
                let _ = self.store.db.execute("DELETE FROM bookmarks WHERE book_id=?1", rusqlite::params![book.id]);
                self.status = format!("{} will start from the beginning.", book.name);
            }
            _ if self.src_pick_book => {}
            KeyCode::Char(' ') => match self.scope_item(book.id) {
                Some(i) => {
                    self.src_scope.items.remove(i);
                }
                None => self.src_scope.items.push(ScopeItem { book_id: book.id, from: 1, to: book.chapters }),
            },
            KeyCode::Char('a') => self.src_scope.items.clear(),
            KeyCode::Char(c @ ('<' | '>' | '-' | '+' | '=' | ',' | '.')) => {
                let idx = match self.scope_item(book.id) {
                    Some(i) => i,
                    None => {
                        self.src_scope.items.push(ScopeItem { book_id: book.id, from: 1, to: book.chapters });
                        self.src_scope.items.len() - 1
                    }
                };
                let it = &mut self.src_scope.items[idx];
                match c {
                    '<' | ',' => it.from = (it.from - 1).max(1),
                    '>' | '.' => it.from = (it.from + 1).min(it.to),
                    '-' => it.to = (it.to - 1).max(it.from),
                    _ => it.to = (it.to + 1).min(book.chapters),
                }
            }
            KeyCode::Enter | KeyCode::Char('s') => {
                self.src_scope.items.sort_by_key(|i| i.book_id);
                let _ = self.store.set_scope(&self.src_scope);
                let msg = format!("Sources: {} ({} sentences).", self.store.scope_label(&self.src_scope), self.store.count_scope(&self.src_scope));
                self.go_home();
                self.status = msg;
            }
            _ => {}
        }
    }

    // ---------- skills ----------

    pub fn refresh_skills(&mut self) {
        let counts = self.store.skill_counts(&self.store.scope());
        let states = self.store.skill_states();
        self.skill_rows = SKILLS
            .iter()
            .map(|s| SkillRow { skill: s, status: learner::status_now(states.get(s.id)), count: counts.get(s.id).copied().unwrap_or(0) })
            .collect();
    }

    /// Rows offered on the drill screen: confusable pairs first, then single skills.
    pub fn drill_rows(&self) -> Vec<DrillRow<'_>> {
        let count = |id: &str| self.skill_rows.iter().find(|r| r.skill.id == id).map(|r| r.count).unwrap_or(0);
        let mut rows: Vec<DrillRow> = CONTRASTS.iter().map(|c| DrillRow::Contrast(c, count(c.a).min(count(c.b)))).collect();
        rows.extend(self.skill_rows.iter().filter(|r| r.skill.tagged).map(DrillRow::Skill));
        rows
    }

    fn key_skills(&mut self, k: KeyEvent) {
        if self.busy.is_some() {
            return;
        }
        enum Pick {
            Contrast(&'static Contrast),
            Skill(&'static skills::Skill),
        }
        let rows = self.drill_rows();
        let n = rows.len();
        let current = rows.get(self.skill_idx).map(|r| match r {
            DrillRow::Contrast(c, _) => Pick::Contrast(c),
            DrillRow::Skill(r) => Pick::Skill(r.skill),
        });
        drop(rows);
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.skill_idx = self.skill_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.skill_idx = (self.skill_idx + 1).min(n.saturating_sub(1)),
            KeyCode::Esc => self.go_home(),
            KeyCode::Char('/') => {
                self.prompt.clear();
                self.screen = Screen::Prompt(PromptKind::WordDrill);
            }
            KeyCode::Char('t') => {
                if self.ai.is_none() {
                    self.status = "Describing a focus in your own words needs an API key. Use f and x to set focus by hand.".into();
                } else {
                    self.prompt.clear();
                    self.screen = Screen::Prompt(PromptKind::FocusText);
                }
            }
            KeyCode::Char('c') => {
                let _ = self.store.set_focus(&[]);
                let _ = self.store.set_avoid(&[]);
                self.status = "Focus and avoid lists cleared.".into();
            }
            KeyCode::Char(c @ ('f' | 'x')) => {
                if let Some(Pick::Skill(skill)) = current {
                    let id = skill.id.to_string();
                    let mut focus = self.store.focus();
                    let mut avoid = self.store.avoid();
                    let (on, off) = if c == 'f' { (&mut focus, &mut avoid) } else { (&mut avoid, &mut focus) };
                    if let Some(p) = on.iter().position(|s| *s == id) {
                        on.remove(p);
                    } else {
                        on.push(id.clone());
                        off.retain(|s| *s != id);
                    }
                    let _ = self.store.set_focus(&focus);
                    let _ = self.store.set_avoid(&avoid);
                }
            }
            KeyCode::Enter => match current {
                Some(Pick::Contrast(c)) => self.start_contrast(c),
                Some(Pick::Skill(skill)) => self.start_skill_drill(skill),
                None => {}
            },
            _ => {}
        }
    }

    // ---------- starting sessions ----------

    fn start_adaptive(&mut self) {
        let n = self.cfg.session_length;
        self.start_session(Mode::Adaptive, "Practice".into(), VecDeque::new(), n, None);
    }

    fn request_compose(&mut self, topic: String) {
        let Some(ai) = self.ai.clone() else { return };
        let ability = self.ability();
        let focus = self.store.focus();
        let avoid = self.store.avoid();
        let vocab = self.store.top_lemmas((150.0 + ability * 22.0) as i64);
        self.busy = Some("Composing sentences".into());
        self.screen = Screen::Home;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let res = ai.compose(&topic, ability, &focus, &avoid, &vocab, 5).map_err(|e| e.to_string());
            let _ = tx.send(Job::Composed(topic, res));
        });
    }

    fn start_composed(&mut self, topic: &str, list: Vec<Composed>) {
        let ability = self.ability();
        let mut q = VecDeque::new();
        for c in &list {
            let known: Vec<String> = c.skills.iter().filter(|s| skills::skill(s).is_some()).cloned().collect();
            if let Ok(id) = self.store.save_generated(topic, &c.latin, &c.translation, &c.note, &known, &c.words(), ability) {
                q.push_back((Source::Generated, id));
            }
        }
        if q.is_empty() {
            self.status = "The composed sentences could not be saved.".into();
            return;
        }
        let n = q.len();
        self.start_session(Mode::Compose, "Composed practice (not Scripture)".into(), q, n, None);
    }

    pub fn start_session(&mut self, mode: Mode, label: String, queue: VecDeque<(Source, i64)>, target: usize, card: Option<Card>) {
        let has_card = card.is_some();
        self.session = Some(Session {
            mode,
            label,
            queue,
            target,
            done: 0,
            ex: None,
            phase: Phase::Card,
            input: Input::default(),
            on_passage: false,
            cursor: 0,
            glossed: BTreeSet::new(),
            parsed: BTreeSet::new(),
            retry: false,
            gave_up: false,
            grade: None,
            self_score: None,
            applied: None,
            answer: String::new(),
            qa: Vec::new(),
            probe: None,
            scores: Vec::new(),
            start_ability: self.ability(),
            seen: Vec::new(),
            card,
            seq: 0,
            show_words: false,
            scroll: 0,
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
            next: None,
            offer: None,
        });
        self.screen = Screen::Session;
        if !has_card {
            self.next_exercise();
        }
    }

    fn next_exercise(&mut self) {
        let Some(s) = self.session.as_mut() else { return };
        if s.done >= s.target {
            self.enter_summary();
            return;
        }
        let next = if s.mode == Mode::Adaptive {
            select::pick_adaptive(&self.store, &s.seen).map(|id| (Source::Vulgate, id))
        } else {
            s.queue.pop_front()
        };
        let Some((source, id)) = next else {
            self.enter_summary();
            return;
        };
        match self.store.load(source, id) {
            Ok(ex) => {
                if source == Source::Vulgate {
                    s.seen.push(id);
                }
                let lemmas: Vec<String> = ex.words.iter().map(|w| w.lemma.clone()).collect();
                s.new_words = if source == Source::Vulgate { select::unknown_words(&self.store, &lemmas) } else { Vec::new() };
                let spot = s.contrast.map(|c| {
                    let has_a = ex.skills.iter().any(|k| k == c.a);
                    let (a, b) = (skills::skill_name_static(c.a), skills::skill_name_static(c.b));
                    Probe {
                        word: 0,
                        question: "Before you translate: which of these is in this sentence?".into(),
                        options: vec![a, b],
                        correct: if has_a { 0 } else { 1 },
                        skill: if has_a { c.a } else { c.b },
                        chosen: None,
                    }
                });
                s.ex = Some(ex);
                s.reset_for_exercise(false);
                if let Some(p) = spot {
                    s.probe = Some(p);
                    s.phase = Phase::Spot;
                }
            }
            Err(e) => {
                s.error = Some(e.to_string());
                self.enter_summary();
            }
        }
    }

    /// Close the session with what happened and what the plan suggests next.
    fn enter_summary(&mut self) {
        let plan = self.build_plan();
        let offer = learner::recommend(&self.store);
        if let Some(s) = self.session.as_mut() {
            s.next = plan.into_iter().find(|st| !st.done);
            s.offer = offer;
            s.phase = Phase::Summary;
            s.scroll = 0;
        }
    }

    // ---------- session keys ----------

    fn key_session(&mut self, k: KeyEvent) {
        let Some(phase) = self.session.as_ref().map(|s| s.phase) else {
            self.screen = Screen::Home;
            return;
        };
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::PageDown => {
                if let Some(s) = self.session.as_mut() {
                    s.scroll = s.scroll.saturating_add(4);
                }
                return;
            }
            KeyCode::PageUp => {
                if let Some(s) = self.session.as_mut() {
                    s.scroll = s.scroll.saturating_sub(4);
                }
                return;
            }
            _ => {}
        }
        match phase {
            Phase::Spot => {
                if let KeyCode::Char(c @ ('1' | '2')) = k.code {
                    self.answer_spot(c.to_digit(10).unwrap() as usize - 1);
                } else if k.code == KeyCode::Esc {
                    self.finish_early();
                }
            }
            Phase::Fix => match k.code {
                KeyCode::Esc => {
                    // Skip the remaining corrections.
                    if let Some(s) = self.session.as_mut() {
                        s.fixes_done = true;
                    }
                    self.advance();
                }
                KeyCode::Enter => self.submit_fix(),
                _ => {
                    self.session.as_mut().unwrap().input.handle(k);
                }
            },
            Phase::FixDone => {
                if matches!(k.code, KeyCode::Enter | KeyCode::Char(' ') | KeyCode::Char('n') | KeyCode::Esc) {
                    let more = {
                        let s = self.session.as_mut().unwrap();
                        s.fix_idx += 1;
                        s.input.clear();
                        s.fix_idx < s.fixes.len()
                    };
                    if more {
                        self.session.as_mut().unwrap().phase = Phase::Fix;
                    } else {
                        self.session.as_mut().unwrap().fixes_done = true;
                        self.advance();
                    }
                }
            }
            Phase::Card => match k.code {
                KeyCode::Esc => self.end_session(),
                KeyCode::Enter | KeyCode::Char(' ') => self.next_exercise(),
                _ => {}
            },
            Phase::Answering => {
                let on_passage = self.session.as_ref().map(|s| s.on_passage).unwrap_or(false);
                match k.code {
                    KeyCode::Esc if on_passage => self.session.as_mut().unwrap().on_passage = false,
                    KeyCode::Esc => self.finish_early(),
                    KeyCode::Tab | KeyCode::BackTab => {
                        let s = self.session.as_mut().unwrap();
                        s.on_passage = !s.on_passage;
                    }
                    KeyCode::Char('r') if ctrl => self.give_up(),
                    KeyCode::Char('s') if ctrl => {
                        // Skip without recording anything.
                        self.next_exercise();
                    }
                    _ if on_passage => self.key_passage(k),
                    KeyCode::Enter => self.submit(),
                    _ => {
                        self.session.as_mut().unwrap().input.handle(k);
                    }
                }
            }
            Phase::Grading | Phase::AskWaiting => {
                if k.code == KeyCode::Esc {
                    // Abandon the pending request; a late reply is ignored through the sequence number.
                    let s = self.session.as_mut().unwrap();
                    s.seq += 1;
                    s.phase = if phase == Phase::Grading { Phase::Answering } else { Phase::Feedback };
                }
            }
            Phase::SelfGrade => {
                if let KeyCode::Char(c @ '1'..='4') = k.code {
                    self.self_grade(c.to_digit(10).unwrap() as usize);
                } else if k.code == KeyCode::Esc {
                    self.session.as_mut().unwrap().phase = Phase::Answering;
                }
            }
            Phase::Feedback => match k.code {
                KeyCode::Enter | KeyCode::Char('n') | KeyCode::Char(' ') => self.after_feedback(),
                KeyCode::Char('t') => {
                    let s = self.session.as_mut().unwrap();
                    s.fixes_done = true;
                    s.reset_for_exercise(true);
                }
                KeyCode::Char('w') => {
                    let s = self.session.as_mut().unwrap();
                    s.show_words = !s.show_words;
                }
                KeyCode::Char('a') => {
                    if self.ai.is_some() {
                        let s = self.session.as_mut().unwrap();
                        s.input.clear();
                        s.phase = Phase::Asking;
                    } else {
                        self.status = "Asking a question needs an API key.".into();
                    }
                }
                KeyCode::Esc => self.finish_early(),
                _ => {}
            },
            Phase::Asking => match k.code {
                KeyCode::Esc => self.session.as_mut().unwrap().phase = Phase::Feedback,
                KeyCode::Enter => self.ask(),
                _ => {
                    self.session.as_mut().unwrap().input.handle(k);
                }
            },
            Phase::Probe => {
                if let KeyCode::Char(c) = k.code {
                    if let Some(d) = c.to_digit(10) {
                        self.answer_probe(d as usize);
                    }
                } else if k.code == KeyCode::Esc {
                    self.next_exercise();
                }
            }
            Phase::ProbeDone => {
                if matches!(k.code, KeyCode::Enter | KeyCode::Char('n') | KeyCode::Char(' ') | KeyCode::Esc) {
                    self.next_exercise();
                }
            }
            Phase::Summary => match k.code {
                KeyCode::Char('d') => {
                    if let Some(rec) = self.session.as_ref().and_then(|s| s.offer.clone()) {
                        self.session = None;
                        self.start_recommended(&rec);
                        if self.session.is_none() {
                            self.go_home();
                        }
                    }
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    // Carry straight on with the next step of today's plan.
                    match self.session.as_ref().and_then(|s| s.next.clone()) {
                        Some(step) => {
                            self.session = None;
                            self.run_step(step);
                            if self.session.is_none() && self.passage.is_none() && self.screen != Screen::Sources {
                                self.go_home();
                            }
                        }
                        None => self.end_session(),
                    }
                }
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('m') => self.end_session(),
                _ => {}
            },
        }
    }

    fn key_passage(&mut self, k: KeyEvent) {
        let ai = self.ai.clone();
        let tx = self.tx.clone();
        let Some(s) = self.session.as_mut() else { return };
        let Some(ex) = s.ex.as_ref() else { return };
        let n = ex.words.len();
        match k.code {
            KeyCode::Left | KeyCode::Char('h') => s.cursor = s.cursor.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => s.cursor = (s.cursor + 1).min(n.saturating_sub(1)),
            KeyCode::Enter | KeyCode::Char('g') | KeyCode::Char('?') => {
                s.glossed.insert(s.cursor);
                let w = &ex.words[s.cursor];
                if w.gloss.is_empty() {
                    if let Some(ai) = ai {
                        let (lemma, parse) = (w.lemma.clone(), w.parse.clone());
                        std::thread::spawn(move || {
                            let res = ai.gloss(&lemma, &parse).map_err(|e| e.to_string());
                            let _ = tx.send(Job::Gloss(lemma, res));
                        });
                    }
                }
            }
            KeyCode::Char('p') | KeyCode::Char('!') => {
                s.glossed.insert(s.cursor);
                s.parsed.insert(s.cursor);
            }
            KeyCode::Char('i') => s.on_passage = false,
            _ => {}
        }
    }

    fn hint_lemmas(s: &Session) -> Vec<String> {
        let Some(ex) = s.ex.as_ref() else { return Vec::new() };
        let mut out: Vec<String> = Vec::new();
        for &i in &s.glossed {
            if let Some(w) = ex.words.get(i) {
                if !out.contains(&w.lemma) {
                    out.push(w.lemma.clone());
                }
            }
        }
        out
    }

    fn submit(&mut self) {
        let ai = self.ai.clone();
        let tx = self.tx.clone();
        let Some(s) = self.session.as_mut() else { return };
        let answer = s.input.text.trim().to_string();
        if answer.is_empty() {
            return;
        }
        s.answer = answer.clone();
        s.scroll = 0;
        s.on_passage = false;
        match (ai, s.ex.clone()) {
            (Some(ai), Some(ex)) => {
                s.seq += 1;
                s.phase = Phase::Grading;
                let seq = s.seq;
                let hints = Self::hint_lemmas(s);
                std::thread::spawn(move || {
                    let res = ai.grade(&ex, &answer, &hints).map_err(|e| e.to_string());
                    let _ = tx.send(Job::Graded(seq, res));
                });
            }
            _ => s.phase = Phase::SelfGrade,
        }
    }

    fn on_graded(&mut self, seq: u64, res: Result<Grade, String>) {
        let Some(s) = self.session.as_mut() else { return };
        if s.seq != seq || s.phase != Phase::Grading {
            return;
        }
        match res {
            Err(e) => {
                // Fall back to self-grading so the attempt is not lost.
                s.error = Some(format!("{e} You can grade this one yourself."));
                s.phase = Phase::SelfGrade;
            }
            Ok(g) => {
                let Some(ex) = s.ex.clone() else { return };
                let hints = Self::hint_lemmas(s);
                let penalty = (0.05 * hints.len() as f64).min(0.25);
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
                for l in &g.missed_lemmas {
                    if ex.words.iter().any(|w| &w.lemma == l) && !missed.contains(l) {
                        missed.push(l.clone());
                    }
                }
                let out = Outcome {
                    score,
                    counted: !s.retry && ex.source == Source::Vulgate,
                    skills: skills_out,
                    missed,
                    hints: hints.len(),
                    evidence: 1.0,
                    tag: s.tag.clone(),
                };
                let detail = serde_json::to_string(&g).unwrap_or_default();
                s.grade = Some(g);
                self.finish_attempt(out, &detail);
            }
        }
    }

    fn self_grade(&mut self, rating: usize) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(ex) = s.ex.clone() else { return };
        let score = [0.1, 0.45, 0.75, 1.0][rating - 1];
        let hints = Self::hint_lemmas(s);
        let adj = (score - (0.05 * hints.len() as f64).min(0.25)).max(0.0);
        // Self-assessment is weaker evidence than a graded answer, so it carries half weight.
        let skills_out = ex.skills.iter().map(|k| (k.clone(), score, 0.5)).collect();
        s.self_score = Some(score);
        s.error = None;
        let out = Outcome {
            score: adj,
            counted: !s.retry && ex.source == Source::Vulgate,
            skills: skills_out,
            missed: hints.clone(),
            hints: hints.len(),
            evidence: 0.5,
            tag: s.tag.clone(),
        };
        self.finish_attempt(out, &format!("{{\"self\":{rating}}}"));
    }

    fn give_up(&mut self) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(ex) = s.ex.clone() else { return };
        s.gave_up = true;
        s.answer = s.input.text.trim().to_string();
        let hints = Self::hint_lemmas(s);
        let skills_out = ex.skills.iter().map(|k| (k.clone(), 0.0, 0.5)).collect();
        let out = Outcome {
            score: 0.0,
            counted: !s.retry && ex.source == Source::Vulgate,
            skills: skills_out,
            missed: hints.clone(),
            hints: hints.len(),
            evidence: 0.0,
            tag: s.tag.clone(),
        };
        self.finish_attempt(out, "{\"gave_up\":true}");
    }

    fn finish_attempt(&mut self, out: Outcome, detail: &str) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(ex) = s.ex.clone() else { return };
        match learner::apply(&self.store, &ex, s.mode.code(), &s.answer, detail, &out) {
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
        if !s.retry {
            s.scores.push(out.score);
            s.done += 1;
            if s.mode == Mode::ReadThrough {
                let _ = self.store.set_bookmark(ex.book_id, ex.id);
                let _ = self.store.set_pref("read_day", &paths::day_start().to_string());
            }
            // Decide what, if anything, should be translated again before moving on.
            s.fixes.clear();
            s.fix_idx = 0;
            s.fixes_done = false;
            let item = |tokens: Vec<usize>, latin: String, expected: String, whole: bool| FixItem { tokens, latin, expected, whole, typed: None, matched: false };
            match &s.grade {
                Some(g) if g.score < 80 => {
                    for e in g.errors.iter().filter(|e| !e.latin.trim().is_empty() && !e.should_be.trim().is_empty()).take(2) {
                        let tokens = e.token_indices.iter().filter(|i| **i >= 0 && (**i as usize) < ex.words.len()).map(|i| *i as usize).collect();
                        s.fixes.push(item(tokens, e.latin.clone(), e.should_be.clone(), false));
                    }
                    if s.fixes.is_empty() && g.score < 60 && !g.good_translation.is_empty() {
                        s.fixes.push(item(Vec::new(), ex.text.clone(), g.good_translation.clone(), true));
                    }
                }
                None if out.score <= 0.45 && !ex.reference.is_empty() => {
                    s.fixes.push(item(Vec::new(), ex.text.clone(), ex.reference.clone(), true));
                }
                _ => {}
            }
        }
        s.show_words = s.gave_up || s.grade.is_none();
        s.scroll = 0;
        s.phase = Phase::Feedback;
    }

    fn submit_fix(&mut self) {
        let Some(s) = self.session.as_mut() else { return };
        let typed = s.input.text.trim().to_string();
        if typed.is_empty() {
            return;
        }
        if let Some(f) = s.fixes.get_mut(s.fix_idx) {
            f.matched = close_enough(&typed, &f.expected);
            f.typed = Some(typed);
        }
        s.scroll = 0;
        s.phase = Phase::FixDone;
    }

    fn answer_spot(&mut self, choice: usize) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(p) = s.probe.take() else { return };
        let right = choice == p.correct;
        s.probes_asked += 1;
        if right {
            s.probes_right += 1;
        }
        let _ = learner::record_probe(&self.store, p.skill, right);
        let name = p.options[p.correct];
        s.note = Some((right, if right { format!("Right: {name}.") } else { format!("Not this time: this one has {name}.") }));
        s.phase = Phase::Answering;
    }

    fn ask(&mut self) {
        let Some(ai) = self.ai.clone() else { return };
        let tx = self.tx.clone();
        let Some(s) = self.session.as_mut() else { return };
        let q = s.input.text.trim().to_string();
        let Some(ex) = s.ex.clone() else { return };
        if q.is_empty() {
            s.phase = Phase::Feedback;
            return;
        }
        s.qa.push((q.clone(), String::new()));
        s.seq += 1;
        s.phase = Phase::AskWaiting;
        let (seq, answer) = (s.seq, s.answer.clone());
        std::thread::spawn(move || {
            let res = ai.ask(&ex, &answer, &q).map_err(|e| e.to_string());
            let _ = tx.send(Job::Answer(seq, res));
        });
    }

    fn after_feedback(&mut self) {
        let Some(s) = self.session.as_mut() else { return };
        if !s.retry && !s.fixes_done && !s.fixes.is_empty() {
            s.fix_idx = 0;
            s.input.clear();
            s.scroll = 0;
            s.phase = Phase::Fix;
            return;
        }
        self.advance();
    }

    /// After feedback and any corrections: sometimes a quick check, then the next sentence.
    fn advance(&mut self) {
        let rate = self.probe_rate;
        let states = self.store.skill_states();
        let focus = self.store.focus();
        let Some(s) = self.session.as_mut() else { return };
        let good = s.scores.last().copied().unwrap_or(0.0) >= 0.7 && !s.retry && !s.gave_up;
        if good && s.contrast.is_none() && rand::thread_rng().gen::<f64>() < rate {
            if let Some(p) = s.ex.as_ref().and_then(|ex| build_probe(ex, &states, &focus)) {
                s.cursor = p.word;
                s.probe = Some(p);
                s.phase = Phase::Probe;
                s.scroll = 0;
                return;
            }
        }
        self.next_exercise();
    }

    fn answer_probe(&mut self, digit: usize) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(p) = s.probe.as_mut() else { return };
        if digit == 0 || digit > p.options.len() {
            return;
        }
        p.chosen = Some(digit - 1);
        let right = digit - 1 == p.correct;
        s.probes_asked += 1;
        if right {
            s.probes_right += 1;
        }
        let _ = learner::record_probe(&self.store, p.skill, right);
        s.phase = Phase::ProbeDone;
    }

    fn finish_early(&mut self) {
        let done = self.session.as_ref().map(|s| s.done).unwrap_or(0);
        if done == 0 {
            self.end_session();
        } else {
            self.enter_summary();
        }
    }

    fn end_session(&mut self) {
        self.go_home();
    }

    // ---------- passage reading ----------

    pub fn start_passage(&mut self, book_id: i64) {
        let ids = select::read_through(&self.store, book_id, self.cfg.passage_length);
        let name = self.books.iter().find(|b| b.id == book_id).map(|b| b.name.clone()).unwrap_or_default();
        let sents: Vec<Exercise> = ids.iter().filter_map(|id| self.store.load(Source::Vulgate, *id).ok()).collect();
        if sents.is_empty() {
            self.status = format!("You have reached the end of {name}. Open Read a book and press x to start it again.");
            return;
        }
        let first = sents.first().map(|e| e.citation.clone()).unwrap_or_default();
        self.pseq += 1;
        let seq = self.pseq;
        let questions = if self.ai.is_some() { None } else { Some(Err("offline".to_string())) };
        if let Some(ai) = self.ai.clone() {
            let (tx, copy) = (self.tx.clone(), sents.clone());
            let n = ((copy.len() + 1) / 2).clamp(2, 4).min(copy.len());
            std::thread::spawn(move || {
                let _ = tx.send(Job::Questions(seq, ai.passage_questions(&copy, n).map_err(|e| e.to_string())));
            });
        }
        self.passage = Some(Passage {
            book_id,
            title: format!("{name}, from {first}"),
            sents,
            phase: PPhase::Reading,
            cursor: 0,
            on_text: true,
            glossed: BTreeSet::new(),
            parsed: BTreeSet::new(),
            questions,
            waiting: false,
            q_idx: 0,
            answers: Vec::new(),
            input: Input::default(),
            results: Vec::new(),
            seq,
            scroll: 0,
        });
        self.session = None;
        self.screen = Screen::Passage;
    }

    /// Leave the reading stage: on to questions, or to marking by hand when there are none.
    fn passage_proceed(&mut self) {
        let Some(p) = self.passage.as_mut() else { return };
        match &p.questions {
            None => p.waiting = true,
            Some(Ok(_)) => {
                p.phase = PPhase::Questions;
                p.on_text = false;
                p.q_idx = 0;
                p.answers.clear();
                p.input.clear();
            }
            Some(Err(e)) => {
                if e != "offline" {
                    self.status = format!("{e} Mark the sentences you did not follow yourself.");
                }
                p.phase = PPhase::Mark;
                p.on_text = false;
                p.input.clear();
            }
        }
    }

    fn passage_lookup(&mut self, parse: bool) {
        let ai = self.ai.clone();
        let tx = self.tx.clone();
        let Some(p) = self.passage.as_mut() else { return };
        let Some((si, wi)) = p.locate(p.cursor) else { return };
        let first = p.glossed.insert(p.cursor);
        if parse {
            p.parsed.insert(p.cursor);
        }
        let w = p.sents[si].words[wi].clone();
        if first {
            let _ = learner::lapse_lemma(&self.store, &w.lemma);
        }
        if w.gloss.is_empty() {
            if let Some(ai) = ai {
                std::thread::spawn(move || {
                    let res = ai.gloss(&w.lemma, &w.parse).map_err(|e| e.to_string());
                    let _ = tx.send(Job::Gloss(w.lemma, res));
                });
            }
        }
    }

    fn key_passage_screen(&mut self, k: KeyEvent) {
        let Some(p) = self.passage.as_mut() else {
            self.go_home();
            return;
        };
        match k.code {
            KeyCode::PageDown => {
                p.scroll = p.scroll.saturating_add(4);
                return;
            }
            KeyCode::PageUp => {
                p.scroll = p.scroll.saturating_sub(4);
                return;
            }
            _ => {}
        }
        let total = p.word_count();
        if p.on_text && matches!(p.phase, PPhase::Reading | PPhase::Questions) {
            match k.code {
                KeyCode::Left | KeyCode::Char('h') => p.cursor = p.cursor.saturating_sub(1),
                KeyCode::Right | KeyCode::Char('l') => p.cursor = (p.cursor + 1).min(total.saturating_sub(1)),
                KeyCode::Up | KeyCode::Char('k') => {
                    // Jump to the start of the previous sentence.
                    if let Some((si, _)) = p.locate(p.cursor) {
                        p.cursor = p.offset(si.saturating_sub(1));
                    }
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if let Some((si, _)) = p.locate(p.cursor) {
                        if si + 1 < p.sents.len() {
                            p.cursor = p.offset(si + 1);
                        }
                    }
                }
                KeyCode::Char('g') | KeyCode::Char('?') => self.passage_lookup(false),
                KeyCode::Char('p') | KeyCode::Char('!') => self.passage_lookup(true),
                KeyCode::Tab if p.phase == PPhase::Questions => p.on_text = false,
                KeyCode::Enter if p.phase == PPhase::Reading => self.passage_proceed(),
                KeyCode::Esc if p.phase == PPhase::Questions => p.on_text = false,
                KeyCode::Esc => self.go_home(),
                _ => {}
            }
            return;
        }
        match p.phase {
            PPhase::Reading => {}
            PPhase::Questions => match k.code {
                KeyCode::Esc => self.go_home(),
                KeyCode::Tab => p.on_text = true,
                KeyCode::Enter => {
                    let n = p.questions().len();
                    p.answers.push(p.input.text.trim().to_string());
                    p.input.clear();
                    p.q_idx += 1;
                    if p.q_idx >= n {
                        self.passage_check();
                    }
                }
                _ => {
                    p.input.handle(k);
                }
            },
            PPhase::Checking => {
                if k.code == KeyCode::Esc {
                    self.go_home();
                }
            }
            PPhase::Results => {
                if matches!(k.code, KeyCode::Enter | KeyCode::Char(' ')) {
                    let stumbles: Vec<usize> = {
                        let mut v: Vec<usize> = p
                            .questions()
                            .iter()
                            .zip(&p.results)
                            .filter(|(_, r)| r.result != "correct")
                            .map(|(q, _)| q.sentence as usize - 1)
                            .collect();
                        v.sort();
                        v.dedup();
                        v
                    };
                    self.finish_passage(stumbles);
                } else if k.code == KeyCode::Esc {
                    self.go_home();
                }
            }
            PPhase::Mark => match k.code {
                KeyCode::Esc => self.go_home(),
                KeyCode::Enter => {
                    let n = p.sents.len();
                    let mut v: Vec<usize> = p
                        .input
                        .text
                        .split(|c: char| !c.is_ascii_digit())
                        .filter_map(|t| t.parse::<usize>().ok())
                        .filter(|i| *i >= 1 && *i <= n)
                        .map(|i| i - 1)
                        .collect();
                    v.sort();
                    v.dedup();
                    self.finish_passage(v);
                }
                _ => {
                    p.input.handle(k);
                }
            },
        }
    }

    fn passage_check(&mut self) {
        let Some(ai) = self.ai.clone() else { return };
        let tx = self.tx.clone();
        let Some(p) = self.passage.as_mut() else { return };
        p.phase = PPhase::Checking;
        self.pseq += 1;
        p.seq = self.pseq;
        let (seq, sents, qs, answers) = (p.seq, p.sents.clone(), p.questions().to_vec(), p.answers.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Job::Checked(seq, ai.check_answers(&sents, &qs, &answers).map_err(|e| e.to_string())));
        });
    }

    /// Record what the passage showed, move the bookmark, and hand any sentences that were
    /// not followed to an ordinary translation session.
    fn finish_passage(&mut self, stumbles: Vec<usize>) {
        let Some(p) = self.passage.take() else { return };
        let looked_up: Vec<String> = p.glossed.iter().filter_map(|pos| p.locate(*pos)).map(|(si, wi)| p.sents[si].words[wi].lemma.clone()).collect();
        let credit_words = |ex: &Exercise, amount: f64| {
            let mut seen: Vec<&str> = Vec::new();
            for w in &ex.words {
                if !looked_up.contains(&w.lemma) && !seen.contains(&w.lemma.as_str()) {
                    seen.push(&w.lemma);
                    let _ = learner::credit_lemma(&self.store, &w.lemma, amount);
                }
            }
        };
        if p.results.is_empty() {
            // Self-marked: weak evidence, words only.
            for (i, ex) in p.sents.iter().enumerate() {
                if !stumbles.contains(&i) {
                    credit_words(ex, 0.25);
                }
            }
        } else {
            for (q, r) in p.questions().iter().zip(&p.results) {
                let ex = &p.sents[q.sentence as usize - 1];
                if r.result == "correct" {
                    credit_words(ex, 0.5);
                    for k in &ex.skills {
                        let _ = learner::record_skill(&self.store, k, 1.0, 0.3);
                    }
                }
            }
        }
        if let Some(last) = p.sents.last() {
            let _ = self.store.set_bookmark(p.book_id, last.id);
        }
        let _ = self.store.set_pref("read_day", &paths::day_start().to_string());
        let n = p.sents.len();
        if stumbles.is_empty() {
            self.go_home();
            self.status = format!("Passage read: you followed all {n} sentences. Your place is kept.");
        } else {
            let q: VecDeque<(Source, i64)> = stumbles.iter().map(|i| (Source::Vulgate, p.sents[*i].id)).collect();
            let k = q.len();
            self.start_session(Mode::Passage, format!("From the passage: {k} to translate"), q, k, None);
        }
    }
}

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

impl Session {
    fn reset_for_exercise(&mut self, retry: bool) {
        self.input.clear();
        self.on_passage = false;
        self.cursor = 0;
        if !retry {
            self.glossed.clear();
            self.parsed.clear();
        }
        if !retry {
            self.note = None;
        }
        self.retry = retry;
        self.gave_up = false;
        self.grade = None;
        self.self_score = None;
        self.applied = None;
        self.qa.clear();
        self.probe = None;
        self.show_words = false;
        self.scroll = 0;
        self.error = None;
        self.seq += 1;
        self.phase = Phase::Answering;
    }

    pub fn average(&self) -> f64 {
        if self.scores.is_empty() {
            0.0
        } else {
            self.scores.iter().sum::<f64>() / self.scores.len() as f64
        }
    }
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
    let (question, options): (String, Vec<&'static str>) = match kind {
        0 => (format!("In this sentence, what case is \"{form}\"?"), CASES.iter().map(|c| c.0).collect()),
        1 => (format!("What tense is \"{form}\"?"), TENSES.iter().map(|c| c.0).collect()),
        _ => (format!("What form of the verb is \"{form}\"?"), MOODS.iter().map(|c| c.0).collect()),
    };
    Some(Probe { word, question, options, correct, skill, chosen: None })
}
