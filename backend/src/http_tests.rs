use super::*;
use axum::body::{Body, to_bytes};
use std::time::Duration;
use tempfile::TempDir;
use tower::ServiceExt;

fn fixture() -> (Router, TempDir) {
    let root = tempfile::tempdir().unwrap();
    let store = Jobs::new(
        root.path().join("jobs"),
        root.path().join("sample.mp4"),
        root.path().join("whisper.bin"),
        "off".into(),
        4317,
    )
    .unwrap();
    let access = Access {
        host: Some("video.example.ts.net".into()),
        owner: Some("owner@example.test".into()),
    };
    let app = router(store, access, root.path().join("dist"));
    (app, root)
}

fn post(body: impl Into<Body>) -> Request {
    Request::post("/api/analyses")
        .header("host", "localhost:4317")
        .header("content-type", "application/json")
        .body(body.into())
        .unwrap()
}

async fn body(response: Response) -> Value {
    serde_json::from_slice(&to_bytes(response.into_body(), 512_000).await.unwrap()).unwrap()
}

#[tokio::test]
async fn private_origin_and_login_are_checked_on_real_routes() {
    let (app, _dir) = fixture();
    let anonymous_proxy = Request::get("/api/status")
        .header("host", "localhost")
        .header("x-forwarded-proto", "https")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(anonymous_proxy).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    for login in [None, Some("other@example.test"), Some("owner@example.test")] {
        let mut req = Request::get("/api/status").header("host", "video.example.ts.net");
        if let Some(user) = login {
            req = req.header("tailscale-user-login", user);
        }
        let res = app
            .clone()
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        if login == Some("owner@example.test") {
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(res.headers()[header::CACHE_CONTROL], "private, no-store");
            let value = body(res).await;
            assert_eq!(value["tailnetOrigin"], "https://video.example.ts.net");
            assert!(!value.to_string().contains("owner@example.test"));
        } else {
            assert_eq!(res.status(), StatusCode::FORBIDDEN);
        }
    }
    let mut cross_origin = post(r#"{"kind":"sample","notes":""}"#);
    cross_origin.headers_mut().insert(
        header::ORIGIN,
        HeaderValue::from_static("https://other.example"),
    );
    let res = app.oneshot(cross_origin).await.unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn only_the_host_can_manage_the_chatgpt_session() {
    let (app, _dir) = fixture();
    for (method, path) in [
        ("GET", "/api/chatgpt"),
        ("DELETE", "/api/chatgpt"),
        ("GET", "/auth/chatgpt"),
        ("GET", "/auth/callback?state=invalid&error=access_denied"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "video.example.ts.net")
            .header("tailscale-user-login", "owner@example.test")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(request).await.unwrap();
        if method == "GET" && path == "/api/chatgpt" {
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(res.headers()[header::CACHE_CONTROL], "private, no-store");
            assert_eq!(
                body(res).await,
                json!({"local":false,"state":"signedOut","model":"gpt-6.3-astra","account":null,"port":4317})
            );
        } else {
            assert_eq!(res.status(), StatusCode::FORBIDDEN);
        }
    }
    let cross_origin = Request::get("/auth/chatgpt")
        .header("host", "127.0.0.1:4317")
        .header("sec-fetch-site", "cross-site")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        app.clone().oneshot(cross_origin).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let res = app
        .oneshot(post(r#"{"kind":"sample","notes":"","engine":"astra"}"#))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body(res).await["code"], "chatgpt");
}

#[tokio::test]
async fn malformed_or_private_inputs_are_rejected_before_work_is_queued() {
    let (app, root) = fixture();
    for payload in [
        json!({"kind":"upload","name":"no-file","notes":"","bytes":1}),
        json!({"kind":"sample","notes":"","path":"missing"}),
        json!({"kind":"sample","notes":"","engine":"unrecognized"}),
        json!({"kind":"url","notes":"","url":"file:///etc/hosts"}),
        json!({"kind":"url","notes":"","url":"http://100.64.0.1/resource"}),
        json!({"kind":"url","notes":"","url":"http://localhost:4317/api/status"}),
        json!({"kind":"sample","notes":"line\n".repeat(31)}),
    ] {
        let res = app
            .clone()
            .oneshot(post(payload.to_string()))
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        check("Failure", &body(res).await).unwrap();
    }
    let mut huge = post("");
    huge.headers_mut().insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_static("600000000"),
    );
    let res = app.oneshot(huge).await.unwrap();
    assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(body(res).await["code"], "tooLarge");
    assert_eq!(
        std::fs::read_dir(root.path().join("jobs")).unwrap().count(),
        1
    );
}

#[tokio::test]
async fn multipart_lengths_must_match_and_client_paths_never_control_storage() {
    let (app, root) = fixture();
    for size in [1, 4, 3] {
        let meta = json!({"kind":"upload","name":"../../recording.mp4","bytes":size,"notes":""});
        let data = format!(
            "--bnd\r\nContent-Disposition: form-data; name=\"metadata\"\r\n\r\n{meta}\r\n--bnd\r\nContent-Disposition: form-data; name=\"video\"; filename=\"../../recording.mp4\"\r\nContent-Type: video/mp4\r\n\r\nabc\r\n--bnd--\r\n"
        );
        let mut req = post(data);
        req.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("multipart/form-data; boundary=bnd"),
        );
        let res = app.clone().oneshot(req).await.unwrap();
        if size != 3 {
            assert_eq!(res.status(), StatusCode::BAD_REQUEST);
            continue;
        }
        assert_eq!(res.status(), StatusCode::ACCEPTED);
        let job = body(res).await;
        assert_eq!(job["source"]["name"], "recording.mp4");
        assert!(!root.path().join("recording.mp4").exists());
        let url = format!("/api/analyses/{}", job["id"].as_str().unwrap());
        let read = || {
            Request::get(&url)
                .header("host", "localhost")
                .body(Body::empty())
                .unwrap()
        };
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let view = body(app.clone().oneshot(read()).await.unwrap()).await;
                if view["status"] == "failed" {
                    assert!(matches!(
                        view["error"]["code"].as_str(),
                        Some("unsupported" | "unavailable")
                    ));
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let req = Request::delete(&url)
            .header("host", "localhost")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(body(res).await, json!({"deleted":true}));
        assert_eq!(
            app.clone().oneshot(read()).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        std::fs::read_dir(root.path().join("jobs")).unwrap().count(),
        1
    );
}
