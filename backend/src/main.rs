mod assessment;
mod astra;
mod chatgpt;
mod contract;
mod download;
mod grounding;
#[cfg(test)]
mod http_tests;
mod inference;
mod intake;
mod jobs;
mod media;
mod transcribe;
mod vision;

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, uri::Authority},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use contract::{Failure, Result, check};
use jobs::Jobs;
use serde_json::{Value, json};
use std::{env, path::PathBuf, sync::Arc};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone, Default)]
struct Access {
    host: Option<String>,
    owner: Option<String>,
}

impl Access {
    fn permits(&self, request: &Request) -> bool {
        let headers = request.headers();
        let get_header = |name: &str| headers.get(name).and_then(|s| s.to_str().ok());
        let Some(host) = get_header("host") else {
            return false;
        };
        let Ok(authority) = host.parse::<Authority>() else {
            return false;
        };
        let login = get_header("tailscale-user-login");
        let forwarded = [
            "forwarded",
            "x-forwarded-for",
            "x-forwarded-proto",
            "x-forwarded-host",
        ]
        .iter()
        .any(|key| headers.contains_key(*key));
        let origin = get_header("origin");
        let fetch_site = get_header("sec-fetch-site");
        let input = json!({
            "host": host,
            "login": login,
            "origin": origin,
            "method": request.method().as_str(),
            "fetchSite": fetch_site,
            "forwarded": forwarded,
        });
        if check("AccessInput", &input).is_err() {
            return false;
        }
        let local = matches!(authority.host(), "localhost" | "127.0.0.1" | "[::1]")
            && login.is_none()
            && !forwarded;
        let private = self.host.as_deref() == Some(host)
            && self.owner.is_some()
            && self.owner.as_deref() == login;
        if !(local || private) {
            return false;
        }
        if !matches!(
            *request.method(),
            axum::http::Method::GET | axum::http::Method::HEAD
        ) {
            let scheme = if local { "http" } else { "https" };
            if origin.is_some_and(|v| v != format!("{scheme}://{host}"))
                || fetch_site.is_some_and(|v| v != "same-origin" && v != "none")
            {
                return false;
            }
        }
        true
    }
}

async fn protect(State(access): State<Access>, request: Request, next: Next) -> Response {
    let permitted = access.permits(&request);
    if check("AccessOutput", &permitted).is_err() || !permitted {
        return Failure::new(
            "forbidden",
            "This app is private to its host and configured Tailscale account.",
        )
        .into_response();
    }
    let private =
        request.uri().path().starts_with("/api/") || request.uri().path().starts_with("/auth/");
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    if private {
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(concat!(
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; ",
            "img-src 'self' data: blob:; media-src 'self' blob:; base-uri 'none'; ",
            "form-action 'self'; frame-ancestors 'none'; object-src 'none'"
        )),
    );
    response
}

fn installed(name: &str) -> bool {
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|s| s.join(name).is_file()))
}

async fn status(
    State(store): State<Arc<Jobs>>,
    Extension(access): Extension<Access>,
) -> Result<Json<Value>> {
    let tailnet_origin = access
        .host
        .zip(access.owner)
        .map(|(host, _)| format!("https://{host}"));
    let output = json!({
        "media":installed("ffmpeg") && installed("ffprobe"),
        "speech":installed("whisper-cli") && store.speech_model.is_file(),
        "hostedLinks":installed("yt-dlp"),
        "tailnetOrigin":tailnet_origin,
    });
    check("HttpOutput", &output)?;
    Ok(Json(output))
}

async fn submit(State(store): State<Arc<Jobs>>, req: Request) -> Result<impl IntoResponse> {
    if req
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .is_some_and(|n| n > intake::MAX_BYTES + 65536)
    {
        return Err(Failure::too_large());
    }
    Ok((StatusCode::ACCEPTED, Json(store.submit(req).await?)))
}

fn local_browser(headers: &HeaderMap, port: u16) -> bool {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    (host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"))
        && !headers.contains_key("tailscale-user-login")
}

const HOST_ONLY: Failure = Failure::new(
    "forbidden",
    "Manage the ChatGPT connection in a browser on the host Mac.",
);

async fn chatgpt_status(State(store): State<Arc<Jobs>>, headers: HeaderMap) -> Result<Json<Value>> {
    let local = local_browser(&headers, store.chatgpt.port);
    Ok(Json(store.chatgpt.status(local).await?))
}

async fn connect(State(store): State<Arc<Jobs>>, headers: HeaderMap) -> Result<Redirect> {
    if !local_browser(&headers, store.chatgpt.port)
        || headers
            .get("sec-fetch-site")
            .is_some_and(|value| value != "same-origin" && value != "none")
    {
        return Err(HOST_ONLY);
    }
    let url = store.chatgpt.start().await?;
    Ok(Redirect::to(url.as_str()))
}

async fn callback(
    State(store): State<Arc<Jobs>>,
    headers: HeaderMap,
    Query(data): Query<chatgpt::Callback>,
) -> Result<Redirect> {
    if !local_browser(&headers, store.chatgpt.port) {
        return Err(HOST_ONLY);
    }
    let status = store.chatgpt.finish(data).await.unwrap_or("failed");
    Ok(Redirect::to(&format!("/?chatgpt={status}")))
}

async fn disconnect(State(store): State<Arc<Jobs>>, headers: HeaderMap) -> Result<Json<Value>> {
    if !local_browser(&headers, store.chatgpt.port) {
        return Err(HOST_ONLY);
    }
    Ok(Json(store.chatgpt.disconnect().await?))
}

async fn poll(State(store): State<Arc<Jobs>>, Path(id): Path<String>) -> Result<Json<Value>> {
    check("HttpInput", &json!({"id":id})).map_err(|_| Failure::missing())?;
    Ok(Json(store.read(&id)?))
}

async fn delete_job(State(store): State<Arc<Jobs>>, Path(id): Path<String>) -> Result<Json<Value>> {
    check("HttpInput", &json!({"id":id})).map_err(|_| Failure::missing())?;
    store.delete(&id)?;
    let deleted = json!({"deleted":true});
    check("DeleteOutput", &deleted)?;
    Ok(Json(deleted))
}

async fn serve_resource(
    store: &Jobs,
    id: &str,
    frame: Option<usize>,
    req: Request,
) -> Result<Response> {
    let (resource, content_type) = match frame {
        Some(index) => (json!({"kind":"frame","id":id,"index":index}), "image/jpeg"),
        None => (json!({"kind":"video","id":id}), "video/mp4"),
    };
    check("ResourceInput", &resource).map_err(|_| Failure::missing())?;
    let path = store.resource(id, frame)?;
    let bytes = tokio::fs::metadata(&path)
        .await
        .map_err(|_| Failure::missing())?
        .len();
    check(
        "ResourceOutput",
        &json!({"contentType":content_type,"bytes":bytes}),
    )?;
    Ok(ServeFile::new(path).try_call(req).await?.into_response())
}

async fn frame(
    State(store): State<Arc<Jobs>>,
    Path((id, i)): Path<(String, String)>,
    req: Request,
) -> Result<Response> {
    let index = i.parse::<usize>().map_err(|_| Failure::missing())?;
    serve_resource(&store, &id, Some(index), req).await
}

async fn video(
    State(store): State<Arc<Jobs>>,
    Path(id): Path<String>,
    req: Request,
) -> Result<Response> {
    serve_resource(&store, &id, None, req).await
}

fn router(store: Arc<Jobs>, access: Access, frontend: PathBuf) -> Router {
    Router::new()
        .route("/api/status", get(status))
        .route("/api/chatgpt", get(chatgpt_status).delete(disconnect))
        .route("/auth/chatgpt", get(connect))
        .route("/auth/callback", get(callback))
        .route("/api/analyses", post(submit))
        .route("/api/analyses/{id}", get(poll).delete(delete_job))
        .route("/api/analyses/{id}/video", get(video))
        .route("/api/analyses/{id}/frames/{index}", get(frame))
        .fallback_service(ServeDir::new(frontend))
        .layer(Extension(access.clone()))
        .layer(DefaultBodyLimit::max(intake::MAX_BYTES as usize + 65536))
        .layer(middleware::from_fn_with_state(access, protect))
        .with_state(store)
}

async fn shutdown() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("SIGTERM");
        tokio::select! { _ = term.recv()=>{},_ = tokio::signal::ctrl_c()=>{} }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let port: u16 = env::var("VERITY_PORT")
        .unwrap_or_else(|_| "4317".into())
        .parse()
        .expect("valid VERITY_PORT");
    let frontend = PathBuf::from("dist");
    let access = Access {
        host: env::var("VERITY_TAILSCALE_HOST")
            .ok()
            .filter(|s| !s.is_empty()),
        owner: env::var("VERITY_TAILSCALE_OWNER")
            .ok()
            .filter(|s| !s.is_empty()),
    };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let store = Jobs::new(
        PathBuf::from(format!(".runtime/jobs-{port}")),
        PathBuf::from("frontend/public/sample/warehouse.mp4"),
        env::var_os("VERITY_WHISPER_MODEL")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(".runtime/models/ggml-base.en.bin")),
        env::var("VERITY_MODEL").unwrap_or_else(|_| "gemma4:latest".into()),
        port,
    )?;
    eprintln!("Verity is listening on http://127.0.0.1:{port}");
    let app = router(store.clone(), access, frontend);
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await;
    store.clear();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    #[test]
    fn requires_configured_tailnet_user_and_same_origin() {
        let access = Access {
            host: Some("host.example.ts.net".into()),
            owner: Some("owner".into()),
        };
        let make = |host: &str, login: Option<&str>, origin: Option<&str>| {
            let mut builder = Request::post("/api/analyses").header("host", host);
            if let Some(name) = login {
                builder = builder.header("tailscale-user-login", name);
            }
            if let Some(o) = origin {
                builder = builder.header("origin", o);
            }
            builder.body(Body::empty()).unwrap()
        };
        assert!(access.permits(&make("127.0.0.1:4317", None, None)));
        assert!(!access.permits(&make("bad.example", None, None)));
        assert!(!access.permits(&make("host.example.ts.net", None, None)));
        assert!(!access.permits(&make("host.example.ts.net", Some("someone"), None)));
        assert!(!access.permits(&make("localhost", None, Some("http://bad.example"))));
        assert!(access.permits(&make(
            "host.example.ts.net",
            Some("owner"),
            Some("https://host.example.ts.net")
        )));
    }
}
