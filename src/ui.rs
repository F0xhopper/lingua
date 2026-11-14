//! Rendering. Reads `App` state and draws it; holds no state of its own.

use crate::app::{App, DrillRow, Mode, PPhase, Passage, Phase, PromptKind, Screen, Session, HOME_ITEMS, PLACEMENTS};
use crate::learner::{self, Status};
use crate::skills;
use crate::store::{Exercise, Source};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

const ACCENT: Color = Color::Cyan;
const GOOD: Color = Color::Green;
const WARN: Color = Color::Yellow;
const BAD: Color = Color::Red;

fn dim() -> Style {
    Style::default().fg(Color::DarkGray)
}
fn bold() -> Style {
    Style::default().add_modifier(Modifier::BOLD)
}
fn accent() -> Style {
    Style::default().fg(ACCENT)
}

fn status_style(s: Status) -> Style {
    match s {
        Status::Strong => Style::default().fg(GOOD),
        Status::Shaky => Style::default().fg(WARN),
        Status::Rusty => Style::default().fg(Color::Magenta),
        Status::Weak => Style::default().fg(BAD),
        Status::Untested => dim(),
    }
}

fn score_style(score: f64) -> Style {
    if score >= 0.8 {
        Style::default().fg(GOOD)
    } else if score >= 0.6 {
        Style::default().fg(WARN)
    } else {
        Style::default().fg(BAD)
    }
}

fn keys(pairs: &[(&str, &str)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (k, d)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  ", dim()));
        }
        spans.push(Span::styled(k.to_string(), accent().add_modifier(Modifier::BOLD)));
        spans.push(Span::styled(format!(" {d}"), dim()));
    }
    Line::from(spans)
}

fn spinner(tick: u64) -> &'static str {
    ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"][(tick as usize / 1) % 10]
}

fn panel(title: &str) -> Block<'static> {
    Block::default().borders(Borders::ALL).border_style(dim()).title(Span::styled(format!(" {title} "), bold()))
}

/// Keep the selected line visible in a list taller than its area.
fn windowed(lines: Vec<Line<'static>>, selected: usize, height: usize) -> Vec<Line<'static>> {
    if lines.len() <= height || height == 0 {
        return lines;
    }
    let start = selected.saturating_sub(height / 2).min(lines.len() - height);
    lines.into_iter().skip(start).take(height).collect()
}

pub fn draw(f: &mut Frame, app: &App) {
    let [head, body, foot] = Layout::vertical([Constraint::Length(1), Constraint::Min(3), Constraint::Length(2)]).areas(f.area());
    draw_header(f, app, head);
    let footer_keys = match app.screen {
        Screen::Placement => draw_placement(f, app, body),
        Screen::Home => draw_home(f, app, body),
        Screen::Session => draw_session(f, app, body),
        Screen::Sources => draw_sources(f, app, body),
        Screen::Skills => draw_skills(f, app, body),
        Screen::Stats => draw_stats(f, app, body),
        Screen::Passage => draw_passage(f, app, body),
        Screen::Prompt(kind) => draw_prompt(f, app, body, kind),
    };
    let mut status: Line = match (&app.busy, app.session.as_ref().and_then(|s| s.error.clone())) {
        (Some(b), _) => Line::from(Span::styled(format!("{} {b}…", spinner(app.tick)), accent())),
        (None, Some(e)) => Line::from(Span::styled(e, Style::default().fg(WARN))),
        _ => Line::from(Span::styled(app.status.clone(), Style::default().fg(WARN))),
    };
    if status.width() as u16 > foot.width {
        let text: String = status.spans.iter().map(|s| s.content.to_string()).collect::<String>().chars().take(foot.width.saturating_sub(1) as usize).collect();
        status = Line::from(Span::styled(text + "…", Style::default().fg(WARN)));
    }
    f.render_widget(Paragraph::new(vec![status, footer_keys]), foot);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let a = app.ability();
    let mut spans = vec![Span::styled(" interpres ", Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD))];
    if app.store.ability().is_some() {
        spans.push(Span::raw(format!("  Level {:.0} ", a)));
        spans.push(Span::styled(learner::level_label(a), dim()));
    }
    spans.push(Span::styled("  ·  ", dim()));
    spans.push(Span::raw(app.store.scope_label(&app.store.scope())));
    spans.push(Span::styled("  ·  ", dim()));
    match &app.ai {
        Some(ai) => spans.push(Span::styled(format!("graded by {}", ai.model), dim())),
        None => spans.push(Span::styled("offline: self-graded", Style::default().fg(WARN))),
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_placement(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let mut lines = vec![
        Line::from(Span::styled("Where are you starting from?", bold())),
        Line::from(Span::styled("This only sets the first few sentences. Your level moves with every answer.", dim())),
        Line::raw(""),
    ];
    for (i, (name, desc, _)) in PLACEMENTS.iter().enumerate() {
        let sel = i == app.place_idx;
        lines.push(Line::from(vec![
            Span::styled(if sel { " ▸ " } else { "   " }, accent()),
            Span::styled(name.to_string(), if sel { bold().fg(ACCENT) } else { Style::default() }),
            Span::styled(format!("  {desc}"), dim()),
        ]));
    }
    f.render_widget(Paragraph::new(lines).block(panel("Welcome")).wrap(Wrap { trim: false }), area);
    keys(&[("↑↓", "choose"), ("Enter", "begin")])
}

fn draw_home(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let [today, menu, info] = Layout::vertical([
        Constraint::Length(app.plan.len() as u16 + 4),
        Constraint::Length(HOME_ITEMS.len() as u16 + 2),
        Constraint::Min(0),
    ])
    .areas(area);

    // Today's plan: the next thing to do is always highlighted.
    let mut lines = Vec::new();
    let next = app.plan.iter().position(|s| !s.done);
    for (i, step) in app.plan.iter().enumerate() {
        let sel = i == app.home_idx;
        let (mark, mark_style) = if step.done { ("✓", Style::default().fg(GOOD)) } else if Some(i) == next { ("●", accent()) } else { ("○", dim()) };
        let title_style = if step.done { dim() } else if sel { bold().fg(ACCENT) } else { Style::default() };
        lines.push(Line::from(vec![
            Span::styled(if sel { " ▸ " } else { "   " }, accent()),
            Span::styled(format!("{mark} "), mark_style),
            Span::styled(format!("{:<40}", step.title.chars().take(40).collect::<String>()), title_style),
            Span::styled(step.reason.clone(), dim()),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(Span::styled(
        match next {
            Some(_) => "   Press Enter to do the highlighted step. That is all you need to decide.",
            None => "   Today's plan is done. Anything below is extra.",
        },
        if next.is_some() { Style::default() } else { Style::default().fg(GOOD) },
    )));
    f.render_widget(Paragraph::new(lines).block(panel("Today")), today);

    let due = app.store.reviews_due().len();
    let mut lines = Vec::new();
    for (i, (name, desc)) in HOME_ITEMS.iter().enumerate() {
        let sel = app.home_idx == app.plan.len() + i;
        let mut desc = desc.to_string();
        if *name == "Review" {
            desc = format!("{due} due. {desc}");
        }
        lines.push(Line::from(vec![
            Span::styled(if sel { " ▸ " } else { "   " }, accent()),
            Span::styled(format!("{} ", i + 1), dim()),
            Span::styled(format!("{name:<24}"), if sel { bold().fg(ACCENT) } else { Style::default() }),
            Span::styled(desc, dim()),
        ]));
    }
    f.render_widget(Paragraph::new(lines).block(panel("Or choose for yourself")), menu);

    let focus = app.store.focus();
    let avoid = app.store.avoid();
    let names = |v: &[String]| if v.is_empty() { "none".to_string() } else { v.iter().map(|s| skills::skill_name(s).to_string()).collect::<Vec<_>>().join(", ") };
    let scope = app.store.scope();
    let cov = app.store.coverage();
    let info_lines = vec![
        Line::from(vec![Span::styled("Sources     ", dim()), Span::raw(format!("{} ({} sentences)", app.store.scope_label(&scope), app.store.count_scope(&scope)))]),
        Line::from(vec![Span::styled("Focus       ", dim()), Span::raw(names(&focus)), Span::styled("   avoiding ", dim()), Span::raw(names(&avoid))]),
        Line::from(vec![
            Span::styled("Vocabulary  ", dim()),
            Span::raw(format!("{} words taken as known, covering {:.0}% of the text", cov.known, cov.of_text * 100.0)),
        ]),
        Line::from(Span::styled("Latin text and annotation: PROIEL Treebank, Jerome's Vulgate (CC BY-NC-SA). English: Douay-Rheims.", dim())),
    ];
    f.render_widget(Paragraph::new(info_lines).block(panel("Where you are")).wrap(Wrap { trim: false }), info);
    keys(&[("Enter", "start"), ("↑↓", "move"), ("1-8", "jump"), ("q", "quit")])
}

fn draw_prompt(f: &mut Frame, app: &App, area: Rect, kind: PromptKind) -> Line<'static> {
    let (title, help) = match kind {
        PromptKind::ComposeTopic => (
            "Compose",
            "What should the sentences be about? Anything works: a shepherd and his flock, a storm at sea, monastery life. Leave it empty for varied subjects. The sentences are written by the model for practice and are never presented as Scripture.",
        ),
        PromptKind::FocusText => ("What do you want to work on?", "Say it in your own words, for example: I keep mixing up the perfect and imperfect, and I want to leave gerundives for later."),
        PromptKind::WordDrill => ("Word drill", "Type a Latin word (dictionary form or any form as written), for example autem, loquor or dixit."),
    };
    let lines = vec![
        Line::from(Span::styled(help, dim())),
        Line::raw(""),
        input_line(&app.prompt.text, app.prompt.cursor),
    ];
    f.render_widget(Paragraph::new(lines).block(panel(title)).wrap(Wrap { trim: false }), area);
    keys(&[("Enter", "confirm"), ("Esc", "cancel")])
}

fn input_line(text: &str, cursor: usize) -> Line<'static> {
    let chars: Vec<char> = text.chars().collect();
    let before: String = chars[..cursor.min(chars.len())].iter().collect();
    let at: String = chars.get(cursor).map(|c| c.to_string()).unwrap_or_else(|| " ".into());
    let after: String = chars.iter().skip(cursor + 1).collect();
    Line::from(vec![
        Span::styled("› ", accent()),
        Span::raw(before),
        Span::styled(at, Style::default().add_modifier(Modifier::REVERSED)),
        Span::raw(after),
    ])
}

fn draw_sources(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let mut lines = Vec::new();
    for (i, b) in app.books.iter().enumerate() {
        let sel = i == app.src_idx;
        let item = app.src_scope.items.iter().find(|it| it.book_id == b.id);
        let name_style = if sel { bold().fg(ACCENT) } else { Style::default() };
        let mut spans = vec![Span::styled(if sel { " ▸ " } else { "   " }, accent())];
        if app.src_pick_book {
            let mark = app.store.bookmark(b.id);
            let place = match mark.and_then(|id| app.store.load(Source::Vulgate, id).ok()) {
                Some(ex) => format!("last read {}", ex.citation),
                None => "not started".to_string(),
            };
            spans.push(Span::styled(format!("{:<18}", b.name), name_style));
            spans.push(Span::styled(format!("{:>5} sentences   {place}", b.sentences), dim()));
        } else {
            let all = app.src_scope.items.is_empty();
            spans.push(Span::styled(if item.is_some() { "[x] " } else if all { "[·] " } else { "[ ] " }, if item.is_some() { accent() } else { dim() }));
            spans.push(Span::styled(format!("{:<18}", b.name), name_style));
            let range = match item {
                Some(it) => format!("chapters {}-{} of {}", it.from, it.to, b.chapters),
                None => format!("{} chapters", b.chapters),
            };
            spans.push(Span::styled(format!("{:>5} sentences   {range}", b.sentences), dim()));
        }
        lines.push(Line::from(spans));
    }
    let title = if app.src_pick_book { "Read a book" } else { "Sources" };
    let [list, note] = Layout::vertical([Constraint::Min(3), Constraint::Length(5)]).areas(area);
    let h = list.height.saturating_sub(2) as usize;
    f.render_widget(Paragraph::new(windowed(lines, app.src_idx, h)).block(panel(title)), list);
    let note_text = if app.src_pick_book {
        "Enter reads the next passage: several sentences together, then a few questions, and you translate only the sentences you did not follow. Press s to go sentence by sentence, translating each. Your place is kept either way. Some epistles are only partly annotated, so they have few sentences.".to_string()
    } else if app.src_scope.items.is_empty() {
        format!("Nothing ticked means everything: {} sentences. Tick books to narrow practice and drills to them.", app.store.count_scope(&app.src_scope))
    } else {
        format!("Selected: {} sentences in {}.", app.store.count_scope(&app.src_scope), app.store.scope_label(&app.src_scope))
    };
    f.render_widget(Paragraph::new(Span::styled(note_text, dim())).block(panel("Note")).wrap(Wrap { trim: false }), note);
    if app.src_pick_book {
        keys(&[("Enter", "read a passage"), ("s", "sentence by sentence"), ("x", "restart book"), ("Esc", "back")])
    } else {
        keys(&[("Space", "tick"), ("< >", "first chapter"), ("- +", "last chapter"), ("a", "all"), ("Enter", "save"), ("Esc", "cancel")])
    }
}

fn draw_skills(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let rows = app.drill_rows();
    let focus = app.store.focus();
    let avoid = app.store.avoid();
    let wide = area.width >= 96;
    let [left, right] = if wide {
        Layout::horizontal([Constraint::Min(50), Constraint::Length(44)]).areas(area)
    } else {
        Layout::horizontal([Constraint::Min(10), Constraint::Length(0)]).areas(area)
    };
    let mut lines: Vec<Line> = Vec::new();
    let mut selected_line = 0;
    let mut group = "";
    for (i, row) in rows.iter().enumerate() {
        let (row_group, name, count) = match row {
            DrillRow::Contrast(c, n) => ("Tell them apart (two skills mixed)", c.name, *n),
            DrillRow::Skill(r) => (r.skill.group, r.skill.name, r.count),
        };
        if row_group != group {
            group = row_group;
            lines.push(Line::from(Span::styled(format!(" {group}"), dim().add_modifier(Modifier::BOLD))));
        }
        let sel = i == app.skill_idx;
        if sel {
            selected_line = lines.len();
        }
        let name: String = name.chars().take(44).collect();
        let mut spans = vec![
            Span::styled(if sel { " ▸ " } else { "   " }, accent()),
            Span::styled(format!("{name:<45}"), if sel { bold().fg(ACCENT) } else { Style::default() }),
        ];
        match row {
            DrillRow::Contrast(..) => spans.push(Span::styled(format!("{:<9}{:>5}", "", count), dim())),
            DrillRow::Skill(r) => {
                spans.push(Span::styled(format!("{:<9}", r.status.label()), status_style(r.status)));
                spans.push(Span::styled(format!("{:>5}", r.count), dim()));
                if focus.iter().any(|s| s == r.skill.id) {
                    spans.push(Span::styled(" focus", accent()));
                } else if avoid.iter().any(|s| s == r.skill.id) {
                    spans.push(Span::styled(" avoid", Style::default().fg(BAD)));
                }
            }
        }
        lines.push(Line::from(spans));
    }
    let h = left.height.saturating_sub(2) as usize;
    f.render_widget(Paragraph::new(windowed(lines, selected_line, h)).block(panel("Drill   (status · sentences in your sources)")), left);
    if wide {
        let text = match rows.get(app.skill_idx) {
            Some(DrillRow::Contrast(c, _)) => vec![
                Line::from(Span::styled(c.name, bold())),
                Line::raw(""),
                Line::raw(c.card),
                Line::raw(""),
                Line::from(Span::styled("Enter starts a mixed drill. Before each sentence you say which of the two it contains, then translate it.", dim())),
            ],
            Some(DrillRow::Skill(r)) => vec![
                Line::from(Span::styled(r.skill.name, bold())),
                Line::raw(""),
                Line::raw(r.skill.card),
                Line::raw(""),
                Line::from(Span::styled("Enter starts a drill: sentences with this feature, easiest first, with everything else within your reach.", dim())),
            ],
            None => vec![],
        };
        f.render_widget(Paragraph::new(text).block(panel("About")).wrap(Wrap { trim: false }), right);
    }
    keys(&[("Enter", "drill"), ("f", "focus"), ("x", "avoid"), ("c", "clear"), ("t", "tell the tutor"), ("/", "word drill"), ("Esc", "back")])
}

fn draw_stats(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let [top, rest] = Layout::vertical([Constraint::Length(7), Constraint::Min(3)]).areas(area);
    let a = app.ability();
    let recent: Vec<f64> = {
        let mut v = Vec::new();
        if let Ok(mut st) = app.store.db.prepare("SELECT score FROM attempts WHERE counted=1 ORDER BY id DESC LIMIT 20") {
            if let Ok(rows) = st.query_map([], |r| r.get::<_, f64>(0)) {
                v.extend(rows.flatten());
            }
        }
        v
    };
    let avg = if recent.is_empty() { 0.0 } else { recent.iter().sum::<f64>() / recent.len() as f64 };
    let filled = (a / 100.0 * 40.0).round() as usize;
    let summary = vec![
        Line::from(vec![
            Span::styled(format!("Level {a:.1}  "), bold()),
            Span::styled("█".repeat(filled), accent()),
            Span::styled("░".repeat(40 - filled.min(40)), dim()),
            Span::styled(format!("  {}", learner::level_label(a)), dim()),
        ]),
        Line::from(Span::styled("The level is a percentile: at 40 you read the easiest 40% of New Testament sentences comfortably.", dim())),
        Line::raw(format!(
            "{} counted attempts · last {} average {:.0}% · {} sentences due for review · {} words in review",
            app.store.counted_attempts(),
            recent.len(),
            avg * 100.0,
            app.store.reviews_due().len(),
            app.store.lemmas_tracked()
        )),
        {
            let cov = app.store.coverage();
            Line::raw(format!(
                "Vocabulary: {} of {} words taken as known, covering {:.0}% of the running text",
                cov.known,
                cov.total,
                cov.of_text * 100.0
            ))
        },
    ];
    f.render_widget(Paragraph::new(summary).block(panel("Progress")).wrap(Wrap { trim: false }), top);

    let states = app.store.skill_states();
    let mut cols: [Vec<Line>; 2] = [Vec::new(), Vec::new()];
    let mut group = "";
    for r in &app.skill_rows {
        let col = if matches!(r.skill.group, "Cases" | "Tenses" | "Verb forms") { 0 } else { 1 };
        if r.skill.group != group {
            group = r.skill.group;
            if !cols[col].is_empty() {
                cols[col].push(Line::raw(""));
            }
            cols[col].push(Line::from(Span::styled(group, dim().add_modifier(Modifier::BOLD))));
        }
        let st = states.get(r.skill.id).copied().unwrap_or_default();
        let (ok, bad) = (st.ok, st.bad);
        let n = ok + bad;
        let bar = if n < 0.5 { "·····".to_string() } else { let k = ((ok + 1.0) / (n + 2.0) * 5.0).round() as usize; format!("{}{}", "■".repeat(k), "□".repeat(5 - k.min(5))) };
        let name: String = r.skill.name.chars().take(36).collect();
        cols[col].push(Line::from(vec![
            Span::raw(format!(" {name:<37}")),
            Span::styled(bar, status_style(r.status)),
            Span::styled(format!(" {:<8}", r.status.label()), status_style(r.status)),
        ]));
    }
    let [l, r] = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(rest);
    let [c0, c1] = cols;
    f.render_widget(Paragraph::new(c0).block(panel("Forms")), l);
    f.render_widget(Paragraph::new(c1).block(panel("Pronouns and constructions")), r);
    keys(&[("Esc", "back")])
}

// ---------- session ----------

fn latin_line(s: &Session, ex: &Exercise) -> Line<'static> {
    let mut error_idx: Vec<usize> = Vec::new();
    if matches!(s.phase, Phase::Feedback | Phase::Asking | Phase::AskWaiting) {
        if let Some(g) = &s.grade {
            for e in &g.errors {
                error_idx.extend(e.token_indices.iter().filter(|i| **i >= 0).map(|i| *i as usize));
            }
        }
    }
    let show_cursor = (s.phase == Phase::Answering && s.on_passage) || matches!(s.phase, Phase::Probe | Phase::ProbeDone);
    let fixing: &[usize] = match (s.phase, s.fixes.get(s.fix_idx)) {
        (Phase::Fix | Phase::FixDone, Some(fx)) => &fx.tokens,
        _ => &[],
    };
    let mut spans = Vec::new();
    for (i, w) in ex.words.iter().enumerate() {
        let mut st = Style::default().add_modifier(Modifier::BOLD);
        if error_idx.contains(&i) {
            st = st.fg(BAD).add_modifier(Modifier::UNDERLINED);
        } else if s.glossed.contains(&i) {
            st = st.fg(ACCENT);
        }
        if (show_cursor && i == s.cursor) || fixing.contains(&i) {
            st = st.add_modifier(Modifier::REVERSED);
        }
        spans.push(Span::styled(w.form.clone(), st));
        if !w.glue && i + 1 < ex.words.len() {
            spans.push(Span::raw(" "));
        }
    }
    if ex.words.is_empty() {
        spans.push(Span::styled(ex.text.clone(), bold()));
    }
    Line::from(spans)
}

fn word_lines(s: &Session, ex: &Exercise, all: bool) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for (i, w) in ex.words.iter().enumerate() {
        let shown = all || s.glossed.contains(&i);
        if !shown {
            continue;
        }
        let gloss = if w.gloss.is_empty() { "(looking up)".to_string() } else { w.gloss.clone() };
        lines.push(Line::from(vec![Span::styled(w.form.clone(), bold()), Span::styled(format!("  {}", w.lemma), accent())]));
        lines.push(Line::from(Span::raw(format!("  {gloss}"))));
        if all || s.parsed.contains(&i) {
            lines.push(Line::from(Span::styled(format!("  {}", w.parse), dim())));
        }
    }
    lines
}

fn draw_session(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let Some(s) = app.session.as_ref() else { return Line::raw("") };
    if s.phase == Phase::Card {
        return draw_card(f, s, area);
    }
    if s.phase == Phase::Summary {
        return draw_summary(f, app, s, area);
    }
    let Some(ex) = s.ex.as_ref() else { return Line::raw("") };
    let wide = area.width >= 100;
    let [main, side] = if wide {
        Layout::horizontal([Constraint::Min(40), Constraint::Length(40)]).areas(area)
    } else {
        Layout::horizontal([Constraint::Min(10), Constraint::Length(0)]).areas(area)
    };

    // Passage.
    let inner_w = main.width.saturating_sub(4).max(10) as usize;
    let text_rows = ex.text.chars().count() / inner_w + 1;
    let ctx_rows = ex.context.as_ref().map(|c| (c.chars().count().min(inner_w * 2)) / inner_w + 1).unwrap_or(0);
    let passage_h = (text_rows + ctx_rows + 3).clamp(5, 14) as u16;
    let [passage, lower] = Layout::vertical([Constraint::Length(passage_h), Constraint::Min(4)]).areas(main);
    let mut plines = Vec::new();
    if let Some(c) = &ex.context {
        let c: String = if c.chars().count() > inner_w * 2 { format!("…{}", c.chars().rev().take(inner_w * 2 - 2).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { c.clone() };
        plines.push(Line::from(Span::styled(c, dim())));
        plines.push(Line::raw(""));
    }
    plines.push(latin_line(s, ex));
    let progress = format!("{} · {} of {}", s.label, (s.done + if matches!(s.phase, Phase::Spot | Phase::Answering | Phase::Grading | Phase::SelfGrade) { 1 } else { 0 }).min(s.target), s.target);
    let title = if ex.source == Source::Generated { format!("{}  ·  {progress}", ex.citation) } else { format!("{}  ·  {progress}", ex.citation) };
    let mut block = panel(&title);
    if ex.source == Source::Generated {
        block = block.title_bottom(Span::styled(" written by the model for practice, not Scripture ", Style::default().fg(WARN)));
    } else if s.retry {
        block = block.title_bottom(Span::styled(" second try: not counted towards your level ", dim()));
    }
    f.render_widget(Paragraph::new(plines).block(block).wrap(Wrap { trim: false }), passage);

    // Lower panel.
    let (ltitle, mut lines, footer) = lower_content(app, s, ex);
    if !wide {
        let extra = word_lines(s, ex, s.show_words && matches!(s.phase, Phase::Feedback | Phase::SelfGrade));
        if !extra.is_empty() {
            lines.push(Line::raw(""));
            lines.extend(extra);
        }
    }
    f.render_widget(Paragraph::new(lines).block(panel(ltitle)).wrap(Wrap { trim: false }).scroll((s.scroll, 0)), lower);

    if wide {
        let all = s.show_words && matches!(s.phase, Phase::Feedback | Phase::SelfGrade | Phase::Asking | Phase::AskWaiting);
        let mut wl = word_lines(s, ex, all);
        if s.phase == Phase::Answering && s.on_passage {
            if let Some(w) = ex.words.get(s.cursor) {
                let mut head = vec![Line::from(vec![Span::styled("Selected: ", dim()), Span::styled(w.form.clone(), bold().add_modifier(Modifier::REVERSED))]), Line::raw("")];
                head.append(&mut wl);
                wl = head;
            }
        }
        if wl.is_empty() {
            wl.push(Line::from(Span::styled("Words you look up appear here. Each lookup is remembered so the word comes back for review, and it takes a little off the score.", dim())));
        }
        f.render_widget(Paragraph::new(wl).block(panel("Words")).wrap(Wrap { trim: false }), side);
    }
    footer
}

fn lower_content(app: &App, s: &Session, ex: &Exercise) -> (&'static str, Vec<Line<'static>>, Line<'static>) {
    match s.phase {
        Phase::Spot => {
            let Some(p) = &s.probe else { return ("Which is it?", vec![], Line::raw("")) };
            let mut lines = vec![Line::from(Span::styled(p.question.clone(), bold())), Line::raw("")];
            for (i, o) in p.options.iter().enumerate() {
                lines.push(Line::raw(format!("  {}  {o}", i + 1)));
            }
            ("Which is it?", lines, keys(&[("1", p.options[0]), ("2", p.options[1]), ("Esc", "finish")]))
        }
        Phase::Answering => {
            let mut lines = Vec::new();
            if let Some((right, text)) = &s.note {
                lines.push(Line::from(Span::styled(text.clone(), Style::default().fg(if *right { GOOD } else { WARN }))));
                lines.push(Line::raw(""));
            }
            lines.push(input_line(&s.input.text, if s.on_passage { usize::MAX / 2 } else { s.input.cursor }));
            lines.push(Line::raw(""));
            if !s.new_words.is_empty() {
                let n = s.new_words.len();
                lines.push(Line::from(Span::styled(
                    format!("{n} word{} here may be new to you. Press Tab to look one up.", if n == 1 { "" } else { "s" }),
                    dim(),
                )));
            }
            if app.store.counted_attempts() < 3 {
                lines.push(Line::from(Span::styled(
                    "Type what the bold Latin means in English and press Enter. The grey line above it is the sentence before, for context.",
                    dim(),
                )));
            }
            let footer = if s.on_passage {
                keys(&[("←→", "choose word"), ("g", "meaning"), ("p", "parse"), ("Tab", "back to typing")])
            } else {
                keys(&[("Enter", "submit"), ("Tab", "look up a word"), ("Ctrl-R", "show answer"), ("Ctrl-S", "skip"), ("Esc", "finish")])
            };
            ("Your translation", lines, footer)
        }
        Phase::Grading => (
            "Your translation",
            vec![Line::raw(s.answer.clone()), Line::raw(""), Line::from(Span::styled(format!("{} Reading your translation…", spinner(app.tick)), accent()))],
            keys(&[("Esc", "cancel")]),
        ),
        Phase::SelfGrade => {
            let lines = vec![
                Line::from(vec![Span::styled("You wrote   ", dim()), Span::raw(s.answer.clone())]),
                Line::raw(""),
                Line::from(vec![Span::styled("Reference   ", dim()), Span::raw(ex.reference.clone())]),
                Line::from(Span::styled("            (Douay-Rheims for the whole verse; the sentence may be only part of it)", dim())),
                Line::raw(""),
                Line::from(Span::styled("How close were you?", bold())),
                Line::raw("  1  missed it      2  got part of it      3  mostly right      4  right"),
            ];
            ("Check yourself", lines, keys(&[("1-4", "rate"), ("Esc", "edit answer")]))
        }
        Phase::Feedback | Phase::Asking | Phase::AskWaiting => {
            let mut lines = Vec::new();
            let score = s.scores.last().copied().unwrap_or(0.0);
            let headline = if s.gave_up {
                Span::styled("Answer shown", Style::default().fg(WARN).add_modifier(Modifier::BOLD))
            } else if let Some(g) = &s.grade {
                let word = match g.verdict.as_str() {
                    "correct" => "Correct",
                    "minor_errors" => "Nearly",
                    "major_errors" => "Partly",
                    _ => "Not yet",
                };
                Span::styled(format!("{word}  {}%", g.score), score_style(g.score as f64 / 100.0).add_modifier(Modifier::BOLD))
            } else {
                Span::styled(format!("Self-rated {:.0}%", s.self_score.unwrap_or(score) * 100.0), score_style(score).add_modifier(Modifier::BOLD))
            };
            let mut head = vec![headline];
            if let Some(a) = &s.applied {
                if (a.after - a.before).abs() >= 0.05 {
                    head.push(Span::styled(format!("    level {:.1} → {:.1}", a.before, a.after), dim()));
                }
            }
            lines.push(Line::from(head));
            if !s.answer.is_empty() {
                lines.push(Line::from(vec![Span::styled("You wrote   ", dim()), Span::raw(s.answer.clone())]));
            }
            if let Some(g) = &s.grade {
                lines.push(Line::raw(""));
                lines.push(Line::raw(g.feedback.clone()));
                for e in &g.errors {
                    lines.push(Line::raw(""));
                    lines.push(Line::from(vec![
                        Span::styled(format!("✗ {} ", e.latin), Style::default().fg(BAD).add_modifier(Modifier::BOLD)),
                        Span::styled(format!("[{}]  ", e.kind), dim()),
                        Span::raw(format!("you wrote \"{}\", should be \"{}\"", e.learner_wrote, e.should_be)),
                    ]));
                    lines.push(Line::from(Span::raw(format!("  {}", e.explanation))));
                }
                if g.from_memory_suspected {
                    lines.push(Line::raw(""));
                    lines.push(Line::from(Span::styled("This reads like the English you know, not this Latin. Check each word against what is on the page.", Style::default().fg(WARN))));
                }
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![Span::styled("Translation ", dim()), Span::raw(g.good_translation.clone())]));
            } else {
                lines.push(Line::raw(""));
            }
            if !ex.reference.is_empty() {
                let label = if ex.source == Source::Generated { "Intended    " } else { "Douay       " };
                lines.push(Line::from(vec![Span::styled(label, dim()), Span::styled(ex.reference.clone(), dim())]));
            }
            for (q, a) in &s.qa {
                lines.push(Line::raw(""));
                lines.push(Line::from(vec![Span::styled("You asked   ", dim()), Span::raw(q.clone())]));
                if a.is_empty() {
                    lines.push(Line::from(Span::styled(format!("{} Thinking…", spinner(app.tick)), accent())));
                } else {
                    lines.push(Line::raw(a.clone()));
                }
            }
            if s.phase == Phase::Asking {
                lines.push(Line::raw(""));
                lines.push(Line::from(Span::styled("Ask about this sentence:", bold())));
                lines.push(input_line(&s.input.text, s.input.cursor));
                return ("Feedback", lines, keys(&[("Enter", "ask"), ("Esc", "cancel")]));
            }
            if let Some(a) = &s.applied {
                if !a.learned.is_empty() {
                    lines.push(Line::raw(""));
                    lines.push(Line::from(Span::styled(format!("Now counted as known: {}", a.learned.join(", ")), Style::default().fg(GOOD))));
                }
            }
            let pending = !s.retry && !s.fixes_done && !s.fixes.is_empty();
            let enter = if pending { "fix what you missed" } else { "next" };
            let footer = keys(&[("Enter", enter), ("t", "try again"), ("w", "all words"), ("a", "ask a question"), ("PgUp/PgDn", "scroll"), ("Esc", "finish")]);
            ("Feedback", lines, footer)
        }
        Phase::Fix | Phase::FixDone => {
            let Some(fx) = s.fixes.get(s.fix_idx) else { return ("Fix it", vec![], Line::raw("")) };
            let mut lines = Vec::new();
            if fx.whole {
                lines.push(Line::from(Span::styled("Now translate the whole sentence once more, from memory.", bold())));
            } else {
                lines.push(Line::from(vec![Span::styled("Translate just this part again: ", bold()), Span::styled(fx.latin.clone(), bold().fg(ACCENT))]));
            }
            lines.push(Line::from(Span::styled("Getting it right yourself is what makes the correction stick. This is not scored.", dim())));
            lines.push(Line::raw(""));
            match &fx.typed {
                None => {
                    lines.push(input_line(&s.input.text, s.input.cursor));
                    ("Fix it", lines, keys(&[("Enter", "check"), ("Esc", "skip")]))
                }
                Some(t) => {
                    lines.push(Line::from(vec![Span::styled("You wrote   ", dim()), Span::raw(t.clone())]));
                    lines.push(Line::from(vec![Span::styled("Expected    ", dim()), Span::raw(fx.expected.clone())]));
                    lines.push(Line::raw(""));
                    lines.push(if fx.matched {
                        Line::from(Span::styled("That is it.", Style::default().fg(GOOD).add_modifier(Modifier::BOLD)))
                    } else {
                        Line::from(Span::styled("Compare the two before you go on.", Style::default().fg(WARN)))
                    });
                    ("Fix it", lines, keys(&[("Enter", "carry on")]))
                }
            }
        }
        Phase::Probe | Phase::ProbeDone => {
            let Some(p) = &s.probe else { return ("Quick check", vec![], Line::raw("")) };
            let mut lines = vec![Line::from(Span::styled(p.question.clone(), bold())), Line::raw("")];
            for (i, o) in p.options.iter().enumerate() {
                let st = match p.chosen {
                    Some(_) if i == p.correct => Style::default().fg(GOOD).add_modifier(Modifier::BOLD),
                    Some(c) if i == c => Style::default().fg(BAD),
                    _ => Style::default(),
                };
                lines.push(Line::from(Span::styled(format!("  {}  {o}", i + 1), st)));
            }
            if let Some(c) = p.chosen {
                let w = &ex.words[p.word];
                lines.push(Line::raw(""));
                lines.push(Line::from(Span::styled(if c == p.correct { "Right." } else { "Not quite." }, if c == p.correct { Style::default().fg(GOOD) } else { Style::default().fg(BAD) })));
                lines.push(Line::raw(format!("{} is from {} ({}). {}", w.form, w.lemma, w.gloss, w.parse)));
                return ("Quick check", lines, keys(&[("Enter", "next")]));
            }
            ("Quick check", lines, keys(&[("1-6", "answer"), ("Esc", "skip")]))
        }
        Phase::Card | Phase::Summary => ("", vec![], Line::raw("")),
    }
}

fn draw_card(f: &mut Frame, s: &Session, area: Rect) -> Line<'static> {
    let Some(card) = &s.card else { return Line::raw("") };
    let mut lines = vec![Line::from(Span::styled(card.title, bold().fg(ACCENT))), Line::raw(""), Line::raw(card.text), Line::raw("")];
    if let Some(ex) = &card.example {
        lines.push(Line::from(Span::styled("Example", dim().add_modifier(Modifier::BOLD))));
        lines.push(Line::from(vec![Span::styled(ex.text.clone(), bold()), Span::styled(format!("   {}", ex.citation), dim())]));
        lines.push(Line::from(Span::styled(ex.reference.clone(), dim())));
        lines.push(Line::raw(""));
    }
    let what = if s.contrast.is_some() {
        format!("{} sentences follow, the two kinds mixed. Before each one you say which it contains, then translate it.", s.target)
    } else {
        format!("{} sentences follow, easiest first.", s.target)
    };
    lines.push(Line::from(Span::styled(what, dim())));
    f.render_widget(Paragraph::new(lines).block(panel(&s.label)).wrap(Wrap { trim: false }), area);
    keys(&[("Enter", "begin"), ("Esc", "back")])
}

fn draw_summary(f: &mut Frame, app: &App, s: &Session, area: Rect) -> Line<'static> {
    let now = app.ability();
    let mut lines = vec![Line::from(Span::styled("Session complete", bold())), Line::raw("")];
    if s.scores.is_empty() {
        lines.push(Line::raw("No sentences attempted."));
    } else {
        lines.push(Line::from(vec![
            Span::raw(format!("{} sentence{} · average ", s.scores.len(), if s.scores.len() == 1 { "" } else { "s" })),
            Span::styled(format!("{:.0}%", s.average() * 100.0), score_style(s.average()).add_modifier(Modifier::BOLD)),
        ]));
        let marks: Vec<Span> = s.scores.iter().map(|sc| Span::styled("■ ", score_style(*sc))).collect();
        lines.push(Line::from(marks));
        if s.mode != Mode::Compose {
            lines.push(Line::raw(format!("Level {:.1} → {:.1}", s.start_ability, now)));
        } else {
            lines.push(Line::from(Span::styled("Composed sentences update your skills but not your level.", dim())));
        }
        if s.probes_asked > 0 {
            lines.push(Line::raw(format!("Quick checks: {} of {} right", s.probes_right, s.probes_asked)));
        }
        if !s.learned.is_empty() {
            lines.push(Line::from(vec![Span::styled("Words now counted as known: ", dim()), Span::styled(s.learned.join(", "), Style::default().fg(GOOD))]));
        }
    }
    if let Some(e) = &s.error {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(e.clone(), Style::default().fg(WARN))));
    }
    let mut pairs: Vec<(&str, &str)> = Vec::new();
    if let Some(rec) = &s.offer {
        lines.push(Line::raw(""));
        lines.push(Line::from(vec![Span::styled("Worth fixing  ", bold().fg(WARN)), Span::raw(rec.reason())]));
        lines.push(Line::from(Span::styled(format!("              Press d for a short drill on it now ({}).", rec.title().trim_start_matches("Drill: ")), dim())));
    }
    lines.push(Line::raw(""));
    match &s.next {
        Some(step) => {
            lines.push(Line::from(vec![Span::styled("Next today    ", bold().fg(ACCENT)), Span::raw(step.title.clone()), Span::styled(format!("  ({})", step.reason), dim())]));
            pairs.push(("Enter", "carry on with that"));
        }
        None => {
            lines.push(Line::from(Span::styled("Today's plan is done.", Style::default().fg(GOOD))));
            pairs.push(("Enter", "menu"));
        }
    }
    if s.offer.is_some() {
        pairs.push(("d", "drill it now"));
    }
    pairs.push(("Esc", "menu"));
    f.render_widget(Paragraph::new(lines).block(panel(&s.label)).wrap(Wrap { trim: false }), area);
    keys(&pairs)
}

// ---------- passage reading ----------

fn passage_text(p: &Passage) -> Vec<Line<'static>> {
    let missed: Vec<usize> = p.questions().iter().zip(&p.results).filter(|(_, r)| r.result != "correct").map(|(q, _)| q.sentence as usize - 1).collect();
    let asking = match p.phase {
        PPhase::Questions => p.questions().get(p.q_idx).map(|q| q.sentence as usize - 1),
        _ => None,
    };
    let show_cursor = p.on_text && matches!(p.phase, PPhase::Reading | PPhase::Questions);
    let mut lines = Vec::new();
    let mut pos = 0;
    for (i, ex) in p.sents.iter().enumerate() {
        let num_style = if missed.contains(&i) { Style::default().fg(BAD).add_modifier(Modifier::BOLD) } else if asking == Some(i) { accent().add_modifier(Modifier::BOLD) } else { dim() };
        let mut spans = vec![Span::styled(format!("{:>2}  ", i + 1), num_style)];
        for (j, w) in ex.words.iter().enumerate() {
            let mut st = Style::default();
            if p.glossed.contains(&pos) {
                st = st.fg(ACCENT);
            }
            if asking == Some(i) {
                st = st.add_modifier(Modifier::BOLD);
            }
            if show_cursor && pos == p.cursor {
                st = st.add_modifier(Modifier::REVERSED);
            }
            spans.push(Span::styled(w.form.clone(), st));
            if !w.glue && j + 1 < ex.words.len() {
                spans.push(Span::raw(" "));
            }
            pos += 1;
        }
        lines.push(Line::from(spans));
    }
    lines
}

fn draw_passage(f: &mut Frame, app: &App, area: Rect) -> Line<'static> {
    let Some(p) = app.passage.as_ref() else { return Line::raw("") };
    let wide = area.width >= 100;
    let [main, side] = if wide {
        Layout::horizontal([Constraint::Min(40), Constraint::Length(40)]).areas(area)
    } else {
        Layout::horizontal([Constraint::Min(10), Constraint::Length(0)]).areas(area)
    };
    let mut lines: Vec<Line> = Vec::new();
    let footer;
    let title;
    match p.phase {
        PPhase::Reading => {
            title = "Read";
            lines.push(Line::from(Span::styled("Read the passage through for its meaning. You are not translating it.", bold())));
            lines.push(Line::raw(if app.ai.is_some() {
                "Look up any word you need. When you have followed it, press Enter for a few questions; you translate only the sentences the questions show you missed."
            } else {
                "Look up any word you need. When you have read it, press Enter and mark the sentences you could not follow; you translate only those."
            }));
            if p.waiting {
                lines.push(Line::from(Span::styled(format!("{} Writing the questions…", spinner(app.tick)), accent())));
            }
            footer = keys(&[("←→", "word"), ("↑↓", "sentence"), ("g", "meaning"), ("p", "parse"), ("Enter", "I have read it"), ("Esc", "leave")]);
        }
        PPhase::Questions => {
            title = "Questions";
            let qs = p.questions();
            for (i, a) in p.answers.iter().enumerate() {
                lines.push(Line::from(Span::styled(format!("{}. {}", i + 1, qs[i].question), dim())));
                lines.push(Line::from(Span::styled(format!("   {a}"), dim())));
            }
            if let Some(q) = qs.get(p.q_idx) {
                lines.push(Line::from(Span::styled(format!("{}. {}", p.q_idx + 1, q.question), bold())));
                lines.push(Line::from(Span::styled(format!("   Question {} of {}, on sentence {}. Answer in English, briefly.", p.q_idx + 1, qs.len(), q.sentence), dim())));
                lines.push(input_line(&p.input.text, if p.on_text { usize::MAX / 2 } else { p.input.cursor }));
            }
            footer = if p.on_text {
                keys(&[("←→", "word"), ("g", "meaning"), ("p", "parse"), ("Tab", "back to answering")])
            } else {
                keys(&[("Enter", "answer"), ("Tab", "look up a word"), ("Esc", "leave")])
            };
        }
        PPhase::Checking => {
            title = "Questions";
            lines.push(Line::from(Span::styled(format!("{} Checking your answers…", spinner(app.tick)), accent())));
            footer = keys(&[("Esc", "leave")]);
        }
        PPhase::Results => {
            title = "How you did";
            let mut missed: Vec<i64> = Vec::new();
            for (i, (q, r)) in p.questions().iter().zip(&p.results).enumerate() {
                let (mark, st) = match r.result.as_str() {
                    "correct" => ("✓", Style::default().fg(GOOD)),
                    "partial" => ("~", Style::default().fg(WARN)),
                    _ => ("✗", Style::default().fg(BAD)),
                };
                if r.result != "correct" && !missed.contains(&q.sentence) {
                    missed.push(q.sentence);
                }
                lines.push(Line::from(vec![Span::styled(format!("{mark} "), st.add_modifier(Modifier::BOLD)), Span::styled(q.question.clone(), bold())]));
                lines.push(Line::from(vec![Span::styled("  You said  ", dim()), Span::raw(p.answers.get(i).cloned().unwrap_or_default())]));
                lines.push(Line::raw(format!("  {}", r.comment)));
                lines.push(Line::raw(""));
            }
            missed.sort();
            if missed.is_empty() {
                lines.push(Line::from(Span::styled("You followed the passage. Nothing to translate.", Style::default().fg(GOOD).add_modifier(Modifier::BOLD))));
                footer = keys(&[("Enter", "finish"), ("PgUp/PgDn", "scroll")]);
            } else {
                let list = missed.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ");
                lines.push(Line::from(Span::styled(format!("Next you translate sentence{} {list}, the one{} you missed.", if missed.len() == 1 { "" } else { "s" }, if missed.len() == 1 { "" } else { "s" }), bold())));
                footer = keys(&[("Enter", "translate them"), ("PgUp/PgDn", "scroll"), ("Esc", "leave")]);
            }
        }
        PPhase::Mark => {
            title = "What did you follow?";
            lines.push(Line::from(Span::styled("Which sentences could you not follow?", bold())));
            lines.push(Line::raw("Type their numbers with spaces between (for example 2 5), or just press Enter if you followed them all."));
            lines.push(input_line(&p.input.text, p.input.cursor));
            footer = keys(&[("Enter", "confirm"), ("Esc", "leave")]);
        }
    }
    let inner = main.width.saturating_sub(2).max(10) as usize;
    let need: usize = lines.iter().map(|l| l.width() / inner + 1).sum::<usize>() + 2;
    let lower_h = (need as u16).clamp(5, main.height.saturating_sub(6).max(5));
    let [text_area, lower] = Layout::vertical([Constraint::Min(5), Constraint::Length(lower_h)]).areas(main);
    f.render_widget(Paragraph::new(passage_text(p)).block(panel(&p.title)).wrap(Wrap { trim: false }), text_area);
    f.render_widget(Paragraph::new(lines).block(panel(title)).wrap(Wrap { trim: false }).scroll((p.scroll, 0)), lower);
    if wide {
        let mut wl = Vec::new();
        if p.on_text {
            if let Some((si, wi)) = p.locate(p.cursor) {
                let w = &p.sents[si].words[wi];
                wl.push(Line::from(vec![Span::styled("Selected: ", dim()), Span::styled(w.form.clone(), bold().add_modifier(Modifier::REVERSED))]));
                wl.push(Line::raw(""));
            }
        }
        for pos in p.glossed.iter().rev() {
            if let Some((si, wi)) = p.locate(*pos) {
                let w = &p.sents[si].words[wi];
                wl.push(Line::from(vec![Span::styled(w.form.clone(), bold()), Span::styled(format!("  {}", w.lemma), accent())]));
                wl.push(Line::raw(format!("  {}", if w.gloss.is_empty() { "(looking up)" } else { &w.gloss })));
                if p.parsed.contains(pos) {
                    wl.push(Line::from(Span::styled(format!("  {}", w.parse), dim())));
                }
            }
        }
        if p.glossed.is_empty() {
            wl.push(Line::from(Span::styled("Words you look up appear here, newest first. Each one is queued to come back in practice.", dim())));
        }
        f.render_widget(Paragraph::new(wl).block(panel("Words")).wrap(Wrap { trim: false }), side);
    }
    footer
}
