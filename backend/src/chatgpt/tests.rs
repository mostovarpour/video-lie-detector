//! A local stand-in for the provider. All credentials, signatures, and media
//! in these tests are synthetic. No calls to the OpenAI or Ollama services.
use super::*;
use crate::{
    assessment::{Evidence, assess},
    inference::{Model, Target},
    media::{Media, frame_path},
    transcribe::{Segment, Transcript},
    vision::read_frames,
};
use axum::{
    Form, Json, Router,
    http::HeaderMap,
    routing::{get, post},
};
use jsonwebtoken::{EncodingKey, Header, encode};
use rsa::{RsaPrivateKey, pkcs1::EncodeRsaPrivateKey, traits::PublicKeyParts};
use std::{
    collections::HashMap,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicUsize, Ordering},
    },
};

const CLIENT: &str = "oaiapp_test";
type Fields = HashMap<String, String>;

fn params(url: &Url) -> Fields {
    url.query_pairs().into_owned().collect()
}

fn callback(state: &str) -> Callback {
    Callback {
        state: state.into(),
        client_id: Some(CLIENT.into()),
        code: Some("synthetic-code".into()),
        error: None,
    }
}

static KEY: LazyLock<RsaPrivateKey> =
    LazyLock::new(|| RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048).unwrap());

fn key_set() -> Value {
    json!({"keys":[{
        "kty":"RSA","kid":"demo","alg":"RS256","use":"sig",
        "n":URL_SAFE_NO_PAD.encode(KEY.n().to_bytes_be()),
        "e":URL_SAFE_NO_PAD.encode(KEY.e().to_bytes_be()),
    }]})
}

fn id_token(nonce: &str, overrides: Value) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("demo".into());
    let mut claims = json!({
        "iss":ISSUER,"aud":CLIENT,"sub":"synthetic-user","iat":now(),"exp":now()+3000,
        "email":"sample@example.test","nonce":nonce,
    });
    claims
        .as_object_mut()
        .unwrap()
        .extend(overrides.as_object().unwrap().clone());
    let der = KEY.to_pkcs1_der().unwrap();
    encode(&header, &claims, &EncodingKey::from_rsa_der(der.as_bytes())).unwrap()
}

#[test]
fn grant_accepts_numeric_and_rfc3339_refresh_dates() {
    for (value, expected) in [
        (json!(1704067200), 1704067200),
        (json!(1704067200000_u64), 1704067200),
        (json!("1704067200"), 1704067200),
        (json!("2024-01-01T00:00:00Z"), 1704067200),
        (json!(null), 0),
    ] {
        let data = json!({"access_token":"fake","refresh_token":"fake","token_type":"Bearer","expires_in":3600,"earliest_refresh_at":value});
        let grant: Grant = decode("OAuthGrant", data.to_string().as_bytes()).unwrap();
        assert_eq!(grant.earliest_refresh_at, expected);
    }
}

#[test]
fn terminal_refresh_failures_are_distinct_from_transient_errors() {
    assert!(terminal_refresh_error(&json!({"error":"invalid_grant"})));
    assert!(terminal_refresh_error(
        &json!({"error":{"code":"refresh_token_reused"}})
    ));
    assert!(!terminal_refresh_error(
        &json!({"error":"temporarily_unavailable"})
    ));
    assert!(!terminal_refresh_error(&json!({"error":"invalid_client"})));
}

#[test]
fn checks_signatures_issuer_expiry_audience_and_the_current_nonce() {
    let keys: JwkSet = serde_json::from_value(key_set()).unwrap();
    let verify = |token: &str| verify_identity(token, &keys, CLIENT, Some("expected"));
    let token = id_token("expected", json!({}));
    assert_eq!(verify(&token).unwrap().sub, "synthetic-user");
    for overrides in [
        json!({"nonce":"other"}),
        json!({"aud":"another-app"}),
        json!({"exp":now()-50}),
        json!({"iss":"https://example.test"}),
        json!({"sub":""}),
        json!({"azp":"another-app"}),
        json!({"nbf":now()+3600}),
    ] {
        assert!(verify(&id_token("expected", overrides)).is_err());
    }
    let (prefix, _) = token.rsplit_once('.').unwrap();
    assert!(verify(&format!("{prefix}.AAAA")).is_err());
    assert!(permits(SCOPES));
    assert!(!permits("openid chatgpt.tokens.use.direct-other"));
}

#[tokio::test]
async fn registration_uses_single_use_pkce_and_a_stable_host() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("registration");
    let connection = Connection::new(path.clone(), 4329).unwrap();
    let first = params(&connection.start().await.unwrap());
    let second = params(&connection.start().await.unwrap());
    assert_eq!(first["client_id"], DYNAMIC);
    assert_eq!(first["agent_name_hint"], "Verity");
    assert_eq!(first["redirect_uri"], "http://127.0.0.1:4329/auth/callback");
    assert_eq!(first["resource"], RESOURCE);
    assert!(first["ext_agent_host_id"].starts_with("urn:uuid:"));
    for key in ["nonce", "state", "code_challenge"] {
        assert_eq!(first[key].len(), 43);
        assert_ne!(first[key], second[key]);
    }
    assert!(connection.finish(callback(&first["state"])).await.is_err());
    let denied = || Callback {
        error: Some("access_denied".into()),
        code: None,
        client_id: None,
        ..callback(&second["state"])
    };
    assert_eq!(connection.finish(denied()).await.unwrap(), "denied");
    assert!(connection.finish(denied()).await.is_err());
    let restart = Connection::new(path, 4329).unwrap();
    let third = params(&restart.start().await.unwrap());
    assert_eq!(first["ext_agent_host_id"], third["ext_agent_host_id"]);
    restart.state.lock().await.attempt.as_mut().unwrap().started -= Duration::from_secs(601);
    assert!(restart.finish(callback(&third["state"])).await.is_err());
    assert!(restart.start_analysis().await.is_err());
    assert_eq!(restart.status(true).await.unwrap()["state"], "signedOut");
}

async fn generate(headers: HeaderMap, Json(body): Json<Value>) -> String {
    assert_eq!(headers["authorization"], "Bearer access-2");
    assert_eq!(headers["accept"], "text/event-stream");
    check("AstraInput", &body).unwrap();
    let content = &body["input"][0]["content"];
    let response = match body["text"]["format"]["name"].as_str().unwrap() {
        "BatchReadings" => {
            assert_eq!(content.as_array().unwrap().len(), 4);
            assert_eq!(content[0]["text"], "Frame index 0");
            assert_eq!(content[1]["image_url"], "data:image/jpeg;base64,YQ==");
            assert_eq!(content[2]["text"], "Frame index 1");
            assert_eq!(content[3]["image_url"], "data:image/jpeg;base64,Yg==");
            json!({"readings":[{"index":1,"detail":"Log shows 8 boxes."},{"index":0,"detail":"A warehouse."}]})
        }
        "InferenceOutput" => {
            assert_eq!(content.as_array().unwrap().len(), 1);
            let evidence: Value =
                serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(evidence["statements"][0]["text"], "I picked up six boxes.");
            assert_eq!(evidence["observations"][1]["text"], "Log shows 8 boxes.");
            assert_eq!(
                evidence["references"][0]["text"],
                "Check the Friday delivery."
            );
            json!({"comparisons":[
                {"claim":0,"target":"frame","index":1,"relation":"conflict","reason":"The log lists 8 boxes while the speaker says six.","claimQuote":"six boxes","evidenceQuote":"8 boxes"},
                {"claim":0,"target":"reference","index":0,"relation":"match","reason":"Unsupported comparison","claimQuote":"six boxes","evidenceQuote":"missing phrase"}
            ],"questions":[]})
        }
        _ => panic!("unexpected task"),
    };
    let event = json!({"type":"response.completed","response":{"model":MODEL,"status":"completed","output":[{
        "type":"message","content":[{"type":"output_text","text":response.to_string()}]
    }]}});
    format!("data: {{\"type\":\"response.created\"}}\n\ndata: {event}\n\n")
}

#[tokio::test]
#[ignore = "requires a loopback listener"]
async fn authorization_refresh_grounded_report_and_revocation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("registration");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut connection = Connection::new(path.clone(), 4317).unwrap();
    connection.mock_origin = Some(base.clone());
    let start = params(&connection.start().await.unwrap());
    let signed = id_token(&start["nonce"], json!({}));
    let refreshed = id_token("renewed", json!({}));
    let challenge = start["code_challenge"].clone();
    let refreshes = Arc::new(AtomicUsize::new(0));
    let count = refreshes.clone();
    let route=Router::new()
        .route("/.well-known/jwks.json",get(||async{Json(key_set())}))
        .route("/api/accounts/oauth/token",post(move |Form(data):Form<Fields>| async move {
            assert_eq!(data["client_id"],CLIENT);
            assert_eq!(data["resource"],RESOURCE);
            assert!(!data.contains_key("client_secret"));
            match data["grant_type"].as_str(){
                "authorization_code"=>{
                    assert_eq!(data["code"],"synthetic-code");
                    assert_eq!(data["redirect_uri"],"http://127.0.0.1:4317/auth/callback");
                    let expected=URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, data["code_verifier"].as_bytes()));
                    assert_eq!(challenge,expected);
                    Json(json!({"access_token":"access-1","refresh_token":"refresh-1","token_type":"Bearer","expires_in":3600,"scope":SCOPES,"id_token":signed}))
                }
                "refresh_token"=>{
                    assert_eq!(data["refresh_token"],"refresh-1");
                    assert!(!data.contains_key("scope"));
                    count.fetch_add(1,Ordering::SeqCst);
                    Json(json!({"access_token":"access-2","refresh_token":"refresh-2","token_type":"bearer","expires_in":3600,"id_token":refreshed}))
                }
                _=>panic!("unexpected grant type"),
            }
        }))
        .route("/v1/models",get(|headers:HeaderMap|async move{
            assert_eq!(headers["authorization"],"Bearer access-1");
            Json(json!({"models":[{"slug":MODEL,"visibility":"list","display_name":"GPT-6.3 Astra"}]}))
        }))
        .route("/v1/responses",post(generate))
        .route("/api/accounts/oauth/revoke",post(|Form(data):Form<Fields>|async move{
            assert_eq!(data["client_id"],CLIENT);
            assert_eq!(data["token_type_hint"],"refresh_token");
            assert_eq!(data["token"],"refresh-2");
            StatusCode::OK
        }));
    let server = tokio::spawn(async move { axum::serve(listener, route).await.unwrap() });
    assert_eq!(
        connection.finish(callback(&start["state"])).await.unwrap(),
        "welcome"
    );
    let status = connection.status(false).await.unwrap();
    assert_eq!(status["state"], "ready");
    assert_eq!(status["account"], "s…@example.test");
    assert!(!status.to_string().contains("access-1"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    let session = connection.start_analysis().await.unwrap();
    drop(connection);
    let mut connection = Connection::new(path.clone(), 4317).unwrap();
    connection.mock_origin = Some(base);
    assert_eq!(connection.start_analysis().await.unwrap(), session);
    assert!(connection.token("different-session").await.is_err());
    connection
        .state
        .lock()
        .await
        .account
        .session
        .as_mut()
        .unwrap()
        .expires = 1;
    let (one, two) = tokio::join!(connection.token(&session), connection.token(&session));
    assert_eq!(one.unwrap(), "access-2");
    assert_eq!(two.unwrap(), "access-2");
    assert_eq!(refreshes.load(Ordering::SeqCst), 1);
    {
        let mut account = connection.state.lock().await;
        let session = account.account.session.as_mut().unwrap();
        assert!(session.pending_identity.is_none());
        session.pending_identity = Some(id_token("test", json!({"sub":"another-user"})));
    }
    assert!(connection.token(&session).await.is_err());
    connection
        .state
        .lock()
        .await
        .account
        .session
        .as_mut()
        .unwrap()
        .pending_identity = None;
    let media = Media {
        has_audio: true,
        duration_ms: 10000,
        frame_times_ms: vec![1000, 7300],
    };
    fs::write(frame_path(dir.path(), 0), b"a").unwrap();
    fs::write(frame_path(dir.path(), 1), b"b").unwrap();
    let model = Some(Model::Astra(&connection, &session));
    let observations = read_frames(dir.path(), &media, model).await.unwrap();
    assert_eq!(observations[1].at_ms, 7300);
    let evidence = Evidence {
        media,
        observations,
        transcript: Transcript {
            status: "speech",
            segments: vec![Segment {
                start_ms: 1000,
                end_ms: 2200,
                text: "I picked up six boxes.".into(),
            }],
        },
        references: vec!["Check the Friday delivery.".into()],
    };
    let report = assess(evidence, model).await.unwrap();
    assert_eq!(report.assessment.outcome, "conflict");
    assert_eq!(report.assessment.comparisons.len(), 1);
    assert_eq!(report.assessment.comparisons[0].target, Target::Frame);
    assert_eq!(report.assessment.comparisons[0].index, 1);
    connection
        .inference_failure("different-session", LIMIT)
        .await;
    assert_eq!(connection.status(true).await.unwrap()["state"], "ready");
    connection.inference_failure(&session, LIMIT).await;
    assert_eq!(connection.status(true).await.unwrap()["state"], "limited");
    assert_eq!(
        connection.start_analysis().await.unwrap_err().code,
        "planLimit"
    );
    assert_eq!(
        connection.token(&session).await.unwrap_err().code,
        "planLimit"
    );
    let reauth = params(&connection.start().await.unwrap());
    assert_eq!(reauth["client_id"], CLIENT);
    assert!(!reauth.contains_key("agent_name_hint"));
    assert!(reauth.contains_key("id_token_hint"));
    assert_eq!(connection.disconnect().await.unwrap()["revoked"], true);
    assert!(connection.finish(callback(&reauth["state"])).await.is_err());
    assert!(connection.token(&session).await.is_err());
    assert_eq!(connection.status(true).await.unwrap()["state"], "signedOut");
    let record: Account = decode("AccountRecord", &fs::read(path).unwrap()).unwrap();
    assert!(record.session.is_none());
    assert_eq!(record.client.as_deref(), Some(CLIENT));
    assert_eq!(record.host, start["ext_agent_host_id"]);
    server.abort();
}
