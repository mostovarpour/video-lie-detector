use crate::{
    contract::{Failure, Result, check, decode},
    download,
};
use axum::{
    body::to_bytes,
    extract::{FromRequest, Multipart, Request},
    http::header,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::{
    fs::{self, File},
    io::AsyncWriteExt,
};

pub const MAX_BYTES: u64 = 500_000_000;
const METADATA_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    #[default]
    Local,
    Astra,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase", tag = "kind", deny_unknown_fields)]
pub enum Input {
    Upload {
        name: String,
        bytes: u64,
        notes: String,
        #[serde(default)]
        engine: Engine,
    },
    Url {
        url: String,
        notes: String,
        #[serde(default)]
        engine: Engine,
    },
    Sample {
        notes: String,
        #[serde(default)]
        engine: Engine,
    },
}

#[derive(Clone, Debug, Serialize)]
pub struct Source {
    pub kind: &'static str,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Acquired {
    pub source: Source,
    pub bytes: u64,
}

impl Input {
    pub fn engine(&self) -> Engine {
        match self {
            Self::Url { engine, .. }
            | Self::Upload { engine, .. }
            | Self::Sample { engine, .. } => *engine,
        }
    }

    pub fn source(&self) -> Result<Source> {
        let (kind, name) = match self {
            Self::Upload { name, .. } => {
                let display = name.rsplit(['/', '\\']).next().unwrap_or("").trim();
                if display.is_empty() || display.chars().any(char::is_control) {
                    return Err(Failure::invalid());
                }
                ("upload", display.to_owned())
            }
            Self::Url { url, .. } => {
                let parsed = download::parse(url)?;
                let host = parsed.host_str().ok_or_else(Failure::invalid)?;
                (
                    "url",
                    host.trim_start_matches("www.").chars().take(160).collect(),
                )
            }
            Self::Sample { .. } => ("sample", "The Friday pickup".into()),
        };
        Ok(Source { kind, name })
    }

    pub fn references(&self) -> Result<Vec<String>> {
        let (Self::Url { notes, .. } | Self::Upload { notes, .. } | Self::Sample { notes, .. }) =
            self;
        let lines: Vec<String> = notes
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect();
        check("References", &lines)
            .map_err(|_| Failure::new("invalid", "Use at most 30 lines of reference notes."))?;
        Ok(lines)
    }

    pub async fn acquire(&self, dir: &Path, sample: &Path) -> Result<Acquired> {
        let file = dir.join("source");
        let bytes = match self {
            Self::Url { url, .. } => download::fetch(url, dir).await?,
            Self::Upload { bytes, .. } => *bytes,
            Self::Sample { .. } => fs::copy(sample, &file)
                .await
                .map_err(|_| Failure::new("unavailable", "The sample video is unavailable."))?,
        };
        let result = Acquired {
            source: self.source()?,
            bytes,
        };
        check("IntakeOutput", &result)?;
        Ok(result)
    }
}

pub async fn receive(req: Request, dir: &Path) -> Result<Input> {
    let content = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|s| s.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let input = match content.as_str() {
        "application/json" => {
            let data = to_bytes(req.into_body(), METADATA_BYTES)
                .await
                .map_err(|_| Failure::invalid())?;
            let input = decode("IntakeInput", &data)?;
            if matches!(input, Input::Upload { .. }) {
                return Err(Failure::invalid());
            }
            input
        }
        "multipart/form-data" => {
            let mut form = Multipart::from_request(req, &())
                .await
                .map_err(|_| Failure::invalid())?;
            let mut meta = form
                .next_field()
                .await
                .map_err(multipart_error)?
                .ok_or_else(Failure::invalid)?;
            if meta.name() != Some("metadata") {
                return Err(Failure::invalid());
            }
            let mut raw = Vec::new();
            while let Some(chunk) = meta.chunk().await.map_err(multipart_error)? {
                if raw.len() + chunk.len() > METADATA_BYTES {
                    return Err(Failure::invalid());
                }
                raw.extend_from_slice(&chunk);
            }
            drop(meta);
            let input = decode("IntakeInput", &raw)?;
            let Input::Upload { bytes, .. } = input else {
                return Err(Failure::invalid());
            };
            let mut field = form
                .next_field()
                .await
                .map_err(multipart_error)?
                .ok_or_else(Failure::invalid)?;
            if field.name() != Some("video") {
                return Err(Failure::invalid());
            }
            let mut file = File::create(dir.join("source")).await?;
            let mut received = 0;
            while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
                received += chunk.len() as u64;
                if received > MAX_BYTES {
                    return Err(Failure::too_large());
                }
                if received > bytes {
                    return Err(Failure::invalid());
                }
                file.write_all(&chunk).await?;
            }
            file.flush().await?;
            drop(field);
            if received != bytes || form.next_field().await.map_err(multipart_error)?.is_some() {
                return Err(Failure::invalid());
            }
            input
        }
        _ => return Err(Failure::invalid()),
    };
    input.source()?;
    input.references()?;
    Ok(input)
}

fn multipart_error(error: axum::extract::multipart::MultipartError) -> Failure {
    if error.status().as_u16() == 413 {
        Failure::too_large()
    } else {
        Failure::invalid()
    }
}
