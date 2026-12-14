use crate::{
    contract::{Failure, Result, check, decode},
    media::{Media, tool},
};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};
use tokio::{fs, time::timeout};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub start_ms: u32,
    pub end_ms: u32,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Transcript {
    pub status: &'static str,
    pub segments: Vec<Segment>,
}

#[derive(Deserialize)]
struct Output {
    transcription: Vec<Line>,
}
#[derive(Deserialize)]
struct Line {
    offsets: Offsets,
    text: String,
}
#[derive(Deserialize)]
struct Offsets {
    from: i64,
    to: i64,
}

fn speech_lines(output: Output, duration: u32) -> Vec<Segment> {
    let mut segments = Vec::new();
    for line in output.transcription {
        let text = line.text.trim();
        let from = line.offsets.from.clamp(0, duration as i64) as u32;
        let to = line.offsets.to.clamp(0, duration as i64) as u32;
        if to <= from
            || text.is_empty()
            || !text.chars().any(char::is_alphabetic)
            || (text.starts_with('[') && text.ends_with(']'))
            || (text.starts_with('(') && text.ends_with(')'))
            || text.starts_with('♪')
        {
            continue;
        }
        // Keep the recognizer's offsets for every sentence in the same utterance.
        // This avoids pretending to know word timings that Whisper did not supply.
        for part in sentences(text) {
            if part.len() < 2 || !part.chars().any(char::is_alphabetic) {
                continue;
            }
            segments.push(Segment {
                start_ms: from,
                end_ms: to,
                text: part.to_owned(),
            });
        }
    }
    segments
}

fn sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut begin = 0;
    for (i, c) in text.char_indices() {
        if !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let end = i + 1;
        if !text[end..].starts_with(char::is_whitespace) {
            continue;
        }
        let part = text[begin..end].trim();
        let last = part.split_whitespace().last().unwrap_or("");
        if (last.matches('.').count() > 1 && !last.contains(char::is_numeric))
            || matches!(last, "Mr." | "Mrs." | "Ms." | "Dr." | "Prof." | "St.")
        {
            continue;
        }
        parts.push(part);
        begin = end;
    }
    if !text[begin..].trim().is_empty() {
        parts.push(text[begin..].trim());
    }
    parts
}

fn audible(wav: &[u8]) -> bool {
    // Only inspect PCM from our fixed-format FFmpeg output. Ignore headers.
    wav.get(128..)
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|sample| i16::from_le_bytes(**sample).unsigned_abs() > 80)
        .take(320)
        .count()
        == 320
}

async fn recognize(dir: &Path, media: &Media, model: &Path) -> Result<Vec<Segment>> {
    let wav = dir.join("audio.wav");
    if !audible(&fs::read(&wav).await?) {
        return Ok(vec![]);
    }
    let mut cmd = tool("whisper-cli");
    if std::env::var_os("VERITY_CPU").is_some() {
        cmd.arg("-ng");
    }
    cmd.arg("-m")
        .arg(model)
        .arg("-f")
        .arg(wav)
        .args(["-l", "en", "-t", "4", "-oj", "-np", "-of"])
        .arg(dir.join("speech"));
    let exit = timeout(Duration::from_secs(1200), cmd.status())
        .await
        .map_err(|_| Failure::timeout())??;
    if !exit.success() {
        return Err(Failure::unavailable());
    }
    let result = dir.join("speech.json");
    if fs::metadata(&result).await?.len() > 8_000_000 {
        return Err(Failure::internal());
    }
    let output = decode("WhisperOutput", &fs::read(result).await?)?;
    Ok(speech_lines(output, media.duration_ms))
}

pub async fn transcribe(dir: &Path, media: &Media, model: &Path) -> Result<Transcript> {
    check("TranscriptionInput", media)?;
    let (status, segments) = if !media.has_audio {
        ("noAudio", vec![])
    } else {
        let speech = recognize(dir, media, model).await;
        let _ = fs::remove_file(dir.join("audio.wav")).await;
        let _ = fs::remove_file(dir.join("speech.json")).await;
        match speech {
            Ok(segments) if segments.is_empty() => ("silent", vec![]),
            Ok(segments) => ("speech", segments),
            Err(_) => ("unavailable", vec![]),
        }
    };
    let transcript = Transcript { status, segments };
    check("TranscriptionOutput", &transcript)?;
    Ok(transcript)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splits_sentences_without_inventing_timestamps() {
        let result = speech_lines(
            Output {
                transcription: vec![
                    Line {
                        text: "[MUSIC]".into(),
                        offsets: Offsets { from: 0, to: 20 },
                    },
                    Line {
                        text: " I paid $1.50. Dr. Hill saw it! ".into(),
                        offsets: Offsets {
                            from: 100,
                            to: 3000,
                        },
                    },
                ],
            },
            2000,
        );
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].text, "I paid $1.50.");
        assert_eq!(result[1].text, "Dr. Hill saw it!");
        assert_eq!((result[1].start_ms, result[1].end_ms), (100, 2000));
    }

    #[test]
    fn silent_pcm_is_not_sent_to_whisper() {
        assert!(!audible(&[0; 4096]));
        assert!(audible(&[10; 4096]));
    }
}
