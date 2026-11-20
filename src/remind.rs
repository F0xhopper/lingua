//! The daily reminder: an email at the hour the learner chose, on days when they have not
//! yet opened the app and something is waiting for them.
//!
//! The service sleeps when nobody is using it, so it cannot keep time itself. Something
//! outside calls `POST /api/reminders/run` once an hour (a scheduled GitHub Actions job is
//! provided); each call sends whatever is due in that hour. Mail goes out through Resend.

use crate::engine::{Engine, State};
use crate::paths::{self, DAY};
use crate::select;
use crate::store::Store;
use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What a learner asked for, kept with their preferences.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Reminder {
    pub on: bool,
    /// 0 to 23, on the learner's own clock.
    pub hour: i64,
    /// Seconds east of UTC, as their browser reported when the reminder was set.
    pub tz: i64,
    /// Where to send it: the address they signed in with.
    pub email: String,
    /// The learner's day number of the last reminder sent, so there is one a day at most.
    pub sent: i64,
}

impl Reminder {
    pub fn load(store: &Store) -> Reminder {
        store.pref("reminder").and_then(|v| serde_json::from_str(&v).ok()).unwrap_or(Reminder { hour: 18, ..Default::default() })
    }

    pub fn save(&self, store: &Store) -> Result<()> {
        store.set_pref("reminder", &serde_json::to_string(self)?)
    }

    /// The hour and the day number on this learner's clock at a moment.
    pub fn local(&self, now: i64) -> (i64, i64) {
        let local = now + self.tz;
        (local.rem_euclid(DAY) / 3600, local.div_euclid(DAY))
    }

    /// True when a reminder should go out at this moment, as far as the clock goes.
    pub fn due(&self, now: i64) -> bool {
        let (hour, day) = self.local(now);
        self.on && !self.email.is_empty() && hour == self.hour && self.sent != day
    }
}

/// One message to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Mail {
    pub to: String,
    pub subject: String,
    pub text: String,
}

/// How mail leaves the service.
#[derive(Clone)]
pub enum Mailer {
    /// Through Resend's API, with a key and a sender address on a domain verified there.
    Resend { key: String, from: String },
    /// Kept in memory instead of sent: for tests.
    #[cfg_attr(not(test), allow(dead_code))]
    Outbox(Arc<Mutex<Vec<Mail>>>),
}

impl Mailer {
    /// From `RESEND_API_KEY` and `REMINDER_FROM`; `None` when either is missing.
    pub fn from_env() -> Option<Mailer> {
        let get = |name: &str| std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        Some(Mailer::Resend { key: get("RESEND_API_KEY")?, from: get("REMINDER_FROM")? })
    }

    pub fn send(&self, mail: &Mail) -> Result<()> {
        match self {
            Mailer::Outbox(kept) => {
                kept.lock().unwrap().push(mail.clone());
                Ok(())
            }
            Mailer::Resend { key, from } => {
                let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(20))).build().into();
                let body = json!({"from": from, "to": [mail.to], "subject": mail.subject, "text": mail.text});
                let mut res = agent
                    .post("https://api.resend.com/emails")
                    .header("authorization", &format!("Bearer {key}"))
                    .send_json(&body)
                    .map_err(|e| anyhow!("could not reach the mail service: {e}"))?;
                let status = res.status().as_u16();
                if !(200..300).contains(&status) {
                    let detail = res.body_mut().read_to_string().unwrap_or_default();
                    bail!("the mail service refused the message ({status}): {}", detail.chars().take(300).collect::<String>());
                }
                Ok(())
            }
        }
    }
}

/// The reminder for one learner, or `None` when there is nothing to remind them of: they
/// have already worked today, or today's plan is done.
pub fn compose(store: &Store, r: &Reminder, site: &str) -> Option<Mail> {
    if store.scalar("SELECT count(*) FROM attempts WHERE user_id=?1 AND ts >= ?2", crate::vals![store.day_start()]) > 0 {
        return None;
    }
    let engine = Engine::new(store, false);
    let today = engine.today(&State::default());
    let next = today["plan"].as_array()?.iter().find(|s| s["done"] == false)?.clone();
    let due = select::reviews_waiting(store);
    let streak = today["streak"].as_i64().unwrap_or(0);
    let mut lines = vec![format!("Next: {} ({}).", next["title"].as_str().unwrap_or("today's reading"), next["reason"].as_str().unwrap_or(""))];
    if due > 0 {
        lines.push(format!("{due} sentence{} and words are due for review.", if due == 1 { "" } else { "s" }));
    }
    if streak > 1 {
        lines.push(format!("You have read {streak} days running. Today keeps it going."));
    }
    lines.push(String::new());
    lines.push(format!("Open Lingua: {site}"));
    lines.push(String::new());
    lines.push("You asked for this reminder in Lingua's settings, and can turn it off there.".into());
    let subject = if due > 0 { format!("Lingua: {due} to review, and today's reading") } else { "Lingua: today's reading is waiting".to_string() };
    Some(Mail { to: r.email.clone(), subject, text: lines.join("\n") })
}

/// What one run did.
#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Report {
    /// Learners with a reminder switched on.
    pub on: usize,
    /// Reminders sent in this run.
    pub sent: usize,
    /// Learners whose hour it was but who had nothing waiting.
    pub nothing: usize,
    pub failed: usize,
}

/// Send the reminders that are due at `now`. `open` gives the store of one learner.
pub fn run(learners: Vec<(String, Reminder)>, now: i64, mailer: &Mailer, site: &str, open: impl Fn(&str, i64) -> Result<Store>) -> Report {
    let mut report = Report { on: learners.iter().filter(|(_, r)| r.on).count(), ..Default::default() };
    for (user, mut r) in learners {
        if !r.due(now) {
            continue;
        }
        let Ok(store) = open(&user, r.tz) else {
            report.failed += 1;
            continue;
        };
        // Marked first, so a failure cannot turn into a message every hour.
        r.sent = r.local(now).1;
        if r.save(&store).is_err() {
            report.failed += 1;
            continue;
        }
        match compose(&store, &r, site) {
            None => report.nothing += 1,
            Some(mail) => match mailer.send(&mail) {
                Ok(()) => report.sent += 1,
                Err(e) => {
                    eprintln!("error: reminder for user {user} was not sent: {e:#}");
                    report.failed += 1;
                }
            },
        }
    }
    report
}

/// A calendar file with one event that repeats every day at the chosen hour, for learners
/// who would rather have their own calendar remind them.
pub fn calendar(hour: i64, site: &str) -> String {
    let stamp = chrono::DateTime::from_timestamp(paths::now(), 0).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
    let day = &stamp[..8];
    [
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//Lingua//Daily reading//EN".into(),
        "BEGIN:VEVENT".into(),
        format!("UID:lingua-daily-{hour}@lingua"),
        format!("DTSTAMP:{stamp}"),
        // No time zone: a "floating" time, which every calendar reads as local time.
        format!("DTSTART:{day}T{hour:02}0000"),
        "DURATION:PT15M".into(),
        "RRULE:FREQ=DAILY".into(),
        "SUMMARY:Read a little Latin".into(),
        format!("DESCRIPTION:Today's reading and review are waiting in Lingua: {site}"),
        format!("URL:{site}"),
        "BEGIN:VALARM".into(),
        "ACTION:DISPLAY".into(),
        "DESCRIPTION:Read a little Latin".into(),
        "TRIGGER:PT0M".into(),
        "END:VALARM".into(),
        "END:VEVENT".into(),
        "END:VCALENDAR".into(),
        String::new(),
    ]
    .join("\r\n")
}
