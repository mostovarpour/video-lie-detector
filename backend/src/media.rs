use crate::{
    contract::{Failure, Result, check, decode},
    intake::Acquired,
};
use serde::Serialize;
use serde_json::Value;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{fs, process::Command, time::timeout};

pub const LIMIT_SECONDS: u32 = 3600;
const LIMIT: u32 = LIMIT_SECONDS * 1000;
const BAD_MEDIA: Failure = Failure::new(
    "unsupported",
    "Choose a playable MP4, MOV, WebM, MKV or AVI video. Audio-only files and playlists are not supported.",
);
pub const TOO_LONG: Failure = Failure::new(
    "tooLong",
    "Verity can analyze up to 60 minutes. Choose a shorter video or upload an excerpt.",
);
const INPUT_RULES: &[&str] = &[
    "-protocol_whitelist",
    "file",
    "-format_whitelist",
    "mov,matroska,webm,avi",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    pub duration_ms: u32,
    pub has_audio: bool,
    pub frame_times_ms: Vec<u32>,
}

pub fn tool(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null());
    cmd
}

async fn probe(path: &Path) -> Result<(u32, bool)> {
    let mut probe = tool("ffprobe");
    probe
        .args(["-v", "error"])
        .args(INPUT_RULES)
        .arg("-show_entries")
        .arg("format=duration:stream=codec_type,codec_name,width,height:stream_disposition=attached_pic")
        .args(["-of", "json"])
        .arg(path)
        .stdout(Stdio::piped());
    let data = timeout(Duration::from_secs(25), probe.output())
        .await
        .map_err(|_| Failure::timeout())?
        .map_err(|_| Failure::unavailable())?;
    if !data.status.success() || data.stdout.len() > 512 * 1024 {
        return Err(BAD_MEDIA);
    }
    let value: Value = decode("ProbeOutput", &data.stdout).map_err(|_| BAD_MEDIA)?;
    let streams = value["streams"].as_array().ok_or(BAD_MEDIA)?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1)
        .ok_or(BAD_MEDIA)?;
    let (w, h) = (
        video["width"].as_u64().unwrap_or(0),
        video["height"].as_u64().unwrap_or(0),
    );
    if w < 2 || h < 2 || w > 8192 || h > 8192 || w * h > 18_000_000 {
        return Err(Failure::new(
            "unsupported",
            "The video dimensions are unsupported. Try exporting at 1080p.",
        ));
    }
    let duration = value["format"]["duration"]
        .as_str()
        .and_then(|v| v.parse::<f64>().ok());
    if duration.is_some_and(|n| !n.is_finite() || n > LIMIT_SECONDS as f64) {
        return Err(TOO_LONG);
    }
    // Some valid WebM recordings omit their duration. Verify it again after encoding.
    let ms = (duration.unwrap_or_default() * 1000.0).round() as u32;
    Ok((ms, streams.iter().any(|s| s["codec_type"] == "audio")))
}

fn ffmpeg() -> Command {
    let mut cmd = tool("ffmpeg");
    cmd.args([
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-y",
        "-filter_threads",
        "2",
    ]);
    cmd
}

async fn run(cmd: &mut Command, seconds: u64) -> Result<()> {
    let exit = timeout(Duration::from_secs(seconds), cmd.status())
        .await
        .map_err(|_| Failure::timeout())?
        .map_err(|_| Failure::unavailable())?;
    if exit.success() {
        Ok(())
    } else {
        Err(BAD_MEDIA)
    }
}

pub fn frame_path(dir: &Path, index: usize) -> std::path::PathBuf {
    dir.join(format!("frame-{index}.jpg"))
}

fn sample_times(duration: u32) -> Vec<u32> {
    let count = match duration {
        0..=1_999 => 1,
        2_000..=7_999 => 2,
        8_000..=39_999 => 4,
        40_000..=119_999 => 6,
        120_000..=299_999 => 8,
        _ => 12,
    };
    (0..count)
        .map(|i| (2 * i + 1) * duration / (2 * count))
        .collect()
}

// Target at most 405 MB including audio. Leave headroom for the muxer and
// encoder buffer below FFmpeg's independent 450 MB hard ceiling.
fn playback_kbps(duration_ms: u32) -> u32 {
    let seconds = if duration_ms == 0 {
        LIMIT_SECONDS
    } else {
        duration_ms.div_ceil(1000)
    };
    (3_240_000 / seconds).saturating_sub(128).min(2400)
}

pub async fn prepare(input: &Acquired, dir: &Path) -> Result<Media> {
    check("MediaInput", input)?;
    let source = dir.join("source");
    let soundtrack = dir.join("soundtrack");
    let playback = dir.join("video.mp4");
    let (original_duration, _) = probe(&source).await?;
    let kbps = playback_kbps(original_duration);
    let mut cmd = ffmpeg();
    cmd.args(INPUT_RULES)
        .args(["-threads", "3", "-max_pixels", "18000000", "-i"])
        .arg(&source);
    if soundtrack.is_file() {
        cmd.args(INPUT_RULES)
            .arg("-i")
            .arg(&soundtrack)
            .args(["-map", "0:V:0", "-map", "1:a:0"]);
    } else {
        cmd.args(["-map", "0:V:0", "-map", "0:a:0?"]);
    }
    // Never serve the original or trust a container's reported duration on its own.
    let scale = concat!(
        "scale=w='min(1280,iw)':h='min(1280,ih)':",
        "force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1",
    );
    cmd.args([
        "-sn",
        "-dn",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-t",
        &(LIMIT_SECONDS + 1).to_string(),
    ])
    .args([
        "-vf", scale, "-fpsmax", "30", "-c:v", "libx264", "-preset", "veryfast",
    ])
    .args([
        "-crf",
        "22",
        "-maxrate",
        &format!("{kbps}k"),
        "-bufsize",
        &format!("{}k", kbps * 2),
    ])
    .args(["-threads", "3", "-pix_fmt", "yuv420p"])
    .args(["-c:a", "aac", "-b:a", "128k", "-ac", "2", "-ar", "48000"])
    .args(["-movflags", "+faststart", "-fs", "450000000"])
    .arg(&playback);
    run(&mut cmd, 900).await?;
    let (duration_ms, has_audio) = probe(&playback).await?;
    if duration_ms == 0 || duration_ms > LIMIT || duration_ms + 1500 < original_duration {
        return Err(BAD_MEDIA);
    }
    fs::remove_file(&source).await?;
    if soundtrack.exists() {
        fs::remove_file(&soundtrack).await?;
    }
    if has_audio {
        run(
            ffmpeg()
                .args(INPUT_RULES)
                .arg("-i")
                .arg(&playback)
                .args([
                    "-map",
                    "0:a:0",
                    "-vn",
                    "-af",
                    "aresample=async=1:first_pts=0",
                    "-ar",
                    "16000",
                    "-ac",
                    "1",
                    "-c:a",
                    "pcm_s16le",
                    "-t",
                    &LIMIT_SECONDS.to_string(),
                ])
                .arg(dir.join("audio.wav")),
            120,
        )
        .await?;
    }
    let mut frame_times_ms = Vec::new();
    for at in sample_times(duration_ms) {
        let path = frame_path(dir, frame_times_ms.len());
        run(
            ffmpeg()
                .args(INPUT_RULES)
                .args([
                    "-threads",
                    "2",
                    "-ss",
                    &format!("{:.3}", at as f64 / 1000.0),
                    "-i",
                ])
                .arg(&playback)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=640:640:force_original_aspect_ratio=decrease",
                    "-q:v",
                    "3",
                    "-threads",
                    "1",
                ])
                .arg(&path),
            30,
        )
        .await?;
        // A very low frame rate or trailing audio can leave a seek past the last frame.
        if path.is_file() {
            frame_times_ms.push(at);
        }
    }
    if frame_times_ms.is_empty() {
        run(
            ffmpeg()
                .args(INPUT_RULES)
                .arg("-i")
                .arg(&playback)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=640:640:force_original_aspect_ratio=decrease",
                    "-q:v",
                    "3",
                ])
                .arg(frame_path(dir, 0)),
            30,
        )
        .await?;
        if !frame_path(dir, 0).is_file() {
            return Err(BAD_MEDIA);
        }
        frame_times_ms.push(0);
    }
    let media = Media {
        duration_ms,
        has_audio,
        frame_times_ms,
    };
    check("MediaOutput", &media)?;
    Ok(media)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{intake::Source, transcribe};

    #[tokio::test]
    #[ignore = "requires a full FFmpeg build with libx264, libvpx and FFprobe"]
    async fn real_container_round_trips_and_silent_clips() {
        for (container, codec, audio) in [
            ("mp4", "libx264", true),
            ("mov", "libx264", true),
            ("webm", "libvpx", false),
            ("matroska", "libx264", false),
            ("avi", "mpeg4", false),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let dir = temp.path();
            let src = dir.join("source");
            let mut command = ffmpeg();
            command.args(["-f", "lavfi", "-i", "testsrc2=size=240x320:rate=12"]);
            if audio {
                command.args([
                    "-f",
                    "lavfi",
                    "-i",
                    "anullsrc=channel_layout=mono:sample_rate=16000",
                    "-c:a",
                    "aac",
                ]);
            }
            command
                .args(["-c:v", codec, "-t", "2.5", "-f", container])
                .arg(&src);
            assert!(
                command.status().await.unwrap().success(),
                "could not generate {container}"
            );
            let acquired = Acquired {
                source: Source {
                    kind: "upload",
                    name: format!("short.{container}"),
                },
                bytes: fs::metadata(&src).await.unwrap().len(),
            };
            let media = prepare(&acquired, dir).await.unwrap();
            assert_eq!(media.has_audio, audio);
            assert!((2400..2700).contains(&media.duration_ms));
            assert_eq!(media.frame_times_ms.len(), 2);
            assert!(frame_path(dir, 0).is_file() && frame_path(dir, 1).is_file());
            assert!(dir.join("video.mp4").is_file() && !src.exists());
            let transcript = transcribe::transcribe(dir, &media, &dir.join("no-model"))
                .await
                .unwrap();
            assert_eq!(transcript.status, if audio { "silent" } else { "noAudio" });
            assert!(transcript.segments.is_empty());
            assert!(!dir.join("audio.wav").exists());
        }
    }

    #[tokio::test]
    #[ignore = "requires FFmpeg and FFprobe"]
    async fn duration_limit_is_checked_before_transcoding() {
        let temp = tempfile::tempdir().unwrap();
        let src = temp.path().join("source");
        run(
            ffmpeg()
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    "color=size=32x32:rate=1/30",
                    "-t",
                    &(LIMIT_SECONDS + 60).to_string(),
                    "-c:v",
                    "libx264",
                    "-f",
                    "mp4",
                ])
                .arg(&src),
            15,
        )
        .await
        .unwrap();
        let error = probe(&src).await.unwrap_err();
        assert_eq!(error.message, TOO_LONG.message);
    }

    #[test]
    fn longer_videos_stay_inside_the_storage_and_contract_limits() {
        assert_eq!(
            crate::contract::schema("ClipSeconds")["maximum"],
            LIMIT_SECONDS
        );
        assert_eq!(crate::contract::schema("Millis")["maximum"], LIMIT);
        for ms in [19_000, 1_548_000, 3_000_000, LIMIT] {
            let rate = playback_kbps(ms);
            assert!((700..=2400).contains(&rate));
            assert!(u64::from(rate + 128) * u64::from(ms) / 8 <= 405_000_000);
            assert!(check("Millis", &ms).is_ok());
        }
        assert!(check("Millis", &(LIMIT + 1)).is_err());
    }

    #[test]
    fn frames_are_ordered_and_inside_the_clip() {
        for ms in [1, 1000, 4000, 22_000, 300_000, LIMIT] {
            let samples = sample_times(ms);
            assert!((1..=12).contains(&samples.len()));
            assert!(samples.iter().all(|n| *n < ms));
            assert!(samples.windows(2).all(|w| w[0] < w[1]));
        }
    }
}
