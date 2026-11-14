//! Application state and behaviour. Rendering lives in `ui.rs`.

use crate::ai::{Ai, Composed, FocusPlan, Grade};
use crate::config::Config;
use crate::learner::{self, Applied, Outcome, Status};
use crate::select;
use crate::skills::{self, SKILLS};
use crate::store::{Book, Exercise, Scope, ScopeItem, Source, Store};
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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Placement,
    Home,
    Session,
    Sources,
    Skills,
    Stats,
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
    Review,
    Compose,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Card,
    Answering,
    Grading,
    SelfGrade,
    Feedback,
    Asking,
    AskWaiting,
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
    pub skill: &'static skills::Skill,
    pub example: Option<Exercise>,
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
}

pub struct SkillRow {
    pub skill: &'static skills::Skill,
    pub status: Status,
    pub count: i64,
}

pub const HOME_ITEMS: &[(&str, &str)] = &[
    ("Practise", "Sentences chosen for your level, weak points and focus"),
    ("Read through a book", "Consecutive sentences in order, with a bookmark"),
    ("Drill a skill or word", "Only sentences containing one construction, form or word"),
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
        App {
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
            quit: false,
            probe_rate: 0.4,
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
                        self.status = e;
                        self.screen = Screen::Home;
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
                    self.screen = Screen::Home;
                }
            }
            Screen::Prompt(kind) => self.key_prompt(kind, k),
        }
    }

    fn key_placement(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.place_idx = self.place_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.place_idx = (self.place_idx + 1).min(PLACEMENTS.len() - 1),
            KeyCode::Enter => {
                let _ = self.store.set_ability(PLACEMENTS[self.place_idx].2);
                self.screen = Screen::Home;
                self.status = "Your level will adjust as you work.".into();
            }
            _ => {}
        }
    }

    fn key_home(&mut self, k: KeyEvent) {
        if self.busy.is_some() {
            return;
        }
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.home_idx = self.home_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.home_idx = (self.home_idx + 1).min(HOME_ITEMS.len() - 1),
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Char(c) if c.is_ascii_digit() => {
                let n = c.to_digit(10).unwrap() as usize;
                if (1..=HOME_ITEMS.len()).contains(&n) {
                    self.home_idx = n - 1;
                    self.home_select();
                }
            }
            KeyCode::Enter => self.home_select(),
            _ => {}
        }
    }

    fn home_select(&mut self) {
        self.status.clear();
        match self.home_idx {
            0 => self.start_adaptive(),
            1 => {
                self.src_pick_book = true;
                self.src_scope = self.store.scope();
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
            4 => {
                let due = select::reviews(&self.store, self.cfg.session_length);
                if due.is_empty() {
                    self.status = "Nothing is due for review.".into();
                } else {
                    let n = due.len();
                    self.start_session(Mode::Review, "Review".into(), due.into(), n, None);
                }
            }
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
                self.screen = if kind == PromptKind::ComposeTopic { Screen::Home } else { Screen::Skills };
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
            KeyCode::Esc => self.screen = Screen::Home,
            KeyCode::Enter if self.src_pick_book => {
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
                self.status = format!("Sources: {} ({} sentences).", self.store.scope_label(&self.src_scope), self.store.count_scope(&self.src_scope));
                self.screen = Screen::Home;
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
            .map(|s| {
                let (ok, bad) = states.get(s.id).copied().unwrap_or((0.0, 0.0));
                SkillRow { skill: s, status: learner::status(ok, bad), count: counts.get(s.id).copied().unwrap_or(0) }
            })
            .collect();
    }

    /// Rows offered on the drill screen (skills that are tagged in the corpus).
    pub fn drill_rows(&self) -> Vec<&SkillRow> {
        self.skill_rows.iter().filter(|r| r.skill.tagged).collect()
    }

    fn key_skills(&mut self, k: KeyEvent) {
        if self.busy.is_some() {
            return;
        }
        let rows = self.drill_rows();
        let n = rows.len();
        let current = rows.get(self.skill_idx).map(|r| (r.skill, r.count));
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.skill_idx = self.skill_idx.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.skill_idx = (self.skill_idx + 1).min(n.saturating_sub(1)),
            KeyCode::Esc => self.screen = Screen::Home,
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
                if let Some((skill, _)) = current {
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
            KeyCode::Enter => {
                if let Some((skill, count)) = current {
                    if count == 0 {
                        self.status = format!("No sentences with {} in the current sources. Widen them under Sources.", skill.name);
                        return;
                    }
                    let ids = select::drill_skill(&self.store, skill.id, self.cfg.session_length);
                    let n = ids.len();
                    if n < self.cfg.session_length {
                        self.status = format!("Only {n} sentences with {} in the current sources.", skill.name);
                    }
                    let example = select::example_for(&self.store, skill.id).and_then(|id| self.store.load(Source::Vulgate, id).ok());
                    let q = ids.into_iter().map(|i| (Source::Vulgate, i)).collect();
                    self.start_session(Mode::Drill, format!("Drill: {}", skill.name), q, n, Some(Card { skill, example }));
                }
            }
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
        });
        self.screen = Screen::Session;
        if !has_card {
            self.next_exercise();
        }
    }

    fn next_exercise(&mut self) {
        let Some(s) = self.session.as_mut() else { return };
        if s.done >= s.target {
            s.phase = Phase::Summary;
            return;
        }
        let next = if s.mode == Mode::Adaptive {
            select::pick_adaptive(&self.store, &s.seen).map(|id| (Source::Vulgate, id))
        } else {
            s.queue.pop_front()
        };
        let Some((source, id)) = next else {
            s.phase = Phase::Summary;
            return;
        };
        match self.store.load(source, id) {
            Ok(ex) => {
                if source == Source::Vulgate {
                    s.seen.push(id);
                }
                s.ex = Some(ex);
                s.reset_for_exercise(false);
            }
            Err(e) => {
                s.error = Some(e.to_string());
                s.phase = Phase::Summary;
            }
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
            Phase::Summary => {
                if matches!(k.code, KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char(' ')) {
                    self.end_session();
                }
            }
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
                let out = Outcome { score, counted: !s.retry && ex.source == Source::Vulgate, skills: skills_out, missed, hints: hints.len() };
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
        let out = Outcome { score: adj, counted: !s.retry && ex.source == Source::Vulgate, skills: skills_out, missed: hints.clone(), hints: hints.len() };
        self.finish_attempt(out, &format!("{{\"self\":{rating}}}"));
    }

    fn give_up(&mut self) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(ex) = s.ex.clone() else { return };
        s.gave_up = true;
        s.answer = s.input.text.trim().to_string();
        let hints = Self::hint_lemmas(s);
        let skills_out = ex.skills.iter().map(|k| (k.clone(), 0.0, 0.5)).collect();
        let out = Outcome { score: 0.0, counted: !s.retry && ex.source == Source::Vulgate, skills: skills_out, missed: hints.clone(), hints: hints.len() };
        self.finish_attempt(out, "{\"gave_up\":true}");
    }

    fn finish_attempt(&mut self, out: Outcome, detail: &str) {
        let Some(s) = self.session.as_mut() else { return };
        let Some(ex) = s.ex.clone() else { return };
        let mode = format!("{:?}", s.mode).to_lowercase();
        match learner::apply(&self.store, &ex, &mode, &s.answer, detail, &out) {
            Ok(a) => s.applied = Some(a),
            Err(e) => s.error = Some(format!("Could not save this attempt: {e}")),
        }
        if !s.retry {
            s.scores.push(out.score);
            s.done += 1;
            if s.mode == Mode::ReadThrough {
                let _ = self.store.set_bookmark(ex.book_id, ex.id);
            }
        }
        s.show_words = s.gave_up || s.grade.is_none();
        s.scroll = 0;
        s.phase = Phase::Feedback;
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
        let rate = self.probe_rate;
        let states = self.store.skill_states();
        let focus = self.store.focus();
        let Some(s) = self.session.as_mut() else { return };
        let good = s.scores.last().copied().unwrap_or(0.0) >= 0.7 && !s.retry && !s.gave_up;
        if good && rand::thread_rng().gen::<f64>() < rate {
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
        if let Some(s) = self.session.as_mut() {
            if s.done == 0 {
                self.end_session();
            } else {
                s.phase = Phase::Summary;
            }
        }
    }

    fn end_session(&mut self) {
        self.session = None;
        self.screen = Screen::Home;
        self.refresh_skills();
    }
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
pub fn build_probe(ex: &Exercise, states: &HashMap<String, (f64, f64)>, focus: &[String]) -> Option<Probe> {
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
            let (ok, bad) = states.get(c.3).copied().unwrap_or((0.0, 0.0));
            let mut w = match learner::status(ok, bad) {
                Status::Weak => 4.0,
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
