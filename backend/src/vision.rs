use crate::{
    contract::{Result, check},
    inference::Model,
    media::{Media, frame_path},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::Path;
use tokio::fs;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Observation {
    pub index: usize,
    pub at_ms: u32,
    pub detail: String,
}

#[derive(Deserialize)]
struct Reading {
    detail: String,
}

pub async fn read_frames(
    dir: &Path,
    media: &Media,
    model: Option<Model<'_>>,
) -> Result<Vec<Observation>> {
    let model = match model {
        Some(Model::Astra(connection, session)) => {
            return connection.read_batch(session, dir, media).await;
        }
        Some(Model::Local(model)) => model,
        None => return Ok(vec![]),
    };
    let mut observations = Vec::new();
    for (index, at_ms) in media.frame_times_ms.iter().copied().enumerate() {
        check("VisualInput", &json!({"index":index,"atMs":at_ms}))?;
        let image = STANDARD.encode(fs::read(frame_path(dir, index)).await?);
        let reading = model
            .ask::<Reading>(
                include_str!("vision.txt"),
                "Read the visible content of this frame.".to_string(),
                &[image],
                "VisualOutput",
            )
            .await;
        match reading {
            Ok(result) => observations.push(Observation {
                index,
                at_ms,
                detail: result.detail.trim().to_owned(),
            }),
            Err(_) => break,
        }
    }
    check("Observations", &observations)?;
    Ok(observations)
}
