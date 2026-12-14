use crate::{
    chatgpt::Connection,
    contract::{Failure, Result, check, decode, schema},
    grounding::{Proposals, Sources, Text, resolve},
    transcribe::Segment,
    vision::Observation,
};

use reqwest::{Client, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::{ops::Range, time::Duration};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Target {
    Statement,
    Reference,
    Frame,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Relation {
    Conflict,
    Match,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Comparison {
    pub claim: usize,
    pub target: Target,
    pub index: usize,
    pub relation: Relation,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Question {
    pub claim: usize,
    pub question: String,
}

#[derive(Default, Debug, Deserialize, Serialize)]
pub struct Suggestions {
    pub comparisons: Vec<Comparison>,
    pub questions: Vec<Question>,
}

#[derive(Deserialize)]
struct Envelope {
    message: Message,
}
#[derive(Deserialize)]
struct Message {
    content: String,
}

const PROMPT: &str = include_str!("prompt.txt");

fn windows(lines: &[Segment], budget: usize) -> Vec<Range<usize>> {
    let mut result = Vec::new();
    let mut start = 0;
    while start < lines.len() {
        let mut end = start;
        let mut bytes = 0;
        while end < lines.len() && bytes < budget {
            bytes += lines[end].text.len() + 32;
            end += 1;
        }
        result.push(start..end);
        if end == lines.len() {
            break;
        }
        start = end - ((end - start) / 4).min(5);
    }
    result
}

pub struct LocalModel {
    client: Client,
    model: String,
}

impl LocalModel {
    pub fn new(model: String) -> Option<Self> {
        if model.is_empty() || model == "off" || model.to_lowercase().contains("cloud") {
            return None;
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(180))
            .build()
            .ok()?;
        Some(Self { model, client })
    }

    pub async fn ask<T: DeserializeOwned>(
        &self,
        prompt: &str,
        content: String,
        images: &[String],
        output: &str,
    ) -> Result<T> {
        let request = json!({
            "model":self.model, "stream":false, "think":false, "format":schema(output),
            "options":{"temperature":0,"num_ctx":8192,"num_predict":1200},
            "messages":[
                {"role":"system","content":prompt},
                {"role":"user","content":content,"images":images},
            ]
        });
        let mut response = self
            .client
            .post("http://127.0.0.1:11434/api/chat")
            .json(&request)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| Failure::unavailable())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| Failure::internal())? {
            if bytes.len() + chunk.len() > 128 * 1024 {
                return Err(Failure::internal());
            }
            bytes.extend_from_slice(&chunk);
        }
        let envelope: Envelope = decode("ModelEnvelope", &bytes)?;
        decode(output, envelope.message.content.as_bytes())
    }
}

#[derive(Clone, Copy)]
pub enum Model<'a> {
    Local(&'a LocalModel),
    Astra(&'a Connection, &'a str),
}

impl Model<'_> {
    pub async fn compare(
        self,
        observations: &[Observation],
        lines: &[Segment],
        notes: &[String],
    ) -> Result<Suggestions> {
        let mut merged = Suggestions::default();
        let budget = match self {
            Self::Astra(..) => 120_000,
            Self::Local(_) => 7800,
        };
        for indices in windows(lines, budget) {
            let input = Sources {
                statements: indices
                    .map(|index| Text {
                        index,
                        text: &lines[index].text,
                    })
                    .collect(),
                observations: observations
                    .iter()
                    .filter(|o| !o.detail.is_empty())
                    .map(|o| Text {
                        index: o.index,
                        text: &o.detail,
                    })
                    .collect(),
                references: notes
                    .iter()
                    .enumerate()
                    .map(|(index, s)| Text { index, text: s })
                    .collect(),
            };
            check("InferenceInput", &input)?;
            let evidence = json!(input).to_string();
            let proposals: Proposals = match self {
                Self::Local(model) => model.ask(PROMPT, evidence, &[], "InferenceOutput").await?,
                Self::Astra(chatgpt, session) => {
                    chatgpt
                        .ask_astra(
                            session,
                            PROMPT,
                            vec![json!({"type":"input_text","text":evidence})],
                            "InferenceOutput",
                        )
                        .await?
                }
            };
            let result = resolve(&input, proposals)?;
            merged.comparisons.extend(result.comparisons);
            merged.questions.extend(result.questions);
        }
        Ok(merged)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_statement_in_a_long_video_is_sent_with_overlapping_context() {
        let lines = vec![
            Segment {
                start_ms: 0,
                end_ms: 1000,
                text: "word ".repeat(50)
            };
            1000
        ];
        let parts = windows(&lines, 7800);
        assert_eq!(windows(&lines[..305], 120_000), vec![0..305]);
        assert!(parts.len() > 10);
        assert!(parts.windows(2).all(|p| p[0].end > p[1].start));
        assert!((0..lines.len()).all(|i| parts.iter().any(|part| part.contains(&i))));
    }
}
