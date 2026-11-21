//! A small database interface for the learner's data, with two drivers: SQLite (local
//! development and tests) and Postgres (Supabase, for the web service).
//!
//! Queries are written once in a subset of SQL both understand, with `?1`, `?2`, ... placeholders.
//! By convention `?1` is always the user id in tables that belong to a learner.

use anyhow::{anyhow, bail, Context, Result};
use std::path::Path;
use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    I(i64),
    F(f64),
    T(String),
    Null,
    /// A user id: text in SQLite, uuid in Postgres.
    User(String),
}

impl From<i64> for Val {
    fn from(v: i64) -> Val {
        Val::I(v)
    }
}
impl From<usize> for Val {
    fn from(v: usize) -> Val {
        Val::I(v as i64)
    }
}
impl From<bool> for Val {
    fn from(v: bool) -> Val {
        Val::I(v as i64)
    }
}
impl From<f64> for Val {
    fn from(v: f64) -> Val {
        Val::F(v)
    }
}
impl From<&str> for Val {
    fn from(v: &str) -> Val {
        Val::T(v.to_string())
    }
}
impl From<String> for Val {
    fn from(v: String) -> Val {
        Val::T(v)
    }
}
impl From<&String> for Val {
    fn from(v: &String) -> Val {
        Val::T(v.clone())
    }
}
impl<T: Into<Val>> From<Option<T>> for Val {
    fn from(v: Option<T>) -> Val {
        v.map(Into::into).unwrap_or(Val::Null)
    }
}

/// Build a parameter list: `vals![a, b, c]`.
#[macro_export]
macro_rules! vals {
    ($($x:expr),* $(,)?) => { vec![$($crate::db::Val::from($x)),*] };
}

#[derive(Clone, Debug, Default)]
pub struct Row(pub Vec<Val>);

impl Row {
    pub fn i(&self, n: usize) -> i64 {
        match self.0.get(n) {
            Some(Val::I(v)) => *v,
            Some(Val::F(v)) => *v as i64,
            Some(Val::T(s)) => s.parse().unwrap_or(0),
            _ => 0,
        }
    }
    pub fn f(&self, n: usize) -> f64 {
        match self.0.get(n) {
            Some(Val::F(v)) => *v,
            Some(Val::I(v)) => *v as f64,
            Some(Val::T(s)) => s.parse().unwrap_or(0.0),
            _ => 0.0,
        }
    }
    pub fn s(&self, n: usize) -> String {
        match self.0.get(n) {
            Some(Val::T(s)) | Some(Val::User(s)) => s.clone(),
            Some(Val::I(v)) => v.to_string(),
            Some(Val::F(v)) => v.to_string(),
            _ => String::new(),
        }
    }
    pub fn opt_s(&self, n: usize) -> Option<String> {
        match self.0.get(n) {
            Some(Val::Null) | None => None,
            _ => Some(self.s(n)),
        }
    }
}

pub trait Db: Send {
    fn exec(&self, sql: &str, params: &[Val]) -> Result<u64>;
    fn query(&self, sql: &str, params: &[Val]) -> Result<Vec<Row>>;
    /// Run several statements with no parameters (schema setup, BEGIN/COMMIT).
    fn batch(&self, sql: &str) -> Result<()>;
}

// ---------------------------------------------------------------- SQLite

pub struct Sqlite {
    conn: Mutex<rusqlite::Connection>,
}

/// Learner tables. `user_id` is present so the same queries run on both drivers.
pub const SQLITE_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS prefs(user_id TEXT NOT NULL, key TEXT NOT NULL, value TEXT, PRIMARY KEY(user_id, key));
CREATE TABLE IF NOT EXISTS attempts(id INTEGER PRIMARY KEY, user_id TEXT NOT NULL, ts INTEGER, source TEXT, sentence_id INTEGER, mode TEXT,
    answer TEXT, score REAL, counted INTEGER, hints INTEGER, detail TEXT, tag TEXT);
CREATE INDEX IF NOT EXISTS attempts_user_ts ON attempts(user_id, ts);
CREATE TABLE IF NOT EXISTS skill_state(user_id TEXT NOT NULL, skill TEXT NOT NULL, ok REAL, bad REAL, last_ts INTEGER, PRIMARY KEY(user_id, skill));
CREATE TABLE IF NOT EXISTS skill_events(id INTEGER PRIMARY KEY, user_id TEXT NOT NULL, ts INTEGER, skill TEXT, credit REAL);
CREATE TABLE IF NOT EXISTS lemma_state(user_id TEXT NOT NULL, lemma TEXT NOT NULL, due INTEGER, ivl INTEGER, lapses INTEGER, reps INTEGER,
    state INTEGER, stability REAL, difficulty REAL, last_ts INTEGER, PRIMARY KEY(user_id, lemma));
CREATE TABLE IF NOT EXISTS review(user_id TEXT NOT NULL, source TEXT NOT NULL, sentence_id INTEGER NOT NULL, due INTEGER, ivl INTEGER,
    lapses INTEGER, reps INTEGER, state INTEGER, stability REAL, difficulty REAL, last_ts INTEGER, PRIMARY KEY(user_id, source, sentence_id));
CREATE TABLE IF NOT EXISTS generated(id INTEGER PRIMARY KEY, user_id TEXT NOT NULL, ts INTEGER, topic TEXT, text TEXT, translation TEXT, note TEXT,
    skills TEXT, tokens TEXT, difficulty REAL);
CREATE TABLE IF NOT EXISTS bookmarks(user_id TEXT NOT NULL, book_id INTEGER NOT NULL, sentence_id INTEGER, PRIMARY KEY(user_id, book_id));
CREATE TABLE IF NOT EXISTS probes(id INTEGER PRIMARY KEY, user_id TEXT NOT NULL, ts INTEGER, skill TEXT, correct INTEGER);
CREATE TABLE IF NOT EXISTS vocab(user_id TEXT NOT NULL, lemma TEXT NOT NULL, seen INTEGER, ok REAL, last_ts INTEGER, PRIMARY KEY(user_id, lemma));
CREATE TABLE IF NOT EXISTS rereads(user_id TEXT NOT NULL, book_id INTEGER NOT NULL, first_id INTEGER NOT NULL, last_id INTEGER, due INTEGER, stage INTEGER,
    PRIMARY KEY(user_id, book_id, first_id));
CREATE TABLE IF NOT EXISTS sessions(user_id TEXT PRIMARY KEY, state TEXT, updated INTEGER);
CREATE TABLE IF NOT EXISTS gloss_cache(lemma TEXT PRIMARY KEY, gloss TEXT);
CREATE TABLE IF NOT EXISTS question_cache(key TEXT PRIMARY KEY, questions TEXT);
CREATE TABLE IF NOT EXISTS tutor_log(id INTEGER PRIMARY KEY, user_id TEXT NOT NULL, ts INTEGER, question TEXT, answer TEXT, cited INTEGER, helpful INTEGER);
";

impl Sqlite {
    pub fn open(path: &Path) -> Result<Sqlite> {
        let conn = if path.as_os_str() == ":memory:" { rusqlite::Connection::open_in_memory()? } else { rusqlite::Connection::open(path)? };
        let _ = conn.busy_timeout(std::time::Duration::from_secs(10));
        if path.as_os_str() != ":memory:" {
            let _ = conn.execute_batch("PRAGMA journal_mode=WAL;");
        }
        migrate_legacy(&conn)?;
        conn.execute_batch(SQLITE_SCHEMA)?;
        Ok(Sqlite { conn: Mutex::new(conn) })
    }
}

/// Databases written by the first release have no `user_id` column. They are carried over
/// under the local user so no progress is lost.
fn migrate_legacy(conn: &rusqlite::Connection) -> Result<()> {
    let has = |table: &str, col: &str| -> bool {
        conn.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name='{col}'")).and_then(|mut s| s.exists([])).unwrap_or(false)
    };
    if !has("prefs", "key") || has("prefs", "user_id") {
        return Ok(());
    }
    let u = crate::store::LOCAL_USER;
    let tag = if has("attempts", "tag") { "tag" } else { "NULL" };
    conn.execute_batch(&format!(
        "BEGIN;
         ALTER TABLE prefs RENAME TO old_prefs; ALTER TABLE attempts RENAME TO old_attempts; ALTER TABLE skill_state RENAME TO old_skill_state;
         ALTER TABLE skill_events RENAME TO old_skill_events; ALTER TABLE lemma_state RENAME TO old_lemma_state; ALTER TABLE review RENAME TO old_review;
         ALTER TABLE generated RENAME TO old_generated; ALTER TABLE bookmarks RENAME TO old_bookmarks; ALTER TABLE probes RENAME TO old_probes;
         ALTER TABLE vocab RENAME TO old_vocab;
         {SQLITE_SCHEMA}
         INSERT INTO prefs SELECT '{u}', key, value FROM old_prefs;
         INSERT INTO attempts SELECT id, '{u}', ts, source, sentence_id, mode, answer, score, counted, hints, detail, {tag} FROM old_attempts;
         INSERT INTO skill_state SELECT '{u}', skill, ok, bad, last_ts FROM old_skill_state;
         INSERT INTO skill_events SELECT id, '{u}', ts, skill, credit FROM old_skill_events;
         INSERT INTO lemma_state SELECT '{u}', lemma, due, CASE box WHEN 0 THEN 1 WHEN 1 THEN 3 WHEN 2 THEN 7 WHEN 3 THEN 16 WHEN 4 THEN 35 ELSE 90 END,
             lapses, box, 2, CASE box WHEN 0 THEN 1.0 WHEN 1 THEN 3.0 WHEN 2 THEN 7.0 WHEN 3 THEN 16.0 WHEN 4 THEN 35.0 ELSE 90.0 END, 5.0, last_ts FROM old_lemma_state;
         INSERT INTO review SELECT '{u}', source, sentence_id, due, interval, 0, 1, 2, interval * 1.0, 5.0, due - interval * 86400 FROM old_review;
         INSERT INTO generated SELECT id, '{u}', ts, topic, text, translation, note, skills, tokens, difficulty FROM old_generated;
         INSERT INTO bookmarks SELECT '{u}', book_id, sentence_id FROM old_bookmarks;
         INSERT INTO probes SELECT id, '{u}', ts, skill, correct FROM old_probes;
         INSERT INTO vocab SELECT '{u}', lemma, seen, ok, last_ts FROM old_vocab;
         DROP TABLE old_prefs; DROP TABLE old_attempts; DROP TABLE old_skill_state; DROP TABLE old_skill_events; DROP TABLE old_lemma_state;
         DROP TABLE old_review; DROP TABLE old_generated; DROP TABLE old_bookmarks; DROP TABLE old_probes; DROP TABLE old_vocab;
         COMMIT;"
    ))
    .context("carrying over the earlier database")?;
    Ok(())
}

fn sqlite_params(params: &[Val]) -> Vec<rusqlite::types::Value> {
    use rusqlite::types::Value as V;
    params
        .iter()
        .map(|p| match p {
            Val::I(v) => V::Integer(*v),
            Val::F(v) => V::Real(*v),
            Val::T(s) | Val::User(s) => V::Text(s.clone()),
            Val::Null => V::Null,
        })
        .collect()
}

impl Db for Sqlite {
    fn exec(&self, sql: &str, params: &[Val]) -> Result<u64> {
        let conn = self.conn.lock().unwrap();
        let n = conn.execute(sql, rusqlite::params_from_iter(sqlite_params(params))).with_context(|| format!("running: {sql}"))?;
        Ok(n as u64)
    }

    fn query(&self, sql: &str, params: &[Val]) -> Result<Vec<Row>> {
        use rusqlite::types::ValueRef as R;
        let conn = self.conn.lock().unwrap();
        let mut st = conn.prepare(sql).with_context(|| format!("preparing: {sql}"))?;
        let n = st.column_count();
        let mut rows = st.query(rusqlite::params_from_iter(sqlite_params(params)))?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let mut row = Vec::with_capacity(n);
            for i in 0..n {
                row.push(match r.get_ref(i)? {
                    R::Null => Val::Null,
                    R::Integer(v) => Val::I(v),
                    R::Real(v) => Val::F(v),
                    R::Text(t) => Val::T(String::from_utf8_lossy(t).into_owned()),
                    R::Blob(_) => Val::Null,
                });
            }
            out.push(Row(row));
        }
        Ok(out)
    }

    fn batch(&self, sql: &str) -> Result<()> {
        self.conn.lock().unwrap().execute_batch(sql)?;
        Ok(())
    }
}

// ---------------------------------------------------------------- Postgres

pub type PgPool = r2d2::Pool<r2d2_postgres::PostgresConnectionManager<postgres_native_tls::MakeTlsConnector>>;
type PgConn = r2d2::PooledConnection<r2d2_postgres::PostgresConnectionManager<postgres_native_tls::MakeTlsConnector>>;

/// Connect to Postgres. The server's certificate is checked against `ca_cert` when one is
/// given (Supabase publishes one for each project), and otherwise against the system's
/// trusted roots. `insecure` turns the check off, for a database on a network you trust.
pub fn pg_pool(url: &str, ca_cert: Option<&Path>, insecure: bool, size: u32) -> Result<PgPool> {
    let mut tls = native_tls::TlsConnector::builder();
    if let Some(p) = ca_cert {
        let pem = std::fs::read(p).with_context(|| format!("reading {}", p.display()))?;
        tls.add_root_certificate(native_tls::Certificate::from_pem(&pem)?);
    }
    if insecure {
        tls.danger_accept_invalid_certs(true);
        tls.danger_accept_invalid_hostnames(true);
    }
    let connector = postgres_native_tls::MakeTlsConnector::new(tls.build()?);
    let config: postgres::Config = url.parse().context("DATABASE_URL is not a valid Postgres connection string")?;
    // One direct attempt first: the pool only reports that it timed out, which hides whether
    // the address, the certificate or the password was wrong. The error names no secrets.
    if let Err(e) = config.connect(connector.clone()) {
        let host = config.get_hosts().first().map(|h| format!("{h:?}")).unwrap_or_default();
        let detail = match e.as_db_error() {
            Some(db) => format!("{} ({})", db.message(), db.code().code()),
            None => {
                let mut s = e.to_string();
                let mut src = std::error::Error::source(&e);
                while let Some(inner) = src {
                    s = format!("{s}: {inner}");
                    src = inner.source();
                }
                s
            }
        };
        anyhow::bail!("could not reach Postgres at {host} as user {:?}: {detail}", config.get_user().unwrap_or(""));
    }
    let manager = r2d2_postgres::PostgresConnectionManager::new(config, connector);
    r2d2::Pool::builder()
        .max_size(size)
        .min_idle(Some(1))
        .connection_timeout(std::time::Duration::from_secs(15))
        .build(manager)
        .context("connecting to Postgres")
}

pub struct Pg {
    conn: Mutex<PgConn>,
}

impl Pg {
    pub fn new(pool: &PgPool) -> Result<Pg> {
        Ok(Pg { conn: Mutex::new(pool.get().context("no database connection available")?) })
    }
}

/// `?N` placeholders become `$N`.
fn to_pg(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            quoted = !quoted;
        }
        if c == '?' && !quoted && chars.peek().map(|d| d.is_ascii_digit()).unwrap_or(false) {
            out.push('$');
        } else {
            out.push(c);
        }
    }
    out
}

impl postgres::types::ToSql for Val {
    fn to_sql(
        &self,
        ty: &postgres::types::Type,
        out: &mut postgres::types::private::BytesMut,
    ) -> std::result::Result<postgres::types::IsNull, Box<dyn std::error::Error + Sync + Send>> {
        use postgres::types::{IsNull, Type};
        let mismatch = || -> Box<dyn std::error::Error + Sync + Send> { format!("cannot send {self:?} as {ty}").into() };
        match self {
            Val::Null => Ok(IsNull::Yes),
            Val::I(v) => match *ty {
                Type::INT8 => v.to_sql(ty, out),
                Type::INT4 => (*v as i32).to_sql(ty, out),
                Type::INT2 => (*v as i16).to_sql(ty, out),
                Type::FLOAT8 => (*v as f64).to_sql(ty, out),
                Type::FLOAT4 => (*v as f32).to_sql(ty, out),
                Type::BOOL => (*v != 0).to_sql(ty, out),
                Type::TEXT | Type::VARCHAR => v.to_string().to_sql(ty, out),
                _ => Err(mismatch()),
            },
            Val::F(v) => match *ty {
                Type::FLOAT8 => v.to_sql(ty, out),
                Type::FLOAT4 => (*v as f32).to_sql(ty, out),
                Type::INT8 => (*v as i64).to_sql(ty, out),
                Type::INT4 => (*v as i32).to_sql(ty, out),
                _ => Err(mismatch()),
            },
            Val::T(s) | Val::User(s) => match *ty {
                Type::UUID => uuid::Uuid::parse_str(s)?.to_sql(ty, out),
                Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => s.as_str().to_sql(ty, out),
                _ => Err(mismatch()),
            },
        }
    }
    fn accepts(_ty: &postgres::types::Type) -> bool {
        true
    }
    postgres::types::to_sql_checked!();
}

fn pg_params(params: &[Val]) -> Vec<&(dyn postgres::types::ToSql + Sync)> {
    params.iter().map(|p| p as &(dyn postgres::types::ToSql + Sync)).collect()
}

fn pg_value(row: &postgres::Row, i: usize) -> Result<Val> {
    use postgres::types::Type;
    let ty = row.columns()[i].type_().clone();
    Ok(match ty {
        Type::INT8 => row.try_get::<_, Option<i64>>(i)?.map(Val::I),
        Type::INT4 => row.try_get::<_, Option<i32>>(i)?.map(|v| Val::I(v as i64)),
        Type::INT2 => row.try_get::<_, Option<i16>>(i)?.map(|v| Val::I(v as i64)),
        Type::FLOAT8 => row.try_get::<_, Option<f64>>(i)?.map(Val::F),
        Type::FLOAT4 => row.try_get::<_, Option<f32>>(i)?.map(|v| Val::F(v as f64)),
        Type::BOOL => row.try_get::<_, Option<bool>>(i)?.map(|v| Val::I(v as i64)),
        Type::UUID => row.try_get::<_, Option<uuid::Uuid>>(i)?.map(|v| Val::T(v.to_string())),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME => row.try_get::<_, Option<String>>(i)?.map(Val::T),
        other => bail!("column {} has unsupported type {other}; cast it in the query", row.columns()[i].name()),
    }
    .unwrap_or(Val::Null))
}

impl Db for Pg {
    fn exec(&self, sql: &str, params: &[Val]) -> Result<u64> {
        let mut conn = self.conn.lock().unwrap();
        conn.execute(to_pg(sql).as_str(), &pg_params(params)).map_err(|e| anyhow!("database error: {e} (in: {sql})"))
    }

    fn query(&self, sql: &str, params: &[Val]) -> Result<Vec<Row>> {
        let mut conn = self.conn.lock().unwrap();
        let rows = conn.query(to_pg(sql).as_str(), &pg_params(params)).map_err(|e| anyhow!("database error: {e} (in: {sql})"))?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            let mut row = Vec::with_capacity(r.len());
            for i in 0..r.len() {
                row.push(pg_value(r, i)?);
            }
            out.push(Row(row));
        }
        Ok(out)
    }

    fn batch(&self, sql: &str) -> Result<()> {
        self.conn.lock().unwrap().batch_execute(sql).map_err(|e| anyhow!("database error: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_translated_outside_strings() {
        assert_eq!(to_pg("SELECT a FROM t WHERE u=?1 AND b=?12 AND c='what?1'"), "SELECT a FROM t WHERE u=$1 AND b=$12 AND c='what?1'");
    }

    #[test]
    fn sqlite_round_trip() {
        let db = Sqlite::open(Path::new(":memory:")).unwrap();
        db.exec("INSERT INTO prefs(user_id, key, value) VALUES(?1, ?2, ?3)", &vals!["u", "k", "v"]).unwrap();
        let rows = db.query("SELECT value, 3, 1.5, NULL FROM prefs WHERE user_id=?1", &vals!["u"]).unwrap();
        assert_eq!(rows[0].s(0), "v");
        assert_eq!(rows[0].i(1), 3);
        assert_eq!(rows[0].f(2), 1.5);
        assert_eq!(rows[0].opt_s(3), None);
    }
}
