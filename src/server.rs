//! The web service: a JSON API over the tutor, with sign-in checked against Supabase Auth
//! and each learner's data kept in Supabase Postgres. `--dev` runs it on the local SQLite
//! file with no sign-in, for development.

use crate::ai::Ai;
use crate::config::Config;
use crate::db::{self, PgPool};
use crate::engine::{Action, Done, Engine, Job, State as Tutor};
use crate::paths;
use crate::store::{ScopeItem, Store, LOCAL_USER};
use anyhow::{anyhow, bail, Context, Result};
use axum::extract::{FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------- errors

pub struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> ApiError {
        ApiError { status, message: message.into() }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({"error": self.message}))).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(e: anyhow::Error) -> ApiError {
        // The detail goes to the log; the learner gets a plain message.
        eprintln!("error: {e:#}");
        ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong on the server. Please try again.")
    }
}

type Api<T> = std::result::Result<T, ApiError>;

// ---------------------------------------------------------------- sign-in

/// How requests are tied to a learner.
pub enum Auth {
    /// No sign-in: every request is the local user. Development only.
    Dev,
    Supabase(Supabase),
}

pub struct Supabase {
    /// `https://<project>.supabase.co/auth/v1`
    issuer: String,
    /// Legacy projects sign with a shared secret; current ones publish keys instead.
    secret: Option<String>,
    keys: Mutex<(Option<JwkSet>, Option<Instant>)>,
    /// When set, only these addresses may use the service.
    allowed: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    is_anonymous: bool,
    #[serde(default)]
    user_metadata: Value,
}

impl Supabase {
    pub fn new(url: &str, secret: Option<String>, allowed: Option<Vec<String>>) -> Supabase {
        Supabase {
            issuer: format!("{}/auth/v1", url.trim_end_matches('/')),
            secret: secret.filter(|s| !s.is_empty()),
            keys: Mutex::new((None, None)),
            allowed: allowed.map(|v| v.into_iter().map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()).collect()),
        }
    }

    #[cfg(test)]
    pub fn with_keys(self, set: JwkSet) -> Supabase {
        *self.keys.lock().unwrap() = (Some(set), Some(Instant::now()));
        self
    }

    fn fetch_keys(&self) -> Result<JwkSet> {
        let url = format!("{}/.well-known/jwks.json", self.issuer);
        let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).build().into();
        let text = agent.get(&url).call().context("fetching the sign-in keys")?.body_mut().read_to_string()?;
        serde_json::from_str(&text).context("reading the sign-in keys")
    }

    /// The published key with this id. Keys are cached, and fetched again (at most once a
    /// minute) when a token names one that is not known, which is how key rotation shows up.
    fn key(&self, kid: &str) -> Result<DecodingKey> {
        let find = |set: &JwkSet| set.find(kid).map(DecodingKey::from_jwk);
        let (stale, known) = {
            let k = self.keys.lock().unwrap();
            (k.1.map(|t| t.elapsed() > Duration::from_secs(60)).unwrap_or(true), k.0.as_ref().and_then(find))
        };
        if let Some(key) = known {
            return Ok(key?);
        }
        if !stale {
            bail!("unknown signing key");
        }
        // Note the attempt first, so a failing key server is asked at most once a minute.
        self.keys.lock().unwrap().1 = Some(Instant::now());
        let set = self.fetch_keys()?;
        let key = find(&set);
        *self.keys.lock().unwrap() = (Some(set), Some(Instant::now()));
        Ok(key.ok_or_else(|| anyhow!("unknown signing key"))??)
    }

    /// Check an access token and return who it belongs to. This may fetch keys, so it blocks.
    pub fn verify(&self, token: &str) -> Result<User> {
        let head = jsonwebtoken::decode_header(token)?;
        let key = match head.alg {
            Algorithm::HS256 => DecodingKey::from_secret(self.secret.as_deref().ok_or_else(|| anyhow!("shared-secret tokens are not accepted"))?.as_bytes()),
            Algorithm::ES256 | Algorithm::RS256 | Algorithm::EdDSA => self.key(head.kid.as_deref().ok_or_else(|| anyhow!("token has no key id"))?)?,
            other => bail!("unsupported algorithm {other:?}"),
        };
        let mut v = Validation::new(head.alg);
        v.set_audience(&["authenticated"]);
        v.set_issuer(&[&self.issuer]);
        v.set_required_spec_claims(&["exp", "sub", "aud", "iss"]);
        let claims = jsonwebtoken::decode::<Claims>(token, &key, &v)?.claims;
        if claims.is_anonymous {
            bail!("anonymous sessions are not accepted");
        }
        uuid::Uuid::parse_str(&claims.sub).context("subject is not a user id")?;
        // Supabase records whether the address was confirmed (by a link, a code or the
        // sign-in provider). The allow-list only trusts addresses that were.
        let verified = claims.user_metadata["email_verified"].as_bool().unwrap_or(false);
        Ok(User { id: claims.sub, email: claims.email, email_verified: verified })
    }

    fn permitted(&self, user: &User) -> bool {
        match &self.allowed {
            None => true,
            Some(list) => user.email_verified && user.email.as_ref().map(|e| list.contains(&e.to_lowercase())).unwrap_or(false),
        }
    }
}

#[derive(Clone, Debug)]
pub struct User {
    pub id: String,
    pub email: Option<String>,
    pub email_verified: bool,
}

/// The signed-in learner and their clock.
pub struct Ctx {
    pub user: User,
    /// Seconds east of UTC, from the `x-tz-offset` header (minutes).
    pub tz: Option<i64>,
}

impl FromRequestParts<Arc<App>> for Ctx {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &Arc<App>) -> Api<Ctx> {
        let tz = parts.headers.get("x-tz-offset").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i64>().ok()).map(|m| m.clamp(-14 * 60, 14 * 60) * 60);
        let user = match &app.auth {
            Auth::Dev => User { id: app.dev_user.clone(), email: None, email_verified: false },
            Auth::Supabase(_) => {
                let token = parts
                    .headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
                    .map(str::to_string)
                    .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "Sign in to continue."))?;
                let app2 = app.clone();
                let checked = tokio::task::spawn_blocking(move || match &app2.auth {
                    Auth::Supabase(s) => s.verify(&token).map(|u| (s.permitted(&u), u)),
                    Auth::Dev => unreachable!(),
                })
                .await
                .map_err(|e| anyhow!(e))?;
                match checked {
                    Ok((true, user)) => user,
                    Ok((false, u)) => {
                        eprintln!("refused: user {} is not on the allow-list (or its email is unconfirmed)", u.id);
                        return Err(ApiError::new(StatusCode::FORBIDDEN, "This account has not been given access to Lingua."));
                    }
                    Err(e) => {
                        eprintln!("refused: bad token: {e}");
                        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "Your session has expired. Sign in again."));
                    }
                }
            }
        };
        Ok(Ctx { user, tz })
    }
}

// ---------------------------------------------------------------- application state

pub enum Backend {
    Sqlite(PathBuf),
    Postgres(PgPool),
}

pub struct App {
    pub corpus: PathBuf,
    pub backend: Backend,
    pub ai: Option<Ai>,
    pub auth: Auth,
    pub dev_user: String,
    /// One lock per learner, so two requests never rewrite the same saved state at once.
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Recent model calls per learner, to stop a burst within a minute. The daily
    /// allowance itself is kept with the learner's data, so it survives restarts.
    recent: Mutex<HashMap<String, Vec<Instant>>>,
    pub daily_calls: u32,
    pub per_minute: usize,
    /// Fixed by tests; random otherwise.
    pub probe_rate: Option<f64>,
    /// For tests only: the tutor "answers" every question with this text, streamed word by
    /// word, without calling a model. Set with `LINGUA_TUTOR_STUB`.
    pub tutor_stub: Option<String>,
    /// For tests only: answers are "graded" without calling a model. The score is the first
    /// number in the answer, or 90. Set with `LINGUA_GRADE_STUB`.
    pub grade_stub: bool,
    /// How reminders are sent; `None` when no mail service is configured.
    pub mailer: Option<crate::remind::Mailer>,
    /// What a caller must present to have the reminders sent (`REMINDER_SECRET`).
    pub reminder_secret: Option<String>,
    /// The web app's address, for the link in a reminder (`SITE_URL`).
    pub site: String,
}

impl App {
    pub fn new(corpus: PathBuf, backend: Backend, ai: Option<Ai>, auth: Auth) -> App {
        App { corpus, backend, ai, auth, dev_user: LOCAL_USER.into(), locks: Mutex::new(HashMap::new()), recent: Mutex::new(HashMap::new()), daily_calls: 100, per_minute: 20, probe_rate: None, tutor_stub: None, grade_stub: false, mailer: None, reminder_secret: None, site: "http://localhost:3000".into() }
    }

    fn lock_for(&self, user: &str) -> Arc<tokio::sync::Mutex<()>> {
        self.locks.lock().unwrap().entry(user.to_string()).or_default().clone()
    }

    fn store(&self, ctx_user: &str, tz: Option<i64>) -> Result<Store> {
        let db: Box<dyn db::Db> = match &self.backend {
            Backend::Sqlite(path) => Box::new(db::Sqlite::open(path)?),
            Backend::Postgres(pool) => Box::new(db::Pg::new(pool)?),
        };
        let mut store = Store::with_db(&self.corpus, db, ctx_user)?;
        store.tz_offset = tz;
        Ok(store)
    }

    /// Whether answers can be checked: by the model, or by the stand-in the tests use.
    fn model_on(&self) -> bool {
        self.ai.is_some() || self.grade_stub
    }

    fn tutor_on(&self) -> bool {
        self.ai.is_some() || self.tutor_stub.is_some()
    }

    /// False when this learner has made too many model requests in the last minute.
    pub fn not_too_fast(&self, user: &str) -> bool {
        let mut recent = self.recent.lock().unwrap();
        let times = recent.entry(user.to_string()).or_default();
        times.retain(|t| t.elapsed() < Duration::from_secs(60));
        if times.len() >= self.per_minute {
            return false;
        }
        times.push(Instant::now());
        true
    }
}

/// Run `f` with the learner's store and tutor, one request at a time per learner.
///
/// The lock is taken here but owned by the blocking work, so it is held until that work
/// has finished even if the request that asked for it is dropped half-way.
async fn with_tutor<T: Send + 'static>(
    app: &Arc<App>,
    user: &str,
    tz: Option<i64>,
    f: impl FnOnce(&Engine, &mut Tutor) -> Result<T> + Send + 'static,
) -> Api<T> {
    let guard = app.lock_for(user).lock_owned().await;
    let (app, user) = (app.clone(), user.to_string());
    let out = tokio::task::spawn_blocking(move || -> Result<T> {
        let _guard = guard;
        let store = app.store(&user, tz)?;
        let mut engine = Engine::new(&store, app.model_on());
        if let Some(r) = app.probe_rate {
            engine.probe_rate = r;
        }
        let mut st = Tutor::load(&store);
        // A failed read must not be mistaken for "nothing saved" and written back.
        if store.failed() {
            bail!("the learner's data could not be read");
        }
        let before = serde_json::to_string(&st)?;
        engine.expire(&mut st);
        let out = f(&engine, &mut st)?;
        if store.failed() {
            bail!("the learner's data could not be read");
        }
        if serde_json::to_string(&st)? != before {
            st.save(&store)?;
        }
        Ok(out)
    })
    .await
    .map_err(|e| anyhow!("task failed: {e}"))??;
    Ok(out)
}

/// Run a job for the model and fold the result into the learner's state. This runs as its
/// own task, so it finishes and is saved even if the request that started it goes away.
fn finish_job(app: Arc<App>, user: String, tz: Option<i64>, job: Job) -> tokio::task::JoinHandle<Api<Value>> {
    tokio::spawn(async move {
        let ai = app.ai.clone();
        if ai.is_none() && !app.grade_stub {
            return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "The tutor's model is not configured."));
        }
        let done: Done = match tokio::task::spawn_blocking(move || match ai {
            Some(ai) => job.run(&ai),
            None => job.stub(),
        })
        .await
        {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: a model job for user {user} failed to run: {e}");
                return Err(anyhow!("task failed: {e}").into());
            }
        };
        with_tutor(&app, &user, tz, move |engine, st| {
            engine.complete(st, done);
            Ok(engine.view(st))
        })
        .await
    })
}

// ---------------------------------------------------------------- handlers

async fn health() -> Json<Value> {
    Json(json!({"ok": true, "name": "lingua", "version": env!("CARGO_PKG_VERSION")}))
}

async fn config(State(app): State<Arc<App>>) -> Json<Value> {
    Json(json!({"auth": if matches!(app.auth, Auth::Dev) { "dev" } else { "supabase" }, "ai": app.model_on()}))
}

async fn me(ctx: Ctx) -> Json<Value> {
    Json(json!({"id": ctx.user.id, "email": ctx.user.email}))
}

async fn today(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, |e, st| {
            let v = e.today(st);
            st.notice = None;
            Ok(v)
        })
        .await?,
    ))
}

async fn state(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(with_tutor(&app, &ctx.user.id, ctx.tz, |e, st| Ok(e.view(st))).await?))
}

async fn action(State(app): State<Arc<App>>, ctx: Ctx, Json(action): Json<Action>) -> Api<Json<Value>> {
    let (app2, user) = (app.clone(), ctx.user.id.clone());
    // The action, and the checks on the allowance if it needs the model, happen together.
    let (job, view, refused) = with_tutor(&app, &ctx.user.id, ctx.tz, move |e, st| {
        let job = e.act(st, action)?;
        let Some(job) = job else { return Ok((None, e.view(st), None)) };
        let fast = app2.not_too_fast(&user);
        if !fast || !e.store.spend(app2.daily_calls) {
            e.refuse(st, &job);
            return Ok((None, e.view(st), Some(fast)));
        }
        Ok((Some(job), e.view(st), None))
    })
    .await?;
    if let Some(fast) = refused {
        let message = if fast {
            "Today's allowance of tutor requests is used up. It resets tomorrow; reading on needs none."
        } else {
            "That is a lot of requests in one minute. Wait a moment and try again."
        };
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, message));
    }
    let Some(job) = job else { return Ok(Json(view)) };
    let background = job.background();
    let task = finish_job(app.clone(), ctx.user.id.clone(), ctx.tz, job);
    if background {
        return Ok(Json(view));
    }
    Ok(Json(task.await.map_err(|e| anyhow!("task failed: {e}"))??))
}

async fn words(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| Ok(e.words())).await?))
}

#[derive(Deserialize)]
struct LemmaBody {
    lemma: String,
}

async fn word_known(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<LemmaBody>) -> Api<Json<Value>> {
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, move |e, _| {
            e.store.mark_known(&b.lemma)?;
            Ok(e.words())
        })
        .await?,
    ))
}

async fn skills(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| Ok(e.skills())).await?))
}

#[derive(Deserialize)]
struct ToggleBody {
    id: String,
    /// "focus", "avoid" or "clear".
    list: String,
}

async fn skill_toggle(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<ToggleBody>) -> Api<Json<Value>> {
    if !matches!(b.list.as_str(), "focus" | "avoid" | "clear") {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "list must be focus, avoid or clear"));
    }
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, move |e, _| {
            if e.toggle_skill(&b.id, &b.list).is_err() {
                return Ok(None);
            }
            Ok(Some(e.skills()))
        })
        .await?
        .ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "unknown skill"))?,
    ))
}

async fn skills_clear(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| {
            e.store.set_focus(&[])?;
            e.store.set_avoid(&[])?;
            Ok(e.skills())
        })
        .await?,
    ))
}

async fn books(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| Ok(e.books())).await?))
}

#[derive(Deserialize)]
struct ScopeBody {
    items: Vec<ScopeItem>,
}

async fn scope(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<ScopeBody>) -> Api<Json<Value>> {
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, move |e, _| {
            e.set_scope(b.items)?;
            Ok(e.books())
        })
        .await?,
    ))
}

#[derive(Deserialize)]
struct BookBody {
    book_id: i64,
}

async fn book_restart(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<BookBody>) -> Api<Json<Value>> {
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, move |e, _| {
            e.store.clear_bookmark(b.book_id)?;
            Ok(e.books())
        })
        .await?,
    ))
}

async fn progress(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| Ok(e.progress())).await?))
}

/// The settings, with what only the server knows: whether reminders can be sent at all.
fn with_server_settings(app: &App, mut v: Value) -> Value {
    v["reminder"]["available"] = json!(app.mailer.is_some());
    v
}

async fn settings(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    let v = with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| Ok(e.settings())).await?;
    Ok(Json(with_server_settings(&app, v)))
}

async fn set_settings(State(app): State<Arc<App>>, ctx: Ctx, Json(mut v): Json<Value>) -> Api<Json<Value>> {
    let (user, tz) = (ctx.user.id.clone(), ctx.tz);
    if v["reminder"].is_object() {
        // Where and when to send it come from the sign-in and the browser's clock, so a
        // reminder can only ever go to the learner's own address.
        match (&ctx.user.email, v["reminder"]["on"].as_bool()) {
            (None, Some(true)) => return Err(ApiError::new(StatusCode::BAD_REQUEST, "A reminder needs an email address, and this account has none.")),
            (email, _) => v["reminder"]["email"] = json!(email.clone().unwrap_or_default()),
        }
        v["reminder"]["tz"] = json!(tz.unwrap_or(0));
    }
    with_tutor(&app, &user, tz, move |e, _| e.set_settings(&v)).await?;
    // Settings are read when the tutor is built, so answer from a fresh one.
    let v = with_tutor(&app, &user, tz, |e, _| Ok(e.settings())).await?;
    Ok(Json(with_server_settings(&app, v)))
}

async fn grammar(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(with_tutor(&app, &ctx.user.id, ctx.tz, |e, _| Ok(e.grammar())).await?))
}

#[derive(Deserialize)]
struct HourQuery {
    hour: Option<i64>,
}

/// A calendar file with a daily event at the chosen hour.
async fn reminder_calendar(State(app): State<Arc<App>>, _ctx: Ctx, axum::extract::Query(q): axum::extract::Query<HourQuery>) -> impl IntoResponse {
    let body = crate::remind::calendar(q.hour.unwrap_or(18).clamp(0, 23), &app.site);
    ([(header::CONTENT_TYPE, "text/calendar; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"lingua-daily.ics\"")], body)
}

/// True when two strings are equal, taking the same time whatever they hold.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Send the reminders due this hour. Called by a scheduled job, not by a learner: it takes
/// the shared secret instead of a sign-in.
async fn reminders_run(State(app): State<Arc<App>>, headers: HeaderMap) -> Api<Json<Value>> {
    let given = headers.get("x-reminder-secret").and_then(|v| v.to_str().ok()).unwrap_or("");
    let allowed = app.reminder_secret.as_deref().map(|s| same_secret(s, given)).unwrap_or(false);
    if !allowed {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "Not allowed."));
    }
    let Some(mailer) = app.mailer.clone() else { return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "No mail service is configured.")) };
    let app2 = app.clone();
    let report = tokio::task::spawn_blocking(move || -> Result<crate::remind::Report> {
        // Every learner's reminder, read across accounts: the only query that is not one learner's own.
        let db: Box<dyn db::Db> = match &app2.backend {
            Backend::Sqlite(path) => Box::new(db::Sqlite::open(path)?),
            Backend::Postgres(pool) => Box::new(db::Pg::new(pool)?),
        };
        let rows = db.query("SELECT user_id, value FROM prefs WHERE key = 'reminder'", &[])?;
        drop(db);
        let learners = rows.iter().filter_map(|r| Some((r.s(0), serde_json::from_str::<crate::remind::Reminder>(&r.s(1)).ok()?))).collect();
        Ok(crate::remind::run(learners, paths::now(), &mailer, &app2.site, |user, tz| app2.store(user, Some(tz))))
    })
    .await
    .map_err(|e| anyhow!("task failed: {e}"))??;
    eprintln!("reminders: {report:?}");
    Ok(Json(json!(report)))
}

async fn tutor_view(app: &Arc<App>, ctx: &Ctx) -> Api<Json<Value>> {
    let (on, limit) = (app.tutor_on(), app.daily_calls);
    Ok(Json(with_tutor(app, &ctx.user.id, ctx.tz, move |e, st| Ok(crate::tutor::view(e.store, st, on, limit.saturating_sub(e.store.calls_today())))).await?))
}

async fn tutor(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    tutor_view(&app, &ctx).await
}

#[derive(Deserialize)]
struct QuestionBody {
    question: String,
    /// True when it is asked from the tutor's own page, where a fuller answer is wanted.
    #[serde(default)]
    page: bool,
}

/// Check a question can be asked and gather its evidence, with the learner's data at hand.
async fn tutor_prepare(app: &Arc<App>, ctx: &Ctx, question: &str, at_length: bool) -> Api<crate::tutor::Prepared> {
    if question.is_empty() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, "Ask a question first."));
    }
    if !app.tutor_on() {
        return Err(ApiError::new(StatusCode::SERVICE_UNAVAILABLE, "The tutor needs the model, which is not configured on this server."));
    }
    if !app.not_too_fast(&ctx.user.id) {
        return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, "That is a lot of questions in one minute. Wait a moment and try again."));
    }
    let (q, limit) = (question.to_string(), app.daily_calls);
    let prepared = with_tutor(app, &ctx.user.id, ctx.tz, move |e, st| Ok(e.store.spend(limit).then(|| crate::tutor::prepare(e.store, st, &q, at_length)))).await?;
    prepared.ok_or_else(|| ApiError::new(StatusCode::TOO_MANY_REQUESTS, "Today's allowance of tutor requests is used up. It resets tomorrow."))
}

/// Produce the answer, handing each piece to `on_text` as it arrives. `on_text` returns
/// false when nobody is listening any more. This blocks, so it runs off the request thread.
fn tutor_answer(app: &App, system: &str, messages: &[(String, String)], mut on_text: impl FnMut(&str) -> bool) -> Result<String> {
    if let Some(stub) = &app.tutor_stub {
        // A real answer takes a moment to start; the stand-in does too, so the wait is seen.
        std::thread::sleep(Duration::from_millis(500));
        for word in stub.split_inclusive(' ') {
            if !on_text(word) {
                break;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        return Ok(stub.clone());
    }
    let ai = app.ai.as_ref().ok_or_else(|| anyhow!("the model is not configured"))?;
    ai.converse_stream(system, messages, on_text)
}

/// Add a finished answer to the conversation and return the conversation.
async fn tutor_record(app: &Arc<App>, user: &str, tz: Option<i64>, question: String, answer: String, prepared: crate::tutor::Prepared) -> Api<Value> {
    let (on, limit) = (app.tutor_on(), app.daily_calls);
    with_tutor(app, user, tz, move |e, st| {
        crate::tutor::record(e.store, st, &question, &answer, prepared.sources, prepared.offers);
        Ok(crate::tutor::view(e.store, st, on, limit.saturating_sub(e.store.calls_today())))
    })
    .await
}

/// Ask the tutor and wait for the whole answer.
async fn tutor_ask(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<QuestionBody>) -> Api<Json<Value>> {
    let question = b.question.trim().to_string();
    let prepared = tutor_prepare(&app, &ctx, &question, b.page).await?;
    let (app2, system, messages) = (app.clone(), prepared.system.clone(), prepared.messages.clone());
    let answer = tokio::task::spawn_blocking(move || tutor_answer(&app2, &system, &messages, |_| true)).await.map_err(|e| anyhow!("task failed: {e}"))?;
    match answer {
        Ok(a) => Ok(Json(tutor_record(&app, &ctx.user.id, ctx.tz, question, a, prepared).await?)),
        // The reason (no credit, rate limit, outage) is worth showing as it is.
        Err(e) => Err(ApiError::new(StatusCode::BAD_GATEWAY, format!("The tutor could not answer: {e}"))),
    }
}

/// Ask the tutor and receive the answer as it is written: one `status` event saying which
/// passages were found for the question, `delta` events carrying text, then `done` with the
/// conversation, or `error` with a message. If the learner stops listening, the answer is
/// dropped and nothing is recorded.
async fn tutor_stream(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<QuestionBody>) -> Api<impl IntoResponse> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let question = b.question.trim().to_string();
    let prepared = tutor_prepare(&app, &ctx, &question, b.page).await?;
    let (tx, rx) = tokio::sync::mpsc::channel::<Event>(64);
    let (user, tz) = (ctx.user.id.clone(), ctx.tz);
    // What the answer will be built from, said before the model starts writing.
    let found = json!({
        "stage": "found",
        "passages": prepared.sources.iter().map(|s| json!({"n": s.n, "citation": s.citation})).collect::<Vec<_>>(),
    });
    tokio::spawn(async move {
        if tx.send(Event::default().event("status").data(found.to_string())).await.is_err() {
            return;
        }
        let gone = Arc::new(AtomicBool::new(false));
        let (app2, tx2, gone2) = (app.clone(), tx.clone(), gone.clone());
        let (system, messages) = (prepared.system.clone(), prepared.messages.clone());
        let answer = tokio::task::spawn_blocking(move || {
            tutor_answer(&app2, &system, &messages, |piece| {
                let ok = tx2.blocking_send(Event::default().event("delta").data(json!({"text": piece}).to_string())).is_ok();
                if !ok {
                    gone2.store(true, Ordering::Relaxed);
                }
                ok
            })
        })
        .await;
        if gone.load(Ordering::Relaxed) {
            return;
        }
        let event = match answer {
            Ok(Ok(a)) => match tutor_record(&app, &user, tz, question, a, prepared).await {
                Ok(view) => Event::default().event("done").data(view.to_string()),
                Err(e) => Event::default().event("error").data(json!({"message": e.message}).to_string()),
            },
            Ok(Err(e)) => {
                eprintln!("error: the tutor could not answer user {user}: {e}");
                Event::default().event("error").data(json!({"message": format!("The tutor could not answer: {e}")}).to_string())
            }
            Err(_) => Event::default().event("error").data(json!({"message": "Something went wrong on the server. Please try again."}).to_string()),
        };
        let _ = tx.send(event).await;
    });
    let events = tokio_stream::StreamExt::map(tokio_stream::wrappers::ReceiverStream::new(rx), Ok::<Event, std::convert::Infallible>);
    // "no-transform" stops anything in between (the web app's proxy, a CDN) from compressing
    // the stream, which would hold every event back until the answer was complete.
    Ok(([(axum::http::header::CACHE_CONTROL, "no-cache, no-transform"), (axum::http::HeaderName::from_static("x-accel-buffering"), "no")], Sse::new(events)))
}

#[derive(Deserialize)]
struct FeedbackBody {
    id: i64,
    /// True, false, or null to clear.
    helpful: Option<bool>,
}

async fn tutor_feedback(State(app): State<Arc<App>>, ctx: Ctx, Json(b): Json<FeedbackBody>) -> Api<Json<Value>> {
    let found = with_tutor(&app, &ctx.user.id, ctx.tz, move |e, st| Ok(crate::tutor::feedback(e.store, st, b.id, b.helpful))).await?;
    if !found {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "That answer is no longer in the conversation."));
    }
    tutor_view(&app, &ctx).await
}

async fn tutor_clear(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    with_tutor(&app, &ctx.user.id, ctx.tz, |_, st| {
        st.tutor.clear();
        Ok(())
    })
    .await?;
    tutor_view(&app, &ctx).await
}

async fn level_reset(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    Ok(Json(
        with_tutor(&app, &ctx.user.id, ctx.tz, |e, st| {
            e.restart_level(st)?;
            Ok(e.view(st))
        })
        .await?,
    ))
}

/// Tables holding a learner's data, for erasing an account's progress.
const USER_TABLES: &[&str] =
    &["prefs", "attempts", "skill_state", "skill_events", "lemma_state", "review", "generated", "bookmarks", "probes", "vocab", "rereads", "sessions", "tutor_log"];

async fn erase(State(app): State<Arc<App>>, ctx: Ctx) -> Api<Json<Value>> {
    with_tutor(&app, &ctx.user.id, ctx.tz, |e, st| {
        e.store.transaction(|| {
            for t in USER_TABLES {
                e.store.ux(&format!("DELETE FROM {t} WHERE user_id=?1"), vec![])?;
            }
            Ok(())
        })?;
        *st = Tutor::default();
        Ok(())
    })
    .await?;
    Ok(Json(json!({"ok": true})))
}

// ---------------------------------------------------------------- wiring

/// Requests allowed from one address in a minute. Far above anything a person does.
const PER_ADDRESS: u32 = 600;

/// The caller's address as reported by the proxy in front of the service, if there is one.
/// Without a proxy there is no trustworthy address, so no limit by address is applied.
fn caller(headers: &HeaderMap) -> Option<String> {
    let first = headers.get("x-forwarded-for")?.to_str().ok()?.split(',').next()?.trim().to_string();
    (!first.is_empty()).then_some(first)
}

/// Count a request against its address. False when that address has sent too many this minute.
pub fn address_allowed(address: &str, limit: u32) -> bool {
    static SEEN: std::sync::OnceLock<Mutex<HashMap<String, (Instant, u32)>>> = std::sync::OnceLock::new();
    let mut seen = SEEN.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap();
    if seen.len() > 10_000 {
        seen.retain(|_, v| v.0.elapsed() < Duration::from_secs(60));
    }
    let entry = seen.entry(address.to_string()).or_insert((Instant::now(), 0));
    if entry.0.elapsed() >= Duration::from_secs(60) {
        *entry = (Instant::now(), 0);
    }
    entry.1 += 1;
    entry.1 <= limit
}

async fn log(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let (method, path, start) = (req.method().clone(), req.uri().path().to_string(), Instant::now());
    if let Some(address) = caller(req.headers()) {
        if path != "/api/health" && !address_allowed(&address, PER_ADDRESS) {
            eprintln!("refused: too many requests from {address}");
            return ApiError::new(StatusCode::TOO_MANY_REQUESTS, "Too many requests. Wait a minute and try again.").into_response();
        }
    }
    let res = next.run(req).await;
    if path != "/api/health" {
        eprintln!("{} {} {} {}ms", method, path, res.status().as_u16(), start.elapsed().as_millis());
    }
    res
}

/// Browsers on other origins (the Next.js app, when it calls the API directly) are allowed
/// only if listed in `ALLOWED_ORIGINS`.
async fn cors(State(origins): State<Arc<Vec<String>>>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(str::to_string);
    let allowed = origin.as_ref().filter(|o| origins.iter().any(|a| a == *o)).cloned();
    let preflight = req.method() == Method::OPTIONS;
    let mut res = if preflight { StatusCode::NO_CONTENT.into_response() } else { next.run(req).await };
    if let Some(o) = allowed {
        let h: &mut HeaderMap = res.headers_mut();
        if let Ok(v) = HeaderValue::from_str(&o) {
            h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
        }
        h.insert(header::VARY, HeaderValue::from_static("Origin"));
        h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
        h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("authorization, content-type, x-tz-offset"));
        h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("86400"));
    }
    res
}

pub fn router(app: Arc<App>, origins: Vec<String>) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/config", get(config))
        .route("/api/me", get(me))
        .route("/api/today", get(today))
        .route("/api/state", get(state))
        .route("/api/action", post(action))
        .route("/api/words", get(words))
        .route("/api/words/known", post(word_known))
        .route("/api/skills", get(skills))
        .route("/api/skills/toggle", post(skill_toggle))
        .route("/api/skills/clear", post(skills_clear))
        .route("/api/books", get(books))
        .route("/api/books/restart", post(book_restart))
        .route("/api/scope", post(scope))
        .route("/api/progress", get(progress))
        .route("/api/settings", get(settings).post(set_settings))
        .route("/api/tutor", get(tutor).post(tutor_ask))
        .route("/api/tutor/stream", post(tutor_stream))
        .route("/api/tutor/feedback", post(tutor_feedback))
        .route("/api/tutor/clear", post(tutor_clear))
        .route("/api/grammar", get(grammar))
        .route("/api/reminders/calendar", get(reminder_calendar))
        .route("/api/reminders/run", post(reminders_run))
        .route("/api/level/reset", post(level_reset))
        .route("/api/account/erase", post(erase))
        .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "No such endpoint.") })
        .layer(axum::middleware::from_fn_with_state(Arc::new(origins), cors))
        .layer(axum::middleware::from_fn(log))
        .layer(tower_http::compression::CompressionLayer::new())
        // Nothing a learner sends is large: a translation, a question, a list of chapters.
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .with_state(app)
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Start the service. Configuration comes from the environment:
///
/// - `SUPABASE_URL`: the project URL; sign-in tokens are checked against its published keys.
/// - `SUPABASE_JWT_SECRET`: only for older projects that sign with a shared secret.
/// - `DATABASE_URL`: the project's Postgres connection string (session pooler or direct).
/// - `DATABASE_CA_CERT`: optional path to the project's CA certificate, to verify the server.
/// - `ALLOWED_EMAILS`: comma-separated addresses that may use the service (recommended).
/// - `ALLOWED_ORIGINS`: comma-separated origins that may call the API from a browser.
/// - `ANTHROPIC_API_KEY`, `LINGUA_MODEL`, `LINGUA_EFFORT`: the tutor's model.
/// - `RESEND_API_KEY`, `REMINDER_FROM`, `REMINDER_SECRET`, `SITE_URL`: daily reminders by email.
/// - `LINGUA_CORPUS`: path to `corpus.db` (default: the data directory).
/// - `PORT`, `HOST`: where to listen (default 127.0.0.1:8787; 0.0.0.0 when `PORT` is set).
pub fn serve(port: Option<u16>, dev: bool) -> Result<()> {
    let mut cfg = Config::load();
    if let Some(m) = env("LINGUA_MODEL") {
        cfg.model = m;
    }
    if let Some(e) = env("LINGUA_EFFORT") {
        cfg.effort = e;
    }
    if let Some(m) = env("LINGUA_TUTOR_MODEL") {
        cfg.tutor_model = m;
    }
    // LINGUA_NO_AI turns the model off. The end-to-end tests set it together with
    // LINGUA_GRADE_STUB, which stands in for the model when an answer is checked.
    let ai = if env("LINGUA_NO_AI").is_some() { None } else { Ai::from_config(&cfg) };
    let corpus = env("LINGUA_CORPUS").map(PathBuf::from).unwrap_or_else(paths::corpus_db);
    if !corpus.exists() {
        bail!("No corpus found at {}. Run `lingua build-corpus` first, or set LINGUA_CORPUS.", corpus.display());
    }

    let auth = match (env("SUPABASE_URL"), dev) {
        (Some(url), false) => {
            let allowed = env("ALLOWED_EMAILS").map(|v| v.split(',').map(str::to_string).collect::<Vec<_>>());
            if allowed.is_none() {
                if env("ALLOW_ANYONE").as_deref() != Some("1") {
                    bail!("ALLOWED_EMAILS is not set. List the addresses that may use the service, or set ALLOW_ANYONE=1 to let in anyone who can sign in to the Supabase project (they will use the tutor's model at your cost).");
                }
                eprintln!("warning: ALLOW_ANYONE=1: anyone who can sign in to the Supabase project can use the tutor's model at your cost.");
            }
            Auth::Supabase(Supabase::new(&url, env("SUPABASE_JWT_SECRET"), allowed))
        }
        (_, true) => {
            eprintln!("warning: running with --dev: there is no sign-in and every request is the local user. Do not expose this to a network.");
            Auth::Dev
        }
        (None, false) => bail!("SUPABASE_URL is not set. Set it (with DATABASE_URL) to run the service, or pass --dev to run locally without sign-in."),
    };
    let backend = match env("DATABASE_URL") {
        Some(url) => {
            let ca = env("DATABASE_CA_CERT").map(PathBuf::from);
            let insecure = env("DATABASE_TLS_INSECURE").as_deref() == Some("1");
            if insecure {
                eprintln!("warning: DATABASE_TLS_INSECURE=1: the database server's certificate is not checked.");
            }
            let pool = db::pg_pool(&url, ca.as_deref(), insecure, env("DATABASE_POOL").and_then(|v| v.parse().ok()).unwrap_or(8))
                .context("could not connect to the database. If the certificate is the problem, download the project's CA certificate (Supabase: Database settings, SSL) and set DATABASE_CA_CERT to its path")?;
            // Fail at start, not on the first request, if any part of the schema is missing.
            let probe = db::Pg::new(&pool)?;
            for table in USER_TABLES.iter().chain(&["gloss_cache", "question_cache"]) {
                db::Db::query(&probe, &format!("SELECT 1 FROM {table} LIMIT 1"), &[])
                    .with_context(|| format!("the database is reachable but the table `{table}` is missing: apply every file in supabase/migrations first"))?;
            }
            Backend::Postgres(pool)
        }
        None if dev => {
            std::fs::create_dir_all(paths::data_dir())?;
            Backend::Sqlite(paths::user_db())
        }
        None => bail!("DATABASE_URL is not set. It is the Postgres connection string of the Supabase project."),
    };
    if matches!((&auth, &backend), (Auth::Dev, Backend::Postgres(_))) && env("LINGUA_DEV_USER").is_none() {
        bail!("With --dev and DATABASE_URL, set LINGUA_DEV_USER to the uuid of the user to act as.");
    }

    let mut app = App::new(corpus, backend, ai, auth);
    if let Some(u) = env("LINGUA_DEV_USER") {
        app.dev_user = u;
    }
    app.mailer = crate::remind::Mailer::from_env();
    app.reminder_secret = env("REMINDER_SECRET");
    if let Some(site) = env("SITE_URL").or_else(|| env("ALLOWED_ORIGINS").and_then(|o| o.split(',').next().map(|s| s.trim().to_string()))) {
        app.site = site.trim_end_matches('/').to_string();
    }
    if app.mailer.is_some() && app.reminder_secret.is_none() {
        eprintln!("warning: a mail service is configured but REMINDER_SECRET is not set, so no reminders can be sent.");
    }
    app.tutor_stub = env("LINGUA_TUTOR_STUB");
    app.grade_stub = env("LINGUA_GRADE_STUB").is_some() && app.ai.is_none();
    if app.grade_stub {
        eprintln!("warning: LINGUA_GRADE_STUB is set: answers are given a canned grade and no model is called. This is for tests.");
        // The stand-in costs nothing, so a run of tests is not held to a learner's pace.
        app.per_minute = usize::MAX;
    }
    if app.tutor_stub.is_some() {
        eprintln!("warning: LINGUA_TUTOR_STUB is set: the tutor returns canned text and calls no model. This is for tests.");
    }
    if let Some(n) = env("AI_DAILY_LIMIT").and_then(|v| v.parse().ok()) {
        app.daily_calls = n;
    }
    let origins: Vec<String> = env("ALLOWED_ORIGINS").map(|v| v.split(',').map(|o| o.trim().trim_end_matches('/').to_string()).collect()).unwrap_or_default();
    let env_port = env("PORT").and_then(|p| p.parse::<u16>().ok());
    let host = env("HOST").unwrap_or_else(|| if env_port.is_some() && !dev { "0.0.0.0".into() } else { "127.0.0.1".into() });
    let port = port.or(env_port).unwrap_or(8787);
    let model = app.ai.as_ref().map(|a| a.model.clone());
    let app = Arc::new(app);

    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await.with_context(|| format!("listening on {host}:{port}"))?;
        eprintln!(
            "lingua: listening on http://{host}:{port} ({}, {}, model: {})",
            if matches!(app.auth, Auth::Dev) { "no sign-in" } else { "Supabase sign-in" },
            if matches!(app.backend, Backend::Sqlite(_)) { "local SQLite" } else { "Postgres" },
            model.as_deref().unwrap_or("none: answers cannot be checked"),
        );
        axum::serve(listener, router(app, origins))
            .with_graceful_shutdown(async {
                // Ctrl-C locally; SIGTERM is what a container host sends on every deploy.
                let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
                eprintln!("lingua: shutting down");
            })
            .await?;
        Ok(())
    })
}
