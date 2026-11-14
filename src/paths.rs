//! Where data and configuration live on disk.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

/// Data directory. Override with `INTERPRES_DATA`.
pub fn data_dir() -> PathBuf {
    match std::env::var("INTERPRES_DATA") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => home().join(".local/share/interpres"),
    }
}

pub fn raw_dir() -> PathBuf {
    data_dir().join("raw")
}

pub fn corpus_db() -> PathBuf {
    data_dir().join("corpus.db")
}

pub fn user_db() -> PathBuf {
    data_dir().join("user.db")
}

pub fn config_file() -> PathBuf {
    home().join(".config/interpres/config.toml")
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub const DAY: i64 = 86_400;

/// Unix time of the most recent local midnight.
pub fn day_start() -> i64 {
    use chrono::{Local, TimeZone};
    let midnight = Local::now().date_naive().and_hms_opt(0, 0, 0);
    midnight.and_then(|d| Local.from_local_datetime(&d).earliest()).map(|t| t.timestamp()).unwrap_or_else(|| now() - now() % DAY)
}
