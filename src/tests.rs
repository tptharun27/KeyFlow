use super::*;
use axum::body::Body;
use tower::ServiceExt;

fn fixture() -> Shared {
    Arc::new(Mutex::new(Server::new(8765)))
}
fn local() -> Peer {
    Peer {
        addr: "127.0.0.1:50200".parse().unwrap(),
        generation: None,
    }
}
fn pair(s: &Shared) -> String {
    let mut state = s.lock().unwrap();
    state.auth.issue();
    let pin = state.auth.pin.as_ref().unwrap().0.clone();
    state.auth.pair(local(), &pin).unwrap()
}
async fn call(s: &Shared, op: &str, key: &str, body: Value, expected: u16) -> Value {
    let path = format!("/api/{op}");
    let mut r = Request::builder()
        .uri(path)
        .header("host", "127.0.0.1:8765")
        .header("x-keyflow", "1")
        .header("origin", "http://127.0.0.1:8765")
        .header("content-type", "application/json");
    if key == "desktop" {
        r = r.header("x-desktop", &s.lock().unwrap().auth.admin)
    } else if !key.is_empty() {
        r = r.header("authorization", format!("Bearer {key}"))
    }
    let req = if op == "status" {
        r.body(Body::empty())
    } else {
        r.method("POST").body(Body::from(body.to_string()))
    }
    .unwrap();
    let res = routes(s.clone())
        .layer(Extension(local()))
        .oneshot(req)
        .await
        .unwrap();
    assert_eq!(res.status(), expected, "{op}");
    assert_eq!(res.headers()["x-frame-options"], "DENY");
    assert!(
        res.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("no-store")
    );
    assert!(!res.headers().contains_key("access-control-allow-origin"));
    serde_json::from_slice(&to_bytes(res.into_body(), 2_000_000).await.unwrap()).unwrap()
}
#[test]
fn default_local_only_and_strict_origins() {
    let s = Server::new(8765);
    assert!(s.lan.is_none() && s.auth.pin.is_none());
    let mut h = axum::http::HeaderMap::new();
    h.insert("host", "127.0.0.1:8765".parse().unwrap());
    assert!(s.origin(local(), &h).is_ok());
    let other = Peer {
        addr: "192.168.0.10:52100".parse().unwrap(),
        generation: None,
    };
    assert!(s.origin(other, &h).is_err());
    h.insert("x-desktop", s.auth.admin.parse().unwrap());
    assert!(s.auth.authorize(other, &h).is_err());
    h.insert("origin", "https://app.invalid".parse().unwrap());
    assert!(s.origin(local(), &h).is_err());
    h.remove("origin");
    h.insert("host", "app.invalid".parse().unwrap());
    assert!(s.origin(local(), &h).is_err());
}
#[test]
fn pairing_expiry_lockout_and_rate_limits() {
    let mut s = Server::new(8765);
    s.auth.issue();
    let (pin, t) = s.auth.pin.as_mut().unwrap();
    *t -= std::time::Duration::from_secs(181);
    let pin = pin.clone();
    assert!(s.auth.pair(local(), &pin).is_err());
    s.auth.issue();
    for _ in 0..5 {
        assert!(s.auth.pair(local(), "").is_err());
    }
    assert!(s.auth.pin.is_none());
    assert_eq!(s.auth.pair(local(), "").unwrap_err().0, 429);
    for _ in 0..540 {
        s.auth.budget(local()).unwrap()
    }
    assert_eq!(s.auth.budget(local()).unwrap_err().0, 429);
    for _ in 0..10 {
        s.auth.action(Role::Controller, "start").unwrap()
    }
    assert_eq!(s.auth.action(Role::Controller, "start").unwrap_err().0, 429);
    assert!(s.auth.action(Role::Controller, "stop").is_ok());
}
#[tokio::test]
async fn auth_replay_role_boundaries_and_logout() {
    let s = fixture();
    call(&s, "status", "", json!({}), 401).await;
    call(&s, "newpin", "desktop", json!({}), 200).await;
    let pin = s.lock().unwrap().auth.pin.as_ref().unwrap().0.clone();
    let auth = call(&s, "pair", "", json!({"pin":pin}), 200).await;
    let token = auth["token"].as_str().unwrap();
    call(&s, "pair", "", json!({"pin":pin}), 401).await;
    let status = call(&s, "status", token, json!({}), 200).await;
    assert!(status.get("desktop").is_none() && status.get("host").is_none());
    for op in [
        "qr", "newpin", "preview", "approve", "deny", "refresh", "clear", "access", "pause",
        "stop", "speed",
    ] {
        call(&s, op, token, json!({}), 403).await;
    }
    call(&s, "disconnect", token, json!({}), 200).await;
    call(&s, "status", token, json!({}), 401).await;
}
#[tokio::test]
async fn approval_is_scoped_to_exact_request() {
    let s = fixture();
    let token = pair(&s);
    let draft = json!({"text":"test draft","delay":60});
    call(&s, "start", &token, draft.clone(), 200).await;
    assert!(!s.lock().unwrap().job.busy());
    let status = call(&s, "status", "desktop", json!({}), 200).await;
    assert!(!status.to_string().contains("test draft"));
    let auth = json!({"nonce":status["desktop"]["approval"]["nonce"]});
    assert_eq!(
        call(&s, "preview", "desktop", auth.clone(), 200).await["text"],
        draft["text"]
    );
    call(&s, "deny", "desktop", auth.clone(), 200).await;
    call(&s, "start", &token, draft.clone(), 200).await;
    call(&s, "approve", "desktop", auth, 409).await;
    let status = call(&s, "status", "desktop", json!({}), 200).await;
    let auth = json!({"nonce":status["desktop"]["approval"]["nonce"]});
    call(&s, "approve", "desktop", auth, 200).await;
    assert_eq!(s.lock().unwrap().job.state, "countdown");
    call(&s, "newpin", "desktop", json!({}), 200).await;
    assert_eq!(s.lock().unwrap().job.state, "stopped");
    call(&s, "status", &token, json!({}), 401).await;
}
#[tokio::test]
async fn request_checks_and_retention() {
    let s = fixture();
    for input in [
        json!({"text":""}),
        json!({"text":"a","cps":0}),
        json!({"text":"x","newline":"other"}),
        json!({"text":"x","delay":61}),
        json!({"text":"x","other":true}),
        json!({"text":"\u{1}"}),
        json!({"text":"a".repeat(200001)}),
    ] {
        call(&s, "start", "desktop", input, 400).await;
    }
    call(
        &s,
        "start",
        "desktop",
        json!({"text":"a".repeat(1_300_000)}),
        413,
    )
    .await;
    let mut state = s.lock().unwrap();
    for _ in 0..200 {
        state.log("message")
    }
    assert_eq!(state.events.len(), 100)
}
#[tokio::test]
async fn trusted_phones_are_desktop_managed() {
    let s = fixture();
    let token = pair(&s);
    for op in ["trust", "remove-phone"] {
        call(&s, op, &token, json!({}), 403).await;
    }
    call(&s, "challenge", "", json!({}), 409).await;
    assert!(
        call(&s, "status", &token, json!({}), 200)
            .await
            .get("desktop")
            .is_none()
    );
}
#[tokio::test]
async fn desktop_job_not_owned_by_controller() {
    let s = fixture();
    let token = pair(&s);
    call(
        &s,
        "start",
        "desktop",
        json!({"text":"a\r\n🙂","delay":60}),
        200,
    )
    .await;
    assert_eq!(s.lock().unwrap().job.total, 3);
    call(&s, "stop", &token, json!({}), 403).await;
    call(&s, "disconnect", &token, json!({}), 200).await;
    assert!(s.lock().unwrap().job.busy());
    call(&s, "stop", "desktop", json!({}), 200).await;
}
/// Only compiled into the test executable. The child browser uses disposable
/// in-memory credentials and never sends keystrokes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires Python, cryptography and Playwright with Edge"]
async fn browser_and_tls() {
    let dir = std::env::temp_dir().join(format!("keyflow-test-{}", access::secret()));
    std::fs::create_dir(&dir).unwrap();
    let run = || std::process::Command::new("python");
    assert!(
        run()
            .args(["tests/smoke.py", "certificate"])
            .arg(&dir)
            .status()
            .unwrap()
            .success()
    );
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let local = tcp.local_addr().unwrap().port();
    let secure = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let remote = secure.local_addr().unwrap().port();
    let state = Arc::new(Mutex::new(Server::new(local)));
    state.lock().unwrap().phones = trust::Phones::load(dir.join("phones.json"));
    let admin = state.lock().unwrap().auth.admin.clone();
    let tls = network::tls_config(&dir).unwrap();
    let handle = tokio::spawn(network::serve(secure, state.clone(), Some((1, tls))));
    state.lock().unwrap().lan = Some(Lan::test(remote, handle.abort_handle()));
    tokio::spawn(network::serve(tcp, state.clone(), None));
    let result = run()
        .arg("tests/smoke.py")
        .arg("browser")
        .arg(&dir)
        .env("TEST_DESKTOP", admin)
        .env("TEST_LOCAL", local.to_string())
        .env("TEST_HTTPS", remote.to_string())
        .status();
    if dir.join("phones.json").exists() {
        std::fs::remove_file(dir.join("phones.json")).unwrap();
    }
    for file in ["key.pem", "cert.pem"] {
        std::fs::remove_file(dir.join(file)).unwrap()
    }
    std::fs::remove_dir(dir).unwrap();
    assert!(result.unwrap().success());
}
