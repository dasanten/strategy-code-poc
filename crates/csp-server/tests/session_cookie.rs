//! Servers side by side on one host (#1889): a browser keeps cookies per host and ignores the
//! port, so each local server names its session cookie for its port and reads only its own.
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use csp_server::app::{build_app, AppOptions};
use csp_server::auth::create_admin;
use csp_server::creative::TimeControls;
use csp_server::db::open_db;
use csp_server::session_cookie::session_cookie_name;
use serde_json::{json, Value};

/// A creative server on `port` with an admin Daniel, its database in `dir`.
fn server(dir: &tempfile::TempDir, port: u16, password: &str) -> Router {
    let path = dir.path().join("game.db");
    let conn = open_db(&path, None).unwrap();
    create_admin(&conn, Some("Daniel"), Some(password)).unwrap();
    let mut opts = AppOptions::new(open_db(&path, None).unwrap());
    opts.session_cookie = session_cookie_name(false, port);
    opts.creative = Some(Arc::new(TimeControls::new()));
    build_app(opts)
}

/// Sends a request with a raw `Cookie` header, as a browser sends every cookie of the host.
async fn send(
    app: &Router,
    method: &str,
    url: &str,
    cookies: &str,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    use tower::ServiceExt;
    let mut req = Request::builder().method(method).uri(url).header(header::COOKIE, cookies);
    if body.is_some() {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    let bytes = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn set_cookie(headers: &HeaderMap) -> String {
    headers.get(header::SET_COOKIE).unwrap().to_str().unwrap().to_owned()
}

/// `name=token` of the cookie a login on `app` sets.
async fn login(app: &Router, password: &str) -> String {
    let payload = json!({ "name": "Daniel", "password": password });
    let (_, headers, _) = send(app, "POST", "/api/login", "", Some(payload)).await;
    set_cookie(&headers).split(';').next().unwrap().to_owned()
}

/// A login on one server leaves the other's session alone, so an admin's creative bar there stays
/// logged in, and Reveal answers (#1889).
#[tokio::test]
async fn keeps_a_login_apart_from_another_servers_on_the_same_host() {
    let (one, two) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = server(&one, 3188, "admin password");
    let second = server(&two, 3189, "other password");
    let a = login(&first, "admin password").await;
    let b = login(&second, "other password").await;
    assert!(a.starts_with("csp_session_3188="), "{a}");
    assert!(b.starts_with("csp_session_3189="), "{b}");
    // The browser sends both, the other server's first.
    let both = format!("{b}; {a}");
    let (_, _, me) = send(&first, "GET", "/api/me", &both, None).await;
    assert_eq!(me["name"], "Daniel");
    let (status, _, state) = send(&first, "GET", "/api/admin/creative", &both, None).await;
    assert_eq!(status, StatusCode::OK, "{state}");
    // Logging out of one clears its own cookie only.
    let (_, out, _) = send(&second, "POST", "/api/logout", &both, None).await;
    assert!(set_cookie(&out).starts_with("csp_session_3189=;"), "{}", set_cookie(&out));
    let (status, _, state) = send(&first, "GET", "/api/admin/creative", &both, None).await;
    assert_eq!(status, StatusCode::OK, "{state}");
}
