//! User configuration, read from `~/.config/lingua/config.toml`.

use crate::paths;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Claude model used for grading, composing and questions.
    pub model: String,
    /// Claude model the tutor answers questions with: a faster, cheaper one than the grader's.
    pub tutor_model: String,
    /// Reasoning effort for grading: low, medium, high.
    pub effort: String,
    /// API key. If absent, `ANTHROPIC_API_KEY` is used.
    pub api_key: Option<String>,
    /// Sentences per session.
    pub session_length: usize,
    /// Sentences per reading passage.
    pub passage_length: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config { model: "claude-opus-5-5".into(), tutor_model: "claude-sonnet-5-5".into(), effort: "medium".into(), api_key: None, session_length: 10, passage_length: 6 }
    }
}

impl Config {
    pub fn load() -> Config {
        let mut cfg: Config = std::fs::read_to_string(paths::config_file())
            .ok()
            .and_then(|s| toml::from_str(&s).ok())
            .unwrap_or_default();
        if cfg.api_key.as_deref().map(str::is_empty).unwrap_or(true) {
            cfg.api_key = std::env::var("ANTHROPIC_API_KEY").ok().filter(|k| !k.is_empty());
        }
        if cfg.session_length == 0 {
            cfg.session_length = 10;
        }
        cfg.passage_length = cfg.passage_length.clamp(3, 12);
        cfg
    }
}
