mod ai;
mod app;
mod config;
mod corpus;
mod eval;
mod learner;
mod paths;
mod select;
mod skills;
mod store;
mod ui;
#[cfg(test)]
mod tests;

use anyhow::Result;
use clap::{Parser, Subcommand};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use std::time::Duration;

#[derive(Parser)]
#[command(name = "interpres", about = "Adaptive Latin translation tutor built on the Vulgate New Testament")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Download the sources and build the sentence database (run once).
    BuildCorpus {
        /// Download the sources again even if they are present.
        #[arg(long)]
        force: bool,
    },
    /// Run the grader against translations with planted errors and report how it does.
    EvalGrader {
        /// Path to the cases file.
        #[arg(default_value = "eval/grader_cases.json")]
        cases: String,
    },
    /// Audit the skill tags on a random sample of sentences against an independent reading.
    CheckTags {
        /// Number of sentences to sample.
        #[arg(long, default_value_t = 200)]
        n: usize,
        /// Where to write the disagreements.
        #[arg(long, default_value = "eval/tag_check.tsv")]
        report: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Some(Cmd::BuildCorpus { force }) => corpus::build(force),
        Some(Cmd::EvalGrader { cases }) => eval::run(&cases),
        Some(Cmd::CheckTags { n, report }) => eval::check_tags(n, &report),
        None => run_tui(),
    }
}

fn run_tui() -> Result<()> {
    let store = store::Store::open()?;
    let cfg = config::Config::load();
    let mut app = app::App::new(store, cfg);
    let mut term = ratatui::init();
    let res = (|| -> Result<()> {
        loop {
            term.draw(|f| ui::draw(f, &app))?;
            if event::poll(Duration::from_millis(100))? {
                if let Event::Key(k) = event::read()? {
                    if k.kind == KeyEventKind::Press {
                        app.on_key(k);
                    }
                }
            }
            app.on_tick();
            if app.quit {
                return Ok(());
            }
        }
    })();
    ratatui::restore();
    res
}
