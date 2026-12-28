//! The door between the program's own window and the server code. The window hands its requests over inside the
//! program, so there is no address or port on the computer that a browser or another program could reach.
use crate::files;
use crate::web::{router, App, ASK, FOLDER, SEAL};
use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderValue, Request, Response, StatusCode};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tower::ServiceExt;

pub struct Door {
    app: Arc<App>,
    /// Where a file goes that belongs to no client.
    downloads: PathBuf,
    /// Lets a person choose the place and the name of a file. Nothing back: do not save.
    save: Option<Save>,
    /// The sign-in stays on this side; the page never holds it.
    session: Mutex<Option<HeaderValue>>,
}

/// The folder that is offered, and the name of the file.
pub type Save = Box<dyn Fn(&Path, &str) -> Option<PathBuf> + Send + Sync>;

impl Door {
    pub fn new(app: Arc<App>, downloads: PathBuf, save: Option<Save>) -> Self {
        Door { app, downloads, save, session: Mutex::new(None) }
    }

    pub async fn answer(&self, ask: Request<Vec<u8>>) -> Response<Vec<u8>> {
        let (mut head, body) = ask.into_parts();
        // The window's own address, such as finstruct.localhost, means nothing to the routes.
        let path = head.uri.path_and_query().map_or("/", |p| p.as_str()).to_string();
        head.uri = path.parse().unwrap_or_default();
        head.headers.remove(header::COOKIE);
        if let Some(s) = self.session.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            head.headers.insert(header::COOKIE, s);
        }
        let Ok(reply) = router(self.app.clone()).oneshot(Request::from_parts(head, Body::from(body))).await;
        let (mut head, body) = reply.into_parts();
        if let Some(s) = head.headers.remove(header::SET_COOKIE) {
            let pair = s.to_str().ok().and_then(|t| t.split(';').next()).filter(|t| !t.ends_with('='));
            *self.session.lock().unwrap_or_else(PoisonError::into_inner) = pair.and_then(|p| HeaderValue::from_str(p).ok());
        }
        let Ok(bytes) = to_bytes(body, usize::MAX).await else {
            return plain(StatusCode::INTERNAL_SERVER_ERROR, "The answer could not be read");
        };
        let name = head.headers.get(header::CONTENT_DISPOSITION).and_then(|v| v.to_str().ok()?.split('"').nth(1).map(str::to_string));
        if let Some(name) = name {
            let folder = head.headers.get(FOLDER).and_then(|v| path_of(v.to_str().ok()?)).unwrap_or_else(|| self.downloads.clone());
            let ask = self.save.as_ref().filter(|_| head.headers.contains_key(ASK));
            let kept = match ask {
                None => files::keep(&folder, &name, &bytes),
                Some(ask) => {
                    // The window of the system opens in a folder only when it is there.
                    let _ = std::fs::create_dir_all(&folder);
                    match ask(&folder, &name) {
                        Some(file) => std::fs::write(&file, &bytes).map(|()| file),
                        None => return told(StatusCode::OK, "cancelled", "yes"),
                    }
                }
            };
            return match kept {
                Ok(file) => {
                    let problem = if head.headers.contains_key(SEAL) { files::protect(&file).err() } else { None };
                    json(StatusCode::OK, serde_json::json!({"saved": file.display().to_string(), "problem": problem}))
                }
                Err(e) => {
                    plain(StatusCode::INTERNAL_SERVER_ERROR, &format!("The file could not be saved: {e}. Close it if it is open in another program, or choose another folder"))
                }
            };
        }
        Response::from_parts(head, bytes.into())
    }
}

fn path_of(hex: &str) -> Option<PathBuf> {
    let bytes: Option<Vec<u8>> = (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()).collect();
    String::from_utf8(bytes?).ok().map(PathBuf::from)
}

fn told(code: StatusCode, key: &str, text: &str) -> Response<Vec<u8>> {
    json(code, serde_json::json!({ key: text }))
}

fn json(code: StatusCode, v: serde_json::Value) -> Response<Vec<u8>> {
    let mut r = Response::new(v.to_string().into_bytes());
    *r.status_mut() = code;
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    r
}

fn plain(code: StatusCode, text: &str) -> Response<Vec<u8>> {
    told(code, "error", text)
}
