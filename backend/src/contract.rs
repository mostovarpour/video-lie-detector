//! The Markdown definitions generate both the browser parsers and this validator set.
use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use jsonschema::Validator;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock};

static SCHEMAS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../contracts/server.json"))
        .expect("generated schema bundle")
});
static VALIDATORS: LazyLock<HashMap<String, Validator>> = LazyLock::new(|| {
    SCHEMAS
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, schema)| {
            (
                name.clone(),
                jsonschema::validator_for(schema)
                    .unwrap_or_else(|_| panic!("invalid schema for {name}")),
            )
        })
        .collect()
});

pub type Result<T> = std::result::Result<T, Failure>;

pub fn schema(name: &str) -> &'static Value {
    &SCHEMAS[name]
}

pub fn validate(name: &str, value: &Value) -> Result<()> {
    if VALIDATORS[name].is_valid(value) {
        Ok(())
    } else {
        // Validators' debug output can include sensitive user data.
        eprintln!("Contract rejected a value in {name}");
        Err(Failure::internal())
    }
}

pub fn check(name: &str, value: &impl Serialize) -> Result<()> {
    validate(
        name,
        &serde_json::to_value(value).map_err(|_| Failure::internal())?,
    )
}

pub fn decode<T: DeserializeOwned>(name: &str, bytes: &[u8]) -> Result<T> {
    let value: Value = serde_json::from_slice(bytes).map_err(|_| Failure::invalid())?;
    validate(name, &value).map_err(|_| Failure::invalid())?;
    serde_json::from_value(value).map_err(|_| Failure::invalid())
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub message: &'static str,
}

impl Failure {
    pub const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    pub fn invalid() -> Self {
        Self::new(
            "invalid",
            "Check the video source and any reference notes, then try again.",
        )
    }

    pub fn internal() -> Self {
        Self::new(
            "internal",
            "The analysis could not be completed. Try again with a shorter clip.",
        )
    }

    pub fn timeout() -> Self {
        Self::new(
            "timeout",
            "This took too long. Try a shorter video or a different link.",
        )
    }

    pub fn too_large() -> Self {
        Self::new("tooLarge", "Choose a video no larger than 500 MB.")
    }

    pub fn missing() -> Self {
        Self::new(
            "notFound",
            "This analysis was deleted, expired, or the server restarted.",
        )
    }

    pub fn unavailable() -> Self {
        Self::new(
            "unavailable",
            "The local video tools are unavailable. Check FFmpeg and FFprobe on the host.",
        )
    }
}

impl From<std::io::Error> for Failure {
    fn from(_: std::io::Error) -> Self {
        Self::internal()
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        let status = match self.code {
            "invalid" => StatusCode::BAD_REQUEST,
            "tooLarge" => StatusCode::PAYLOAD_TOO_LARGE,
            "unavailable" | "chatgpt" => StatusCode::SERVICE_UNAVAILABLE,
            "busy" | "planLimit" => StatusCode::TOO_MANY_REQUESTS,
            "notFound" => StatusCode::NOT_FOUND,
            "download" | "unsupported" | "tooLong" => StatusCode::UNPROCESSABLE_ENTITY,
            "timeout" => StatusCode::REQUEST_TIMEOUT,
            "forbidden" => StatusCode::FORBIDDEN,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        debug_assert!(check("Failure", &self).is_ok());
        (status, Json(self)).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn all_definitions_compile_and_reject_drift() {
        assert!(VALIDATORS.contains_key("JobOutput"));
        assert!(validate("Bytes", &json!(500_000_000)).is_ok());
        assert!(validate("Bytes", &json!(500_000_001)).is_err());
        assert!(validate("JobId", &json!("not-an-id")).is_err());
        assert!(
            validate(
                "JobInput",
                &json!({"kind":"sample","notes":"","other":true})
            )
            .is_err()
        );
    }
}
