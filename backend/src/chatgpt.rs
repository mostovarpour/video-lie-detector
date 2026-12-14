//! Verity's own local OAuth registration. No Codex credentials or API keys.
use crate::contract::{Failure, Result, check, decode};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode_header, jwk::JwkSet};
use reqwest::{Client, Response, StatusCode, redirect::Policy};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;
use tokio::sync::Mutex;
use url::Url;
use uuid::Uuid;

#[cfg(test)]
mod tests;

pub const MODEL: &str = "gpt-6.3-astra";
const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const DYNAMIC: &str = "dynamic_agent_client";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";
pub const SIGN_IN: Failure = Failure::new(
    "chatgpt",
    "Connect ChatGPT on the host Mac and allow Verity to use your plan. You can also choose local analysis.",
);
pub const NO_MODEL: Failure = Failure::new(
    "chatgpt",
    "This ChatGPT connection does not list GPT-6.3 Astra. Check your plan and workspace or choose local analysis.",
);
pub const OFFLINE: Failure = Failure::new(
    "chatgpt",
    "Verity couldn’t reach ChatGPT. Try again or choose local analysis.",
);
pub const LIMIT: Failure = Failure::new(
    "planLimit",
    "Verity reached a ChatGPT usage limit. Check your usage or choose local analysis.",
);
pub const STORAGE: Failure = Failure::new(
    "chatgpt",
    "Couldn’t access the private ChatGPT connection on the host.",
);
const INVALID: Failure = Failure::new(
    "chatgpt",
    "ChatGPT sign-in could not be verified. Start a new sign-in on the host Mac.",
);
const EXPIRED: Failure = Failure::new(
    "chatgpt",
    "Your ChatGPT connection expired. Sign in again on the host Mac.",
);

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn random_secret() -> Result<String> {
    let mut buf = [0u8; 32];
    SystemRandom::new().fill(&mut buf).map_err(|_| INVALID)?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

// Endpoints are fixed for the production build. Never send bearer tokens to
// user-supplied origins or follow a redirect carrying a token or code.
pub struct Connection {
    path: PathBuf,
    pub port: u16,
    pub(crate) http: Client,
    state: Mutex<State>,
    #[cfg(test)]
    pub(crate) mock_origin: Option<String>,
}

struct State {
    account: Account,
    attempt: Option<Attempt>,
    catalog: Option<(Instant, &'static str)>,
}

#[derive(Serialize, Deserialize)]
struct Account {
    host: String,
    client: Option<String>,
    subject: Option<String>,
    label: Option<String>,
    welcomed: bool,
    session: Option<Session>,
}

#[derive(Serialize, Deserialize)]
struct Session {
    id: String,
    access: String,
    refresh: String,
    identity: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_identity: Option<String>,
    permitted: bool,
    expires: u64,
    refresh_after: u64,
}

struct Attempt {
    state: String,
    nonce: String,
    verifier: String,
    started: Instant,
}

#[derive(Deserialize, Serialize)]
pub struct Callback {
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct Grant {
    access_token: String,
    refresh_token: String,
    id_token: Option<String>,
    scope: Option<String>,
    token_type: String,
    expires_in: u64,
    #[serde(default, deserialize_with = "refresh_time")]
    earliest_refresh_at: u64,
}

fn refresh_time<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<u64, D::Error> {
    use serde::de::Error;
    use time::{OffsetDateTime, format_description::well_known::Rfc3339};
    let value = Value::deserialize(deserializer)?;
    let timestamp = match &value {
        Value::Null => return Ok(0),
        Value::String(s) => {
            if let Ok(date) = OffsetDateTime::parse(s, &Rfc3339) {
                return u64::try_from(date.unix_timestamp()).map_err(Error::custom);
            }
            s.parse::<f64>().ok()
        }
        _ => value.as_f64(),
    }
    .filter(|n| n.is_finite() && *n >= 0.0)
    .ok_or_else(|| D::Error::custom("invalid refresh timestamp"))?;
    // A numeric date can be in Unix seconds or JavaScript milliseconds.
    let seconds = if timestamp >= 100_000_000_000.0 {
        timestamp / 1000.0
    } else {
        timestamp
    };
    Ok(seconds.ceil() as u64)
}

#[derive(Deserialize, Serialize, Clone)]
struct Claims {
    sub: String,
    iat: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    azp: Option<String>,
}

fn permits(scopes: &str) -> bool {
    scopes.split_ascii_whitespace().any(|v| v == PLAN_SCOPE)
}

fn terminal_refresh_error(value: &Value) -> bool {
    let error = &value["error"];
    matches!(
        error.as_str().or_else(|| error["code"].as_str()),
        Some(
            "invalid_grant"
                | "invalid_refresh_token"
                | "token_expired"
                | "refresh_token_expired"
                | "refresh_token_invalidated"
                | "refresh_token_reused"
        )
    )
}

fn verify_identity(
    token: &str,
    keys: &JwkSet,
    client: &str,
    nonce: Option<&str>,
) -> Result<Claims> {
    let header = decode_header(token).map_err(|_| INVALID)?;
    if header.alg != Algorithm::RS256 {
        return Err(INVALID);
    }
    let jwk = keys.find(&header.kid.ok_or(INVALID)?).ok_or(INVALID)?;
    let key = DecodingKey::from_jwk(jwk).map_err(|_| INVALID)?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_required_spec_claims(&["exp", "sub", "aud", "iss"]);
    validation.set_issuer(&[ISSUER]);
    validation.set_audience(&[client]);
    validation.validate_nbf = true;
    validation.leeway = 10;
    let claims = jsonwebtoken::decode::<Claims>(token, &key, &validation)
        .map_err(|_| INVALID)?
        .claims;
    check("IdentityClaims", &claims).map_err(|_| INVALID)?;
    if claims.iat > now() + 10
        || nonce.is_some_and(|value| claims.nonce.as_deref() != Some(value))
        || claims.azp.as_deref().is_some_and(|party| party != client)
    {
        return Err(INVALID);
    }
    Ok(claims)
}

async fn bounded(mut response: Response, max: usize) -> Result<Vec<u8>> {
    let mut data = vec![];
    while let Some(part) = response.chunk().await.map_err(|_| OFFLINE)? {
        if data.len() + part.len() > max {
            return Err(INVALID);
        }
        data.extend_from_slice(&part);
    }
    Ok(data)
}

impl Connection {
    pub fn new(path: PathBuf, port: u16) -> std::io::Result<Self> {
        let account = if path.try_exists()? {
            let meta = fs::symlink_metadata(&path)?;
            if !meta.is_file() || meta.len() > 192 * 1024 {
                return Err(std::io::Error::other("Invalid connection file"));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
            }
            decode("AccountRecord", &fs::read(&path)?)
                .map_err(|_| std::io::Error::other("Invalid ChatGPT connection record"))?
        } else {
            Account {
                host: format!("urn:uuid:{}", Uuid::new_v4()),
                client: None,
                subject: None,
                label: None,
                welcomed: false,
                session: None,
            }
        };
        Ok(Self {
            path,
            port,
            http: Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(std::io::Error::other)?,
            state: Mutex::new(State {
                account,
                attempt: None,
                catalog: None,
            }),
            #[cfg(test)]
            mock_origin: None,
        })
    }

    fn save(&self, account: &Account) -> Result<()> {
        check("AccountRecord", account).map_err(|_| STORAGE)?;
        let mut pending =
            NamedTempFile::new_in(self.path.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
        pending
            .write_all(&serde_json::to_vec(account).map_err(|_| STORAGE)?)
            .map_err(|_| STORAGE)?;
        pending.as_file().sync_all().map_err(|_| STORAGE)?;
        pending.persist(&self.path).map_err(|_| STORAGE)?;
        Ok(())
    }

    pub(crate) fn endpoint(&self, path: &str) -> String {
        #[cfg(test)]
        if let Some(base) = &self.mock_origin {
            return format!("{base}{path}");
        }
        let origin = if path.starts_with("/v1/") {
            "https://api.openai.com"
        } else {
            ISSUER
        };
        format!("{origin}{path}")
    }

    fn callback_url(&self) -> String {
        format!("http://127.0.0.1:{}/auth/callback", self.port)
    }

    pub async fn start(&self) -> Result<Url> {
        check("ChatGPTInput", &"connect")?;
        let attempt = Attempt {
            state: random_secret()?,
            nonce: random_secret()?,
            verifier: random_secret()?,
            started: Instant::now(),
        };
        let challenge =
            URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, attempt.verifier.as_bytes()));
        let mut state = self.state.lock().await;
        let account = &state.account;
        self.save(account)?;
        let mut target =
            Url::parse(&self.endpoint("/api/accounts/authorize")).map_err(|_| INVALID)?;
        target.query_pairs_mut().extend_pairs([
            ("client_id", account.client.as_deref().unwrap_or(DYNAMIC)),
            ("ext_agent_host_id", account.host.as_str()),
            ("response_type", "code"),
            ("redirect_uri", &self.callback_url()),
            ("scope", SCOPES),
            ("resource", RESOURCE),
            ("state", &attempt.state),
            ("nonce", &attempt.nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
        if account.client.is_none() {
            target
                .query_pairs_mut()
                .append_pair("agent_name_hint", "Verity");
        } else if let Some(session) = &account.session {
            target
                .query_pairs_mut()
                .append_pair("id_token_hint", &session.identity);
            if !session.permitted {
                target.query_pairs_mut().append_pair("prompt", "consent");
            }
        }
        state.attempt = Some(attempt);
        Ok(target)
    }

    async fn validate_id(&self, token: &str, client: &str, nonce: Option<&str>) -> Result<Claims> {
        let response = self
            .http
            .get(self.endpoint("/.well-known/jwks.json"))
            .send()
            .await
            .and_then(Response::error_for_status)
            .map_err(|_| OFFLINE)?;
        let keys: JwkSet =
            decode("SigningKeys", &bounded(response, 256 * 1024).await?).map_err(|_| INVALID)?;
        verify_identity(token, &keys, client, nonce)
    }

    async fn grant(&self, fields: &[(&str, &str)]) -> Result<Grant> {
        let response = self
            .http
            .post(self.endpoint("/api/accounts/oauth/token"))
            .form(fields)
            .send()
            .await
            .map_err(|_| OFFLINE)?;
        if !response.status().is_success() {
            if response.status().is_server_error()
                || response.status() == StatusCode::TOO_MANY_REQUESTS
            {
                return Err(OFFLINE);
            }
            if fields.contains(&("grant_type", "refresh_token"))
                && let Ok(problem) =
                    decode::<Value>("OAuthProblem", &bounded(response, 32 * 1024).await?)
                && terminal_refresh_error(&problem)
            {
                return Err(EXPIRED);
            }
            return Err(SIGN_IN);
        }
        let result: Grant =
            decode("OAuthGrant", &bounded(response, 128 * 1024).await?).map_err(|_| INVALID)?;
        if !result.token_type.eq_ignore_ascii_case("bearer") {
            return Err(INVALID);
        }
        Ok(result)
    }

    pub async fn finish(&self, data: Callback) -> Result<&'static str> {
        check("ChatGPTInput", &"callback")?;
        check("ChatGPTCallback", &data).map_err(|_| INVALID)?;
        let mut state = self.state.lock().await;
        if !state.attempt.as_ref().is_some_and(|a| {
            a.state == data.state && a.started.elapsed() < Duration::from_secs(600)
        }) {
            return Err(INVALID);
        }
        let attempt = state.attempt.take().ok_or(INVALID)?;
        if let Some(error) = data.error {
            return Ok(if error == "access_denied" {
                "denied"
            } else {
                "failed"
            });
        }
        let code = data.code.as_deref().ok_or(INVALID)?;
        let client = match (&state.account.client, data.client_id) {
            (Some(prior), Some(next)) if prior != &next => return Err(INVALID),
            (Some(prior), _) => prior.clone(),
            (None, Some(id)) if id != DYNAMIC => id,
            _ => return Err(INVALID),
        };
        // Keep the issued registration for a later attempt even if this code expires.
        state.account.client = Some(client.clone());
        self.save(&state.account)?;
        let grant = self
            .grant(&[
                ("grant_type", "authorization_code"),
                ("client_id", &client),
                ("code", code),
                ("code_verifier", &attempt.verifier),
                ("redirect_uri", &self.callback_url()),
                ("resource", RESOURCE),
            ])
            .await?;
        let identity = grant.id_token.ok_or(INVALID)?;
        let claims = self
            .validate_id(&identity, &client, Some(&attempt.nonce))
            .await?;
        if state
            .account
            .subject
            .as_ref()
            .is_some_and(|id| *id != claims.sub)
        {
            return Ok("mismatch");
        }
        let permitted = permits(grant.scope.as_deref().unwrap_or_default());
        state.account.subject = Some(claims.sub);
        state.account.label = claims.email.as_deref().and_then(|mail| {
            let (user, domain) = mail.split_once('@')?;
            Some(format!(
                "{}…@{}",
                user.chars().next()?,
                domain.chars().take(80).collect::<String>()
            ))
        });
        state.account.session = Some(Session {
            id: Uuid::new_v4().to_string(),
            access: grant.access_token,
            refresh: grant.refresh_token,
            identity,
            pending_identity: None,
            permitted,
            expires: now().saturating_add(grant.expires_in),
            refresh_after: grant.earliest_refresh_at,
        });
        state.catalog = None;
        self.save(&state.account)?;
        if !permitted {
            return Ok("permission");
        }
        let status = self.availability(&mut state).await;
        if status != "ready" {
            return Ok(status);
        }
        if state.account.welcomed {
            return Ok("connected");
        }
        state.account.welcomed = true;
        self.save(&state.account)?;
        Ok("welcome")
    }

    async fn confirm_rotation(&self, account: &mut Account) -> Result<()> {
        let Some(pending) = account
            .session
            .as_ref()
            .and_then(|session| session.pending_identity.as_deref())
        else {
            return Ok(());
        };
        let claims = self
            .validate_id(pending, account.client.as_deref().ok_or(SIGN_IN)?, None)
            .await
            .map_err(|e| {
                if e.message == INVALID.message {
                    SIGN_IN
                } else {
                    e
                }
            })?;
        if account.subject.as_deref() != Some(&claims.sub) {
            return Err(SIGN_IN);
        }
        let session = account.session.as_mut().ok_or(SIGN_IN)?;
        session.identity = session.pending_identity.take().ok_or(SIGN_IN)?;
        self.save(account)
    }

    async fn access(&self, state: &mut State) -> Result<String> {
        self.confirm_rotation(&mut state.account).await?;
        let session = state.account.session.as_ref().ok_or(SIGN_IN)?;
        if !session.permitted {
            return Err(SIGN_IN);
        }
        let at = now();
        if session.expires > at + 60 || (at < session.refresh_after && at < session.expires) {
            return Ok(session.access.clone());
        }
        if at < session.refresh_after {
            return Err(SIGN_IN);
        }
        let client = state.account.client.as_deref().ok_or(SIGN_IN)?;
        let result = self
            .grant(&[
                ("grant_type", "refresh_token"),
                ("client_id", client),
                ("refresh_token", &session.refresh),
                ("resource", RESOURCE),
            ])
            .await;
        let grant = match result {
            Err(e) if e.message == EXPIRED.message => {
                state.account.session = None;
                state.account.label = None;
                state.catalog = None;
                self.save(&state.account)?;
                return Err(SIGN_IN);
            }
            result => result?,
        };
        let permitted = grant.scope.as_deref().is_none_or(permits);
        let session = state.account.session.as_mut().ok_or(SIGN_IN)?;
        session.access = grant.access_token;
        session.refresh = grant.refresh_token;
        session.expires = now().saturating_add(grant.expires_in);
        session.refresh_after = grant.earliest_refresh_at;
        session.permitted = permitted;
        // A refresh token is single-use. Save its replacement even when signing
        // keys are temporarily unavailable, but never use an unverified identity.
        session.pending_identity = grant.id_token;
        self.save(&state.account)?;
        self.confirm_rotation(&mut state.account).await?;
        if !permitted {
            return Err(SIGN_IN);
        }
        Ok(state
            .account
            .session
            .as_ref()
            .ok_or(SIGN_IN)?
            .access
            .clone())
    }

    async fn availability(&self, state: &mut State) -> &'static str {
        let Some(session) = state.account.session.as_ref() else {
            return "signedOut";
        };
        if !session.permitted {
            return "permission";
        }
        let token = match self.access(state).await {
            Ok(token) => token,
            Err(e) if e.message == SIGN_IN.message => return "reconnect",
            Err(_) => return "offline",
        };
        if let Some((time, status)) = state.catalog
            && time.elapsed() < Duration::from_secs(if status == "ready" { 300 } else { 30 })
        {
            return status;
        }
        let Ok(response) = self
            .http
            .get(self.endpoint("/v1/models"))
            .bearer_auth(token)
            .send()
            .await
        else {
            return "offline";
        };
        match response.status() {
            StatusCode::UNAUTHORIZED => return "reconnect",
            StatusCode::TOO_MANY_REQUESTS => return "limited",
            StatusCode::FORBIDDEN => return "permission",
            StatusCode::OK => {}
            _ => return "offline",
        }
        let Ok(body) = bounded(response, 8 * 1024 * 1024).await else {
            return "offline";
        };
        let Ok(catalog) = decode::<Value>("AccountModels", &body) else {
            return "offline";
        };
        let found = catalog["models"].as_array().is_some_and(|list| {
            list.iter()
                .any(|model| model["slug"] == MODEL && model["visibility"] == "list")
        });
        let status = if found { "ready" } else { "unavailable" };
        state.catalog = Some((Instant::now(), status));
        status
    }

    pub async fn status(&self, local: bool) -> Result<Value> {
        check("ChatGPTInput", &"status")?;
        let mut state = self.state.lock().await;
        let status = self.availability(&mut state).await;
        let label = if state.account.session.is_some() {
            state.account.label.as_deref()
        } else {
            None
        };
        let value =
            json!({"state":status,"local":local,"port":self.port,"account":label,"model":MODEL});
        check("ChatGPTOutput", &value)?;
        Ok(value)
    }

    pub async fn start_analysis(&self) -> Result<String> {
        let mut state = self.state.lock().await;
        match self.availability(&mut state).await {
            "ready" => Ok(state.account.session.as_ref().ok_or(SIGN_IN)?.id.clone()),
            "offline" => Err(OFFLINE),
            "limited" => Err(LIMIT),
            "unavailable" => Err(NO_MODEL),
            _ => Err(SIGN_IN),
        }
    }

    pub async fn token(&self, session_id: &str) -> Result<String> {
        let mut state = self.state.lock().await;
        if !state
            .account
            .session
            .as_ref()
            .is_some_and(|s| s.id == session_id)
        {
            return Err(SIGN_IN);
        }
        if let Some((time, "limited")) = state.catalog
            && time.elapsed() < Duration::from_secs(30)
        {
            return Err(LIMIT);
        }
        self.access(&mut state).await
    }

    pub(crate) async fn inference_failure(&self, session_id: &str, error: Failure) {
        let mut state = self.state.lock().await;
        if state
            .account
            .session
            .as_ref()
            .is_some_and(|s| s.id == session_id)
        {
            if error.code == LIMIT.code {
                state.catalog = Some((Instant::now(), "limited"));
            } else if error.message == SIGN_IN.message {
                state.catalog = None;
            }
        }
    }

    pub async fn disconnect(&self) -> Result<Value> {
        check("ChatGPTInput", &"disconnect")?;
        let mut state = self.state.lock().await;
        state.attempt = None;
        state.catalog = None;
        let mut revoked = true;
        if let (Some(session), Some(client)) = (
            state.account.session.take(),
            state.account.client.as_deref(),
        ) {
            revoked = false;
            for attempt in 0..2 {
                let response = self
                    .http
                    .post(self.endpoint("/api/accounts/oauth/revoke"))
                    .timeout(Duration::from_secs(6))
                    .form(&[
                        ("client_id", client),
                        ("token", session.refresh.as_str()),
                        ("token_type_hint", "refresh_token"),
                    ])
                    .send()
                    .await;
                if let Ok(response) = response {
                    if response.status() == StatusCode::OK {
                        revoked = true;
                        break;
                    }
                    if !response.status().is_server_error() {
                        break;
                    }
                }
                if attempt == 0 {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                }
            }
        }
        state.account.label = None;
        self.save(&state.account)?;
        let response = json!({"revoked":revoked});
        check("DisconnectOutput", &response)?;
        Ok(response)
    }
}
