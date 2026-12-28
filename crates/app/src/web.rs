//! The local web server: sign-in, the read routes and one write route.
use crate::about;
use crate::actions::{act, guard, outside, Pending, User};
use crate::assist;
use crate::db::{self, audit};
use crate::model::{self, dberr, head, load, Cache, Res};
use crate::out;
use crate::people;
use crate::place;
use crate::protect;
use crate::reports;
use crate::settings;
use crate::study;
use crate::trial;
use crate::{files, work};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{from_fn_with_state, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use finstruct_engine::{
    wtb::{self, WtbRow},
    Master,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The folder a file belongs in, as hexadecimal text because a path may hold any letter, and whether to ask first.
pub const FOLDER: &str = "x-finstruct-folder";
pub const ASK: &str = "x-finstruct-ask";
/// The reviewer wants saved files encrypted by Windows.
pub const SEAL: &str = "x-finstruct-seal";

pub struct App {
    pub db: Mutex<Connection>,
    /// The office's own database, set aside while the practice office is open.
    pub own: Mutex<Option<Connection>>,
    /// The port of the development server. The installed program has none.
    port: Option<u16>,
    /// The folder that remembers where the data is.
    pub home: Option<PathBuf>,
    /// Lets a person choose a folder in a window of the system.
    pick: Option<Pick>,
    /// Opens the official text of a library entry in the person's own browser.
    show: Option<Show>,
    sessions: Mutex<HashMap<String, (i64, Instant)>>,
    /// Wrong passwords in a row, and when the last one was.
    misses: Mutex<(u32, Option<Instant>)>,
    /// Held while one password or key is tried, so that guesses sent together wait for each other.
    trying: Mutex<()>,
    pending: Mutex<Pending>,
    cache: Mutex<Cache>,
}

type Pick = Box<dyn Fn() -> Option<PathBuf> + Send + Sync>;
type Show = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

impl App {
    fn make(db: Connection, port: Option<u16>, home: Option<PathBuf>, pick: Option<Pick>, show: Option<Show>) -> Arc<Self> {
        Arc::new(App {
            db: Mutex::new(db),
            own: Default::default(),
            port,
            home,
            pick,
            show,
            sessions: Default::default(),
            misses: Default::default(),
            trying: Default::default(),
            pending: Default::default(),
            cache: Default::default(),
        })
    }
    pub fn new(db: Connection, port: u16) -> Arc<Self> {
        Self::make(db, Some(port), None, None, None)
    }
    /// For development and tests: the screens in a browser.
    pub fn served(db: Connection, home: PathBuf, port: u16) -> Arc<Self> {
        Self::make(db, Some(port), Some(home), None, None)
    }
    /// For the installed program, which answers only its own window.
    pub fn in_window(db: Connection, home: PathBuf, pick: Pick, show: Show) -> Arc<Self> {
        Self::make(db, None, Some(home), Some(pick), Some(show))
    }
    fn practice(&self) -> bool {
        self.own.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }
    /// After a change of office nobody is signed in and nothing of the other office is kept.
    pub fn forget_all(&self) {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner).clear();
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Default::default();
        *self.cache.lock().unwrap_or_else(PoisonError::into_inner) = Default::default();
    }
    /// Five wrong passwords or keys in a row make everybody wait.
    fn may_try(&self) -> Result<(), Fail> {
        let m = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        if m.0 >= 5 && m.1.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return Err(Fail(StatusCode::TOO_MANY_REQUESTS, "Too many wrong tries. Wait 30 seconds".into()));
        }
        Ok(())
    }
    fn one_try(&self) -> std::sync::MutexGuard<'_, ()> {
        self.trying.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// A line for a wrong password or key. A name that is not one of the two people may be a password typed in the
    /// wrong field, so it is not kept.
    fn refused(&self, name: &str, how: &str) {
        let c = self.db.lock().unwrap_or_else(PoisonError::into_inner);
        let who: String = c.query_row("SELECT name FROM users WHERE name=?1", [name.trim()], |r| r.get(0)).unwrap_or_else(|_| "unknown name".into());
        // The answer is a refusal either way.
        let _ = audit(&c, &who, None, "Sign-in refused", how);
    }
    fn missed(&self, text: &str) -> Fail {
        let mut m = self.misses.lock().unwrap_or_else(PoisonError::into_inner);
        *m = (m.0 + 1, Some(Instant::now()));
        Fail(StatusCode::FORBIDDEN, text.into())
    }
    /// The practice office does not count: its passwords are known, and would undo the wait.
    fn right(&self) {
        if !self.practice() {
            *self.misses.lock().unwrap_or_else(PoisonError::into_inner) = (0, None);
        }
    }
}
type S = State<Arc<App>>;

struct Fail(StatusCode, String);
impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}
fn bad(e: impl Into<String>) -> Fail {
    Fail(StatusCode::BAD_REQUEST, e.into())
}

include!(concat!(env!("OUT_DIR"), "/help.rs"));

macro_rules! ui {
    ($($path:literal => $kind:literal),* $(,)?) => {
        pub(crate) fn ui_file(path: &str) -> Option<(&'static str, &'static [u8])> {
            match path { $($path => Some(($kind, include_bytes!(concat!("../../../ui/", $path)))),)* _ => HELP.iter().find(|h| h.0 == path).map(|h| ("image/webp", h.1)) }
        }
    };
}
ui! {
    "index.html" => "text/html; charset=utf-8", "app.css" => "text/css", "app.js" => "text/javascript",
    "screens/H1.js" => "text/javascript", "screens/C1.js" => "text/javascript", "screens/C2.js" => "text/javascript", "screens/M1.js" => "text/javascript", "screens/M2.js" => "text/javascript",
    "screens/N1.js" => "text/javascript", "screens/F1.js" => "text/javascript", "screens/F2.js" => "text/javascript", "screens/F3.js" => "text/javascript", "screens/F4.js" => "text/javascript",
    "screens/C3.js" => "text/javascript", "screens/W1.js" => "text/javascript", "screens/W2.js" => "text/javascript", "screens/N2.js" => "text/javascript", "screens/F5.js" => "text/javascript", "screens/O1.js" => "text/javascript",
    "screens/R1.js" => "text/javascript", "screens/R2.js" => "text/javascript", "screens/L1.js" => "text/javascript",
    "screens/G1.js" => "text/javascript", "screens/G2.js" => "text/javascript", "screens/S1.js" => "text/javascript", "screens/T1.js" => "text/javascript", "screens/H2.js" => "text/javascript", "sample.js" => "text/javascript",
    "fonts/Montserrat-var.woff2" => "font/woff2", "fonts/Ubuntu-400.woff2" => "font/woff2", "fonts/Ubuntu-500.woff2" => "font/woff2", "fonts/Ubuntu-700.woff2" => "font/woff2", "fonts/UbuntuMono-400.woff2" => "font/woff2", "fonts/UbuntuMono-700.woff2" => "font/woff2",
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(|| async { page("index.html") }))
        .route("/ui/{*path}", get(|Path(p): Path<String>| async move { page(&p) }))
        .route("/api/state", get(state))
        .route("/api/setup", post(setup))
        .route("/api/open_data", post(open_data))
        .route("/api/bring_data", post(bring_data))
        .route("/api/pick_folder", post(pick_folder))
        .route("/api/move_data", post(move_data))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/practice", post(practice))
        .route("/api/password", post(password))
        .route("/api/reset", post(reset))
        .route("/api/year/{id}", get(year))
        .route("/api/audit/{id}", get(trail))
        .route("/api/out/{id}/{what}/{form}", get(give_out))
        .route("/api/full_set/{id}", post(full_set))
        .route("/api/about", get(about_us))
        .route("/api/licences", get(licences))
        .route("/api/support", post(support))
        .route("/api/support_file", post(support_file))
        .route("/api/paper/{id}/{paper}", get(paper))
        .route("/api/reports/{id}", get(reports_of))
        .route("/api/reference/{id}", get(reference))
        .route("/api/library", get(library))
        .route("/api/protection", get(protection))
        .route("/api/help", get(help))
        .route("/api/ask", post(ask))
        .route("/api/official", post(official))
        .route("/api/run/{id}", get(run_record))
        .route("/api/template", get(template))
        .route("/api/trial", get(trial_file))
        .route("/api/do/{action}", post(do_action))
        .layer(DefaultBodyLimit::max(45 * 1024 * 1024))
        .layer(from_fn_with_state(app.clone(), only_here))
        .with_state(app)
}

fn page(path: &str) -> Response {
    match ui_file(path) {
        Some((kind, bytes)) => ([(header::CONTENT_TYPE, kind)], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Answers only this computer's own pages. A website open in the same browser cannot reach the data: its
/// host name or origin gives it away, and a write also needs a header that a plain form cannot send.
async fn only_here(State(app): S, req: Request, next: Next) -> Response {
    if !from_this_computer(app.port, &req) {
        return Fail(StatusCode::FORBIDDEN, "This address answers only the FinStruct window on this computer".into()).into_response();
    }
    let mut r = next.run(req).await;
    let h = r.headers_mut();
    for (k, v) in [
        (header::CONTENT_SECURITY_POLICY, "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:; connect-src 'self'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        h.insert(k, v.parse().expect("fixed header"));
    }
    r
}

fn from_this_computer(port: Option<u16>, req: &Request) -> bool {
    let marked = req.method() == "GET" || req.headers().contains_key("x-finstruct");
    // With no port there is nobody else to ask: the request came from the program's own window.
    let Some(port) = port else { return marked };
    let text = |h: header::HeaderName| req.headers().get(h).and_then(|v| v.to_str().ok());
    let mine = |s: &str| s == format!("127.0.0.1:{port}") || s == format!("localhost:{port}");
    let host = text(header::HOST).is_some_and(mine);
    let origin = text(header::ORIGIN).is_none_or(|o| o.strip_prefix("http://").is_some_and(mine));
    host && origin && marked
}

fn cookie(h: &HeaderMap) -> Option<String> {
    h.get(header::COOKIE)?.to_str().ok()?.split(';').find_map(|c| c.trim().strip_prefix("fs=").map(Into::into))
}

fn user(app: &App, h: &HeaderMap) -> Result<User, Fail> {
    let out = || Fail(StatusCode::UNAUTHORIZED, "Sign in first".into());
    let key = cookie(h).ok_or_else(out)?;
    let idle = Duration::from_secs(60 * settings::get(&app.db.lock().unwrap_or_else(PoisonError::into_inner)).idle);
    let id = {
        let mut s = app.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        s.retain(|_, v| v.1.elapsed() < idle);
        let mine = s.get_mut(&key).ok_or_else(out)?;
        mine.1 = Instant::now();
        mine.0
    };
    app.db
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .query_row("SELECT name,role FROM users WHERE id=?1", [id], |r| Ok(User { name: r.get(0)?, role: r.get(1)? }))
        .map_err(|_| out())
}

/// Work with the database happens off the async threads.
async fn block<T: Send + 'static>(f: impl FnOnce() -> Result<T, Fail> + Send + 'static) -> Result<T, Fail> {
    tokio::task::spawn_blocking(f).await.unwrap_or_else(|_| Err(Fail(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong inside the program. Nothing was saved".into())))
}

async fn state(State(app): S, h: HeaderMap) -> Result<Json<Value>, Fail> {
    block(move || {
        let who = user(&app, &h).ok();
        let practice = app.practice();
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let users: i64 = c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).map_err(|e| bad(dberr(e)))?;
        let mut out = json!({"setup": users == 0, "version": env!("CARGO_PKG_VERSION"), "today": chrono::Local::now().format("%d-%m-%Y").to_string(), "window": app.pick.is_some(), "practice": practice});
        if users == 0 {
            out["folder"] = json!(folder_of(&c));
            // The folder of version 3, when this computer has it.
            out["version_3"] = json!(Some(place::chosen(&place::old_home())).filter(|f| place::holds_data(f)).map(|f| f.display().to_string()));
        }
        if practice {
            out["sign_ins"] = json!(people::PRACTICE.map(|(name, role, password)| json!({"name": name, "role": role, "password": password})));
        }
        out["people"] = json!(people::list(&c).map_err(|e| bad(dberr(e)))?);
        let Some(who) = who else { return Ok(Json(out)) };
        let clients = model::clients(&c).map_err(bad)?;
        let mut years = Vec::new();
        let ids: Vec<i64> = c.prepare("SELECT id FROM years ORDER BY client, year_end DESC").and_then(|mut q| q.query_map([], |r| r.get(0))?.collect()).map_err(|e| bad(dberr(e)))?;
        for id in ids {
            let y = load(&c, id).map_err(bad)?;
            let s = y.stage(&c).map_err(bad)?;
            years.push(json!({"id": id, "client": y.client.id, "year_end": y.year_end, "stage": s.key, "next": s.next, "with": s.with, "screen": s.screen, "changed": y.changed}));
        }
        let rules: Vec<Value> = c
            .prepare("SELECT id,words,debit,code,status,by_whom FROM rules ORDER BY id DESC")
            .and_then(|mut q| q.query_map([], |r| { let code: String = r.get(3)?; Ok(json!({"id": r.get::<_, i64>(0)?, "words": r.get::<_, String>(1)?, "debit": r.get::<_, bool>(2)?, "head": Master::find(&code).map(head), "status": r.get::<_, String>(4)?, "by": r.get::<_, Option<String>>(5)?})) })?.collect())
            .map_err(|e| bad(dberr(e)))?;
        out["user"] = json!({"name": who.name, "role": who.role});
        out["clients"] = json!(clients);
        out["years"] = json!(years);
        out["rules"] = json!(rules);
        out["audit_ok"] = json!(db::audit_break(&c).map_err(|e| bad(dberr(e)))?.is_none());
        out["trial"] = json!(trial::list(&c).map_err(|e| bad(dberr(e)))?);
        let office = settings::get(&c);
        let list = |sql: &str| -> Result<Vec<Vec<String>>, Fail> {
            c.prepare(sql).and_then(|mut q| { let n = q.column_count(); q.query_map([], |r| (0..n).map(|i| r.get(i)).collect())?.collect() }).map_err(|e| bad(dberr(e)))
        };
        out["office"] = json!({
            "settings": &office, "defaults": settings::Settings::default(), "ai_key": !practice && crate::secrets::get(crate::ai::KEY).is_some(), "windows": cfg!(windows),
            "data": folder_of(&c), "last_backup": db::setting(&c, "last_backup"),
            "ai_log": list("SELECT at,who,model,sent,result FROM ai_log ORDER BY id DESC LIMIT 50")?,
            "changes": list("SELECT at,who,action,detail FROM audit WHERE action LIKE 'Settings%' OR action LIKE 'AI key%' ORDER BY id DESC LIMIT 100")?,
        });
        out["office"]["backup_beside"] = json!(!practice && office.backup != "off" && settings::backup_beside(&c));
        // Who came in and who opened what is for the reviewer.
        if who.role == "reviewer" {
            out["office"]["access"] = json!(list(&format!(
                "SELECT a.at,a.who,a.action,CASE WHEN a.detail='' THEN COALESCE((SELECT n.name||', year ended 31-03-'||y.year_end FROM years y JOIN clients n ON n.id=y.client WHERE y.id=a.year),'') ELSE a.detail END \
                 FROM audit a WHERE a.erased=0 AND a.action IN('Signed in','Sign-in refused','Client opened','Password changed','Recovery key shown','Encryption key changed','Backup tested','Backups deleted','{}') ORDER BY a.id DESC LIMIT 200",
                db::ERASED
            ))?);
        }
        out["zoho"] = json!({"connected": !practice && crate::secrets::get("zoho_refresh_token").is_some(), "region": db::setting(&c, "zoho_region"), "scopes": finstruct_connect::zoho::SCOPES, "regions": finstruct_connect::zoho::REGIONS});
        Ok(Json(out))
    })
    .await
}

async fn setup(State(app): S, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        let person = |k: &str| -> Res<(String, String)> {
            let name = b[k]["name"].as_str().unwrap_or("").trim().to_string();
            if name.is_empty() || name.chars().count() > 80 {
                return Err(format!("Enter the {k}'s name"));
            }
            Ok((name, people::hash(b[k]["password"].as_str().unwrap_or(""))?))
        };
        let (p, r) = (person("preparer").map_err(bad)?, person("reviewer").map_err(bad)?);
        if p.0.eq_ignore_ascii_case(&r.0) {
            return Err(bad("The preparer and the reviewer must be two people"));
        }
        if b["preparer"]["password"] == b["reviewer"]["password"] {
            return Err(bad("The two passwords must differ"));
        }
        if let Some(folder) = b["folder"].as_str().filter(|f| !f.trim().is_empty()) {
            if !new_office(&app)? {
                return Err(bad("The two people are already set up"));
            }
            place::move_to(&app, "Setup", folder).map_err(bad)?;
        }
        let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = c.transaction().map_err(|e| bad(dberr(e)))?;
        let n: i64 = tx.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0)).map_err(|e| bad(dberr(e)))?;
        if n > 0 {
            return Err(bad("The two people are already set up"));
        }
        people::add(&tx, &p, &r).map_err(|e| bad(dberr(e)))?;
        tx.commit().map_err(|e| bad(dberr(e)))?;
        Ok(Json(json!({})))
    })
    .await
}

fn folder_of(c: &Connection) -> String {
    c.path().and_then(|p| std::path::Path::new(p).parent()).map(|p| p.display().to_string()).unwrap_or_default()
}

/// True until the two people are set up.
fn new_office(app: &App) -> Result<bool, Fail> {
    app.db.lock().unwrap_or_else(PoisonError::into_inner).query_row("SELECT count(*)=0 FROM users", [], |r| r.get(0)).map_err(|e| bad(dberr(e)))
}

/// Before the first sign-in: works with data that is already in a folder.
async fn open_data(State(app): S, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || place::use_existing(&app, b["folder"].as_str().unwrap_or("")).map(|()| Json(json!({}))).map_err(bad)).await
}

/// Before the first sign-in: brings in a copy of version 3 data, with its people, clients and signed years.
async fn bring_data(State(app): S, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        let text = |k: &str| b[k].as_str().unwrap_or("");
        place::bring_copy(&app, text("from"), text("key"), text("folder")).map(|()| Json(json!({}))).map_err(bad)
    })
    .await
}

async fn pick_folder(State(app): S, h: HeaderMap) -> Result<Json<Value>, Fail> {
    block(move || {
        if !new_office(&app)? {
            user(&app, &h)?;
        }
        let pick = app.pick.as_ref().ok_or_else(|| bad("Type the path of the folder"))?;
        Ok(Json(json!({"folder": pick().map(|p| p.display().to_string())})))
    })
    .await
}

async fn move_data(State(app): S, h: HeaderMap, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        let who = user(&app, &h)?;
        if who.role != "reviewer" {
            return Err(Fail(StatusCode::FORBIDDEN, "Only the reviewer can do this".into()));
        }
        if app.practice() {
            return Err(bad("The practice office keeps its own folder. Move the data of your own office instead"));
        }
        let folder = place::move_to(&app, &who.name, b["folder"].as_str().unwrap_or("")).map_err(bad)?;
        Ok(Json(json!({"folder": folder})))
    })
    .await
}

async fn login(State(app): S, Json(b): Json<Value>) -> Result<Response, Fail> {
    block(move || {
        let _one = app.one_try();
        app.may_try()?;
        let row: Option<(i64, String, String)> = app
            .db
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .query_row("SELECT id,name,secret FROM users WHERE name=?1", [b["name"].as_str().unwrap_or("").trim()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()
            .map_err(|e| bad(dberr(e)))?;
        let given = b["password"].as_str().unwrap_or("");
        let Some((id, name, _)) = row.filter(|r| people::matches(given, &r.2)) else {
            let no = app.missed(if people::published(given) && !app.practice() {
                "That is the sign-in of the practice office. Choose Open the practice office below"
            } else {
                "The name or the password is wrong"
            });
            app.refused(b["name"].as_str().unwrap_or(""), "At the sign-in screen");
            return Err(Fail(StatusCode::UNAUTHORIZED, no.1));
        };
        app.right();
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw).map_err(|e| bad(e.to_string()))?;
        let key = db::hex(&raw);
        app.sessions.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone(), (id, Instant::now()));
        let practice = app.practice();
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        audit(&c, &name, None, "Signed in", "").map_err(|e| bad(dberr(e)))?;
        if let Err(e) = settings::daily(&c) {
            audit(&c, "Backup", None, "Daily backup failed", &e).map_err(|e| bad(dberr(e)))?;
        }
        Ok(([(header::SET_COOKIE, format!("fs={key}; HttpOnly; SameSite=Strict; Path=/"))], Json(json!({"published": people::published(given) && !practice}))).into_response())
    })
    .await
}

async fn logout(State(app): S, h: HeaderMap) -> Response {
    if let Some(k) = cookie(&h) {
        app.sessions.lock().unwrap_or_else(PoisonError::into_inner).remove(&k);
    }
    ([(header::SET_COOKIE, "fs=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0")], Json(json!({}))).into_response()
}

/// Opens the practice office, or goes back to the own office. Everybody is signed out by it.
async fn practice(State(app): S, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || people::practise(&app, b["on"] == true).map(|()| Json(json!({}))).map_err(bad)).await
}

/// A person who is signed in gives the password once more. Returns the person's number.
fn again(app: &App, who: &User, given: &str, how: &str) -> Result<i64, Fail> {
    let _one = app.one_try();
    app.may_try()?;
    let (id, secret): (i64, String) = app
        .db
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .query_row("SELECT id,secret FROM users WHERE name=?1", [&who.name], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| bad(dberr(e)))?;
    if !people::matches(given, &secret) {
        app.refused(&who.name, how);
        return Err(app.missed("The present password is wrong"));
    }
    app.right();
    Ok(id)
}

/// A person changes the own password. Other windows of that person are signed out.
async fn password(State(app): S, h: HeaderMap, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        let who = user(&app, &h)?;
        if app.practice() {
            return Err(bad("The sign-ins of the practice office stay as they are shown"));
        }
        let (old, new) = (b["old"].as_str().unwrap_or(""), b["new"].as_str().unwrap_or(""));
        let id = again(&app, &who, old, "When changing the password")?;
        let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        if old == new {
            return Err(bad("Choose a password that differs from the present one"));
        }
        people::save(&mut c, id, &who.name, &people::hash(new).map_err(bad)?, "By the person").map_err(bad)?;
        let mine = cookie(&h);
        app.sessions.lock().unwrap_or_else(PoisonError::into_inner).retain(|k, v| v.0 != id || Some(k) == mine.as_ref());
        Ok(Json(json!({})))
    })
    .await
}

/// A forgotten password: the recovery key, which only the reviewer can show, proves the right to set a new one.
async fn reset(State(app): S, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        if app.practice() {
            return Err(bad("The sign-ins of the practice office stay as they are shown"));
        }
        let _one = app.one_try();
        app.may_try()?;
        if !people::is_recovery_key(b["key"].as_str().unwrap_or("")) {
            app.refused(b["name"].as_str().unwrap_or(""), "With a wrong recovery key");
            return Err(app.missed("The recovery key is wrong. It has 64 letters and digits"));
        }
        let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, name): (i64, String) = c
            .query_row("SELECT id,name FROM users WHERE name=?1", [b["name"].as_str().unwrap_or("").trim()], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(|e| bad(dberr(e)))?
            .ok_or_else(|| bad("Choose one of the two people"))?;
        people::save(&mut c, id, &name, &people::hash(b["password"].as_str().unwrap_or("")).map_err(bad)?, "With the recovery key, at the sign-in screen").map_err(bad)?;
        app.right();
        app.sessions.lock().unwrap_or_else(PoisonError::into_inner).retain(|_, v| v.0 != id);
        Ok(Json(json!({})))
    })
    .await
}

async fn year(State(app): S, h: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>, Fail> {
    block(move || {
        let who = user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out = load(&c, id).and_then(|y| y.bundle(&c, &mut app.cache.lock().unwrap_or_else(PoisonError::into_inner))).map_err(bad)?;
        // Who read a client goes on record once a day.
        let today = format!("{}%", &db::now()[..10]);
        let seen = c
            .prepare("SELECT 1 FROM audit WHERE year=?1 AND who=?2 AND action='Client opened' AND erased=0 AND at LIKE ?3")
            .and_then(|mut q| q.exists(rusqlite::params![id, who.name, today]))
            .map_err(|e| bad(dberr(e)))?;
        if !seen {
            audit(&c, &who.name, Some(id), "Client opened", "").map_err(|e| bad(dberr(e)))?;
        }
        if let Some(p) = app.pending.lock().unwrap_or_else(PoisonError::into_inner).get(&id) {
            out["pending"] = json!({"source": p.source, "tb": p.tb});
        }
        Ok(Json(out))
    })
    .await
}

async fn trail(State(app): S, h: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let rows: Vec<Value> = c
            .prepare("SELECT id,at,who,action,detail,print FROM audit WHERE year=?1 AND erased=0 AND action<>'Client opened' ORDER BY id DESC LIMIT 1000")
            .and_then(|mut q| q.query_map([id], |r| Ok(json!({"no": r.get::<_, i64>(0)?, "at": r.get::<_, String>(1)?, "who": r.get::<_, String>(2)?, "action": r.get::<_, String>(3)?, "detail": r.get::<_, String>(4)?, "print": r.get::<_, String>(5)?})))?.collect())
            .map_err(|e| bad(dberr(e)))?;
        Ok(Json(json!(rows)))
    })
    .await
}

fn download(kind: &str, name: &str, bytes: Vec<u8>) -> Response {
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_ ".contains(c) { c } else { '_' }).collect();
    ([(header::CONTENT_TYPE, kind.to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{safe}\""))], bytes).into_response()
}

/// One of the files that the program writes. The folder it belongs in travels with it, for the window that asks where to save.
async fn give_out(State(app): S, h: HeaderMap, Path((id, what, form)): Path<(i64, String, String)>, Query(q): Query<HashMap<String, String>>) -> Result<Response, Fail> {
    block(move || {
        let who = user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let o = out::make(&c, id, &what, &form, q.get("set").map_or("both", String::as_str)).map_err(bad)?;
        audit(&c, &who.name, Some(id), "File given out", &format!("{}{}", o.name, if o.signed { ", signed" } else { "" })).map_err(|e| bad(dberr(e)))?;
        Ok(for_folder(&c, download(o.mime, &o.name, o.bytes), o.folder))
    })
    .await
}

#[derive(serde::Deserialize)]
struct SetIn {
    forms: Vec<String>,
    #[serde(default)]
    set: String,
}

/// Every file of a year into the client's folder in one go. The person has seen the folder and pressed Save.
async fn full_set(State(app): S, h: HeaderMap, Path(id): Path<i64>, Json(b): Json<SetIn>) -> Result<Json<Value>, Fail> {
    block(move || {
        let who = user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let s = out::full_set(&c, id, &b.forms, &b.set).map_err(bad)?;
        let seal = settings::get(&c).encrypt_files;
        let (mut saved, mut open, mut folder) = (Vec::new(), 0, String::new());
        for o in &s.files {
            let to = o.folder.as_ref().ok_or_else(|| bad("The client has no folder. Choose one on C1"))?;
            let file = files::keep(to, &o.name, &o.bytes)
                .map_err(|e| bad(format!("{} files were saved, then {} could not be: {e}. Look at the client's folder on C1 and save the set again", saved.len(), o.name)))?;
            if seal && files::protect(&file).is_err() {
                open += 1;
            }
            audit(&c, &who.name, Some(id), "File given out", &format!("{}{}, in the full set", o.name, if o.signed { ", signed" } else { "" })).map_err(|e| bad(dberr(e)))?;
            folder = to.parent().unwrap_or(to).display().to_string();
            saved.push(file.strip_prefix(&folder).unwrap_or(&file).display().to_string());
        }
        Ok(Json(json!({"saved": saved, "folder": folder, "left": s.left, "not_encrypted": open})))
    })
    .await
}

/// Version, maker and licences. Nothing here leaves the computer.
async fn about_us(State(app): S, h: HeaderMap) -> Result<Json<Value>, Fail> {
    user(&app, &h)?;
    Ok(Json(about::view()))
}

async fn licences(State(app): S, h: HeaderMap) -> Result<Response, Fail> {
    user(&app, &h)?;
    let mut r = download("text/plain; charset=utf-8", "FinStruct third-party licences.txt", about::LICENCES.as_bytes().to_vec());
    r.headers_mut().insert(ASK, header::HeaderValue::from_static("1"));
    Ok(r)
}

/// The text of a support file, for the person to read before anything is saved.
async fn support(State(app): S, h: HeaderMap, Json(b): Json<about::Seen>) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Json(json!({"text": about::support(&c, &b, app.port.is_none()).map_err(bad)?})))
    })
    .await
}

#[derive(serde::Deserialize)]
struct SupportText {
    text: String,
}

async fn support_file(State(app): S, h: HeaderMap, Json(b): Json<SupportText>) -> Result<Response, Fail> {
    let who = user(&app, &h)?;
    if b.text.trim().is_empty() || b.text.len() > 60_000 {
        return Err(bad("The text is empty or too long"));
    }
    let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
    audit(&c, &who.name, None, "Support file given out", "Version, system and messages, as the person read them").map_err(|e| bad(dberr(e)))?;
    let mut r = download("text/plain; charset=utf-8", &format!("FinStruct support {}.txt", chrono::Local::now().format("%d-%m-%Y")), b.text.into_bytes());
    r.headers_mut().insert(ASK, header::HeaderValue::from_static("1"));
    Ok(r)
}

fn for_folder(c: &Connection, mut r: Response, folder: Option<PathBuf>) -> Response {
    if let Some(v) = folder.and_then(|f| db::hex(f.display().to_string().as_bytes()).parse().ok()) {
        r.headers_mut().insert(FOLDER, v);
    }
    let office = settings::get(c);
    for (_, name) in [(office.ask_save, ASK), (office.encrypt_files, SEAL)].into_iter().filter(|x| x.0) {
        r.headers_mut().insert(name, header::HeaderValue::from_static("1"));
    }
    r
}

/// A paper that a person attached to a working or an entry, as it came in.
async fn paper(State(app): S, h: HeaderMap, Path((id, no)): Path<(i64, i64)>) -> Result<Response, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let y = load(&c, id).map_err(bad)?;
        let (name, bytes) = work::paper(&c, id, no).map_err(bad)?;
        let folder = files::year(&c, &y.client, y.year_end, files::Kind::WorkingPapers);
        Ok(for_folder(&c, download("application/octet-stream", &name, bytes), folder))
    })
    .await
}

async fn reports_of(State(app): S, h: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        reports::view(&c, id).map(Json).map_err(bad)
    })
    .await
}

/// A reference file of the office, as text.
async fn reference(State(app): S, h: HeaderMap, Path(id): Path<i64>) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        crate::formats::reference(&c, id).map(Json).map_err(bad)
    })
    .await
}

/// What protects the data, read from the running program.
async fn protection(State(app): S, h: HeaderMap) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let practice = app.practice();
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        protect::view(&c, practice).map(Json).map_err(bad)
    })
    .await
}

async fn library(State(app): S, h: HeaderMap) -> Result<Json<&'static [study::Entry]>, Fail> {
    user(&app, &h)?;
    Ok(Json(study::entries()))
}

async fn help(State(app): S, h: HeaderMap) -> Result<Json<&'static assist::Help>, Fail> {
    user(&app, &h)?;
    Ok(Json(assist::help()))
}

/// The assistant reads and answers. It has no way to change anything.
async fn ask(State(app): S, h: HeaderMap, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let y = b["year"].as_i64().map(|id| load(&c, id)).transpose().map_err(bad)?;
        assist::ask(&c, y.as_ref(), b["question"].as_str().unwrap_or(""), &mut app.cache.lock().unwrap_or_else(PoisonError::into_inner)).map(Json).map_err(bad)
    })
    .await
}

/// The address comes from the library, never from the page, so nothing else can be opened this way.
async fn official(State(app): S, h: HeaderMap, Json(b): Json<Value>) -> Result<Json<Value>, Fail> {
    block(move || {
        user(&app, &h)?;
        let at = b["link"].as_u64().unwrap_or(0) as usize;
        let entry = study::entry(b["entry"].as_str().unwrap_or("")).and_then(|e| e.links.get(at)).map(|l| l.url.as_str());
        let url = entry.or_else(|| finstruct_reports::templates::link(b["template"].as_str().unwrap_or(""))).ok_or_else(|| bad("That link is not in the library"))?;
        match &app.show {
            Some(show) => show(url).map(|()| Json(json!({}))).map_err(bad),
            None => Ok(Json(json!({"url": url}))),
        }
    })
    .await
}

async fn run_record(State(app): S, h: HeaderMap, Path(id): Path<i64>) -> Result<Response, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let b = load(&c, id).and_then(|y| y.bundle(&c, &mut app.cache.lock().unwrap_or_else(PoisonError::into_inner))).map_err(bad)?;
        let votes: Vec<Value> =
            b["ledgers"].as_array().into_iter().flatten().map(|l| json!({"ledger": l["name"], "proposal": l["proposal"], "confirmed": l["code"], "by": l["by"]})).collect();
        let text = serde_json::to_vec_pretty(&json!({"client": b["client"]["name"], "year_end": b["year_end"], "run": b["run"], "steps": b["steps"], "ledgers": votes}))
            .unwrap_or_default();
        Ok(for_folder(&c, download("application/json", "Agent run record.json", text), None))
    })
    .await
}

/// The sixteen columns as a workbook: with the ledgers of a year, or empty in a format.
async fn template(State(app): S, h: HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let (kind, title, end, rows, folder) = match q.get("year").and_then(|y| y.parse().ok()) {
            Some(id) => {
                let y = load(&c, id).map_err(bad)?;
                let mut rows = wtb::rows(&y.books());
                rows.extend(y.ledgers.iter().filter(|l| l.code.is_none()).map(|l| WtbRow {
                    name: l.name.clone(),
                    open: l.moves.open,
                    dr: l.moves.dr,
                    cr: l.moves.cr,
                    book: l.cy - l.moves.adj_dr + l.moves.adj_cr,
                    file_adj: [l.moves.adj_dr, l.moves.adj_cr],
                    fin: l.cy,
                    py: l.py,
                    ..Default::default()
                }));
                (y.kind(), y.client.name.clone(), y.year_end, rows, files::year(&c, &y.client, y.year_end, files::Kind::TrialBalance))
            }
            None => (model::Year::kind_of(q.get("format").map_or("DIV2", String::as_str)), "Trial balance".to_string(), db::this_year_end(), vec![], None),
        };
        let bytes = finstruct_workbook::template(kind, &title, end, &rows).map_err(bad)?;
        let name = format!("{} template.xlsx", if folder.is_some() { format!("{title} trial balance") } else { format!("Trial balance {}", kind.name()) });
        Ok(for_folder(&c, download("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", &name, bytes), folder))
    })
    .await
}

/// The test tracker as a file that opens in Excel.
async fn trial_file(State(app): S, h: HeaderMap) -> Result<Response, Fail> {
    block(move || {
        user(&app, &h)?;
        let c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let text = trial::csv(&trial::list(&c).map_err(|e| bad(dberr(e)))?);
        Ok(for_folder(&c, download("text/csv", "FinStruct test results.csv", text.into_bytes()), None))
    })
    .await
}

async fn do_action(State(app): S, h: HeaderMap, Path(action): Path<String>, body: Bytes) -> Result<Json<Value>, Fail> {
    block(move || {
        let who = user(&app, &h)?;
        if app.practice() && people::refused_in_practice(&action) {
            return Err(Fail(StatusCode::FORBIDDEN, "Do this in your own office. Everybody can enter the practice office, so it has no keys and no connections".into()));
        }
        let b: Value = serde_json::from_slice(&body).map_err(|_| bad("The request could not be read"))?;
        guard(&app.db.lock().unwrap_or_else(PoisonError::into_inner), &who, &action, &b).map_err(|e| Fail(StatusCode::FORBIDDEN, e))?;
        if people::asks_password(&action) {
            again(&app, &who, b["password"].as_str().unwrap_or(""), "Before the key was shown or changed")?;
        }
        if action == "key_change" {
            return people::change_key(&app, &who.name).map(|key| Json(json!({"key": key}))).map_err(bad);
        }
        let out = outside(&app.db, &who, &action, &b).map_err(bad)?;
        let mut c = app.db.lock().unwrap_or_else(PoisonError::into_inner);
        let tx = c.transaction().map_err(|e| bad(dberr(e)))?;
        // An error drops the transaction, so a change is saved whole or not at all.
        let mut r =
            act(&tx, &who, &action, &b, out, &mut app.pending.lock().unwrap_or_else(PoisonError::into_inner), &mut app.cache.lock().unwrap_or_else(PoisonError::into_inner))
                .map_err(bad)?;
        tx.commit().map_err(|e| bad(dberr(e)))?;
        if action == "lock" && matches!(settings::get(&c).backup.as_str(), "lock" | "both") {
            // The year is signed either way; the screen says so if the copy failed.
            match settings::back_up(&c, "after signing") {
                Ok(file) => r["backup"] = json!(file),
                Err(e) => r["backup_problem"] = json!(e),
            }
        }
        // The client is gone either way. This takes the empty pages out of the file as well.
        if action == "client_erase" {
            r["problem"] = json!(c.execute_batch("VACUUM").err().map(dberr));
        }
        Ok(Json(r))
    })
    .await
}
