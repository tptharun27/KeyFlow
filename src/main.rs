#![windows_subsystem = "windows"]
mod access;
mod engine;
mod network;
mod shell;
#[cfg(test)]
mod tests;
use access::{Access, Failure, Role, header};
use axum::{
    Extension, Json, Router,
    body::to_bytes,
    extract::{Request, State},
    http::{Method, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use engine::{Job, Shared};
use network::{Lan, Peer};
use qrcode::{QrCode, render::svg};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

struct Pending {
    request: engine::Request,
    nonce: String,
    since: Instant,
}
pub struct Server {
    job: Job,
    auth: Access,
    port: u16,
    lan: Option<Lan>,
    events: VecDeque<Value>,
    pending: Option<Pending>,
    external_job: bool,
}
impl Server {
    fn new(port: u16) -> Self {
        let mut state = Self {
            job: Job::default(),
            auth: Access::new(),
            port,
            lan: None,
            events: VecDeque::new(),
            pending: None,
            external_job: false,
        };
        state.log("KeyFlow started on this PC only");
        state
    }
    fn local_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    fn url(&self) -> String {
        self.lan
            .as_ref()
            .map(|l| l.url.clone())
            .unwrap_or_else(|| self.local_url())
    }
    fn log(&mut self, msg: &str) {
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.events.push_front(json!([t, msg]));
        self.events.truncate(100);
    }
    fn status(&self, role: Role) -> Value {
        let mut out = if role == Role::Desktop || self.external_job {
            json!(self.job)
        } else {
            json!(Job::default())
        };
        out["waiting"] = json!(self.pending.is_some());
        if role == Role::Desktop {
            out["version"] = json!(env!("CARGO_PKG_VERSION"));
            out["desktop"] = json!({
                "url":self.url(),"lan":self.lan.is_some(),"phone":self.auth.paired(),"logs":self.events,
                "pin":self.auth.pin.as_ref().map(|(n,_)|n),
                "seconds":self.auth.pin.as_ref().map(|(_,t)|180_u64.saturating_sub(t.elapsed().as_secs())),
                "approval":self.pending.as_ref().map(|p|json!({"nonce":p.nonce,"mode":p.request.newline,
                    "length":p.request.text.chars().count(),"clean":p.request.clean_pairs}))
            });
        }
        out
    }
}
fn error(code: u16, msg: &'static str) -> Response {
    (
        StatusCode::from_u16(code).unwrap(),
        Json(json!({"error":msg})),
    )
        .into_response()
}
async fn protect(
    State(state): State<Shared>,
    Extension(peer): Extension<Peer>,
    req: Request,
    next: Next,
) -> Response {
    let check = {
        let mut s = state.lock().unwrap();
        let h = req.headers();
        let admin = s.auth.authorize(peer, h) == Ok(Role::Desktop);
        s.origin(peer, h)
            .and_then(|_| if admin { Ok(()) } else { s.auth.budget(peer) })
    };
    let mut response = match check {
        Err((c, m)) => error(c, m),
        Ok(_) if req.uri().query().is_some() => error(400, "Query parameters are not supported."),
        Ok(_) => next.run(req).await,
    };
    let h = response.headers_mut();
    for (key, value) in [
        ("cache-control", "no-store, private"),
        ("referrer-policy", "no-referrer"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), payment=(), usb=(), serial=(), display-capture=()",
        ),
        (
            "content-security-policy",
            "default-src 'none'; connect-src 'self'; img-src 'self' blob:; style-src 'self'; script-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'",
        ),
    ] {
        h.insert(key, value.parse().unwrap());
    }
    if peer.generation.is_some() {
        h.insert(
            "strict-transport-security",
            "max-age=31536000".parse().unwrap(),
        );
    }
    response
}

const BAD: Failure = (400, "Check the request fields and values.");
const FORBIDDEN: Failure = (403, "Only the desktop can perform this action.");
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    pin: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Speed {
    cps: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccessChange {
    enabled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    nonce: String,
}
fn parse<T: serde::de::DeserializeOwned>(data: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(data).map_err(|_| BAD)
}

async fn api(
    State(state): State<Shared>,
    Extension(peer): Extension<Peer>,
    req: Request,
) -> Response {
    match dispatch(state, peer, req).await {
        Ok(r) => r,
        Err((code, msg)) => error(code, msg),
    }
}
async fn dispatch(state: Shared, peer: Peer, req: Request) -> Result<Response, Failure> {
    let (parts, body) = req.into_parts();
    let h = &parts.headers;
    let op = parts.uri.path().strip_prefix("/api/").ok_or(BAD)?;
    let expected = if op == "status" {
        Method::GET
    } else {
        Method::POST
    };
    if parts.method != expected {
        return Err((405, "Unsupported method."));
    }
    if header(h, "x-keyflow") != "1" {
        return Err(BAD);
    }
    if expected == Method::POST
        && header(h, "content-type").split(';').next() != Some("application/json")
    {
        return Err((415, "Expected JSON."));
    }
    if op != "pair" {
        let mut s = state.lock().unwrap();
        s.expire();
        let role = s.auth.authorize(peer, h)?;
        if role != Role::Desktop
            && !matches!(
                op,
                "status" | "disconnect" | "start" | "pause" | "stop" | "speed"
            )
        {
            return Err(FORBIDDEN);
        }
    }
    let limit = if op == "start" { 1_250_000 } else { 256 };
    let data = to_bytes(body, limit)
        .await
        .map_err(|_| (413, "Request too large."))?;
    let mut s = state.lock().unwrap();
    s.expire();
    // Recheck authority after awaiting the body. Revocation must win over an in-flight request.
    s.origin(peer, h)?;
    if op == "pair" {
        let p: Pair = parse(&data)?;
        let token = s.auth.pair(peer, &p.pin)?;
        s.log("Controller paired");
        return Ok(Json(json!({"token":token})).into_response());
    }
    let role = s.auth.authorize(peer, h)?;
    s.auth.action(role, op)?;
    if !matches!(
        op,
        "status" | "start" | "speed" | "approve" | "deny" | "preview" | "access"
    ) && !parse::<serde_json::Map<String, Value>>(&data)?.is_empty()
    {
        return Err(BAD);
    }
    match op {
        "status" => return Ok(Json(s.status(role)).into_response()),
        "disconnect" => {
            s.revoke();
            s.log("Controller disconnected")
        }
        "qr" if role == Role::Desktop && s.lan.is_some() => {
            let qr = QrCode::new(format!("{}/", s.url()))
                .map_err(|_| BAD)?
                .render::<svg::Color>()
                .min_dimensions(320, 320)
                .build();
            return Ok(([("Content-Type", "image/svg+xml")], qr).into_response());
        }
        "newpin" if role == Role::Desktop => {
            s.revoke();
            s.auth.issue();
            s.log("Single-use PIN created")
        }
        "access" | "refresh" if role == Role::Desktop => {
            let enabled = if op == "access" {
                parse::<AccessChange>(&data)?.enabled
            } else {
                s.lan.is_some()
            };
            s.revoke();
            s.lan = None;
            if enabled {
                let lan = network::enable(state.clone(), s.port).map_err(|m| (422, m))?;
                s.lan = Some(lan);
                s.auth.issue();
                s.log("HTTPS phone access enabled")
            } else {
                s.log("Phone access disabled")
            }
        }
        "clear" if role == Role::Desktop => s.events.clear(),
        "start" => {
            if s.pending.is_some() || s.job.busy() {
                return Err((409, "A job is already pending or active."));
            }
            let mut r: engine::Request = parse(&data)?;
            engine::check(&r)?;
            if role == Role::Controller {
                r.delay = Some(r.delay.unwrap_or(5).max(3));
                s.pending = Some(Pending {
                    request: r,
                    nonce: access::secret(),
                    since: Instant::now(),
                });
                s.log("Typing request awaiting desktop approval");
                return Ok(Json(json!({"waiting":true,"id":s.job.id+1})).into_response());
            }
            let id = engine::start(&state, &mut s, r)?;
            s.external_job = false;
            return Ok(Json(json!({"ok":true,"id":id})).into_response());
        }
        "preview" | "approve" | "deny" if role == Role::Desktop => {
            let a: Approval = parse(&data)?;
            let p = s
                .pending
                .as_ref()
                .filter(|p| p.nonce == a.nonce)
                .ok_or((409, "This request is no longer pending."))?;
            if op == "preview" {
                return Ok(
                    Json(json!({"text":p.request.text,"delay":p.request.delay})).into_response()
                );
            }
            let item = s.pending.take().ok_or(BAD)?;
            if op == "approve" {
                engine::start(&state, &mut s, item.request)?;
                s.external_job = true;
            } else {
                s.log("Typing request declined")
            }
        }
        "stop" if s.pending.is_some() => {
            s.pending = None;
            s.log("Typing request cancelled")
        }
        "pause" | "stop" | "speed" if role != Role::Desktop && !s.external_job => {
            return Err(FORBIDDEN);
        }
        "pause" => engine::pause(&mut s),
        "stop" => engine::stop(&mut s, "Typing stopped"),
        "speed" => {
            let Speed { cps } = parse(&data)?;
            if !(1.0..=200.0).contains(&cps) {
                return Err(BAD);
            }
            s.job.cps = cps
        }
        _ => return Err((404, "Unknown command.")),
    }
    Ok(Json(json!({"ok":true})).into_response())
}
fn routes(s: Shared) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [("Content-Type", "text/javascript")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                (
                    [("Content-Type", "text/css")],
                    include_str!("../web/style.css"),
                )
            }),
        )
        .route(
            "/mark.png",
            get(|| async {
                (
                    [("Content-Type", "image/png")],
                    include_bytes!("../assets/mark.png").as_slice(),
                )
            }),
        )
        .route("/api/{op}", get(api).post(api))
        .layer(middleware::from_fn_with_state(s.clone(), protect))
        .with_state(s)
}
fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let start = std::env::var("KEYFLOW_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .filter(|p| *p >= 1024)
        .unwrap_or(8765);
    let listener = runtime.block_on(async {
        for port in start..=start.saturating_add(49) {
            if let Ok(socket) = tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                return Some(socket);
            }
        }
        None
    });
    let Some(listener) = listener else {
        shell::report("No free local port. Change KEYFLOW_PORT and try again.");
        return;
    };
    let state = Arc::new(Mutex::new(Server::new(
        listener.local_addr().unwrap().port(),
    )));
    runtime.spawn(network::serve(listener, state.clone(), None));
    let session = state.clone();
    runtime.spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            session.lock().unwrap().expire();
        }
    });
    shell::open(state)
}
