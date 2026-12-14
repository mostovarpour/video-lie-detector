//! Remote links are never given directly to a media decoder.
use crate::{
    contract::{Failure, Result, check, decode},
    intake::MAX_BYTES,
    media::{LIMIT_SECONDS, TOO_LONG},
};
use futures_util::StreamExt;
use reqwest::{Client, StatusCode, header, redirect};
use serde::Deserialize;
use serde_json::json;
use std::{
    net::{IpAddr, Ipv4Addr},
    path::Path,
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    fs::File,
    io::AsyncWriteExt,
    net::lookup_host,
    process::Command,
    time::{sleep, timeout},
};
use url::{Host, Url};

const INVALID: Failure = Failure::new(
    "invalid",
    "Use a public HTTP or HTTPS video link without a login or custom port.",
);
const DOWNLOAD: Failure = Failure::new(
    "download",
    "Could not download the video. Check that the link is public, or upload the file instead.",
);
const PAGE: Failure = Failure::new(
    "download",
    "That link opened a web page. Paste a direct video link or upload the file.",
);
const HOSTED: Failure = Failure::new(
    "download",
    "The video host did not provide a public download. Try a direct link or upload your copy.",
);
const WAIT_FOR_RECORDING: Failure = Failure::new(
    "unsupported",
    "This stream is still live or being prepared. Try the recorded video when it is available.",
);
const YOUTUBE_REFUSED: Failure = Failure::new(
    "download",
    "YouTube declined the media request. Try again later or upload a copy you have permission to use.",
);
const YOUTUBE_UNAVAILABLE: Failure = Failure::new(
    "download",
    "YouTube did not offer a downloadable public video. Check whether the video needs a login or has viewing restrictions.",
);
const YOUTUBE_BUSY: Failure = Failure::new(
    "download",
    "YouTube is temporarily limiting downloads. Wait before trying again or upload the video file.",
);
const PART_SIZE: u64 = 8 * 1024 * 1024;
const CLIENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/137.0.0.0 Safari/537.36";

fn public_v4(addr: Ipv4Addr) -> bool {
    let [a, b, c, _] = addr.octets();
    !matches!(
        (a, b, c),
        (0 | 10 | 127 | 224..=255, _, _)
            | (100, 64..=127, _)
            | (169, 254, _)
            | (172, 16..=31, _)
            | (192, 0, 0 | 2)
            | (192, 88, 99)
            | (192, 168, _)
            | (198, 18 | 19, _)
            | (198, 51, 100)
            | (203, 0, 113)
    )
}

fn public_ip(addr: IpAddr) -> bool {
    match addr {
        IpAddr::V4(v4) => public_v4(v4),
        IpAddr::V6(v6) => {
            // Only native global unicast. Exclude special use, documentation and 6to4.
            let [a, b, ..] = v6.segments();
            (0x2000..=0x3fff).contains(&a)
                && !matches!(
                    (a, b),
                    (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _) | (0x3fff, 0..=0x0fff)
                )
        }
    }
}

pub fn parse(raw: &str) -> Result<Url> {
    let mut url = Url::parse(raw).map_err(|_| INVALID)?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err(INVALID);
    }
    let allowed = match url.host().ok_or(INVALID)? {
        Host::Domain(d) => {
            let domain = d.trim_end_matches('.');
            domain.contains('.')
                && ![
                    ".local",
                    ".localhost",
                    ".internal",
                    ".ts.net",
                    ".home.arpa",
                    ".lan",
                    ".onion",
                ]
                .iter()
                .any(|suffix| domain.ends_with(suffix))
        }
        Host::Ipv4(ip) => public_v4(ip),
        Host::Ipv6(ip) => public_ip(ip.into()),
    };
    if !allowed {
        return Err(INVALID);
    }
    url.set_fragment(None);
    Ok(url)
}

async fn pinned_client(url: &Url) -> Result<Client> {
    let mut client = Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .timeout(Duration::from_secs(150))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .user_agent(CLIENT);
    if let Some(Host::Domain(domain)) = url.host() {
        let port = url.port_or_known_default().ok_or(INVALID)?;
        let addrs: Vec<_> = lookup_host((domain, port))
            .await
            .map_err(|_| DOWNLOAD)?
            .collect();
        if addrs.is_empty() {
            return Err(DOWNLOAD);
        }
        if !addrs.iter().all(|a| public_ip(a.ip())) {
            return Err(INVALID);
        }
        client = client.resolve_to_addrs(domain, &addrs);
    }
    client.build().map_err(|_| DOWNLOAD)
}

// A 206 response is usable only when it continues the same object at exactly
// the requested offset. Neither a short success nor a repeated first chunk
// should reach FFmpeg as a complete recording.
fn content_range(
    value: &str,
    offset: u64,
    requested_end: u64,
    expected_total: Option<u64>,
    budget: u64,
) -> Result<(u64, u64)> {
    let (span, total) = value
        .strip_prefix("bytes ")
        .and_then(|s| s.split_once('/'))
        .ok_or(DOWNLOAD)?;
    let (first, last) = span.split_once('-').ok_or(DOWNLOAD)?;
    let number = |s: &str| s.parse::<u64>().map_err(|_| DOWNLOAD);
    let (first, last, total) = (number(first)?, number(last)?, number(total)?);
    if total > budget {
        return Err(Failure::too_large());
    }
    if first != offset
        || last < first
        || last > requested_end
        || last >= total
        || expected_total.is_some_and(|size| size != total)
    {
        return Err(DOWNLOAD);
    }
    Ok((last + 1, total))
}

struct Stream {
    url: Url,
    size: Option<u64>,
}

async fn download(stream: Stream, dest: &Path, budget: u64, youtube: bool) -> Result<u64> {
    let client = pinned_client(&stream.url).await?;
    transfer(stream, dest, budget, youtube, client).await
}

async fn transfer(
    stream: Stream,
    dest: &Path,
    budget: u64,
    youtube: bool,
    mut client: Client,
) -> Result<u64> {
    let Stream {
        mut url,
        size: mut total,
    } = stream;
    if budget == 0 || total.is_some_and(|size| size > budget) {
        return Err(Failure::too_large());
    }
    let mut file = File::create(dest).await?;
    let mut bytes = 0;
    let mut redirects = 0;
    let mut retries = 0;
    loop {
        let end = (bytes + PART_SIZE).min(total.unwrap_or(budget)) - 1;
        let mut request = client.get(url.clone());
        if youtube {
            request = request.header(header::RANGE, format!("bytes={bytes}-{end}"));
        }
        let response = request.send().await;
        if youtube
            && retries < 2
            && response
                .as_ref()
                .map_or(true, |r| r.status().is_server_error())
        {
            retries += 1;
            sleep(Duration::from_secs(retries)).await;
            continue;
        }
        let response = response.map_err(|_| DOWNLOAD)?;
        let status = response.status();
        if status.is_redirection() {
            if redirects >= 5 {
                return Err(DOWNLOAD);
            }
            redirects += 1;
            let location = response
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or(DOWNLOAD)?;
            let next = url.join(location).map_err(|_| DOWNLOAD)?;
            if url.scheme() == "https" && next.scheme() == "http" {
                return Err(INVALID);
            }
            url = parse(next.as_str())?;
            client = pinned_client(&url).await?;
            continue;
        }
        if !status.is_success() {
            return Err(match (youtube, status) {
                (true, StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED) => YOUTUBE_REFUSED,
                (true, StatusCode::TOO_MANY_REQUESTS) => YOUTUBE_BUSY,
                _ => DOWNLOAD,
            });
        }
        let mime = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|s| s.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if mime.starts_with("text/")
            || mime.contains("html")
            || mime.contains("mpegurl")
            || mime.contains("json")
        {
            return Err(PAGE);
        }
        let length = response.content_length();
        if length.is_some_and(|n| n > budget - bytes) {
            return Err(Failure::too_large());
        }
        let partial = status == StatusCode::PARTIAL_CONTENT;
        let stop = if partial {
            let range = response
                .headers()
                .get(header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .ok_or(DOWNLOAD)?;
            let (next, size) = content_range(
                range,
                bytes,
                if youtube { end } else { budget - 1 },
                total,
                budget,
            )?;
            if !youtube && next != size {
                return Err(DOWNLOAD);
            }
            total = Some(size);
            Some(next)
        } else {
            // A host may ignore Range on the first request and return one full file.
            if bytes != 0 || status != StatusCode::OK {
                return Err(DOWNLOAD);
            }
            total = total.or(length);
            total
        };
        if let (Some(length), Some(stop)) = (length, stop)
            && length != stop - bytes
        {
            return Err(DOWNLOAD);
        }
        let mut body = response.bytes_stream();
        let mut interrupted = false;
        while let Some(chunk) = body.next().await {
            let Ok(chunk) = chunk else {
                interrupted = true;
                break;
            };
            let next = bytes + chunk.len() as u64;
            if next > budget {
                return Err(Failure::too_large());
            }
            if stop.is_some_and(|stop| next > stop) {
                return Err(DOWNLOAD);
            }
            file.write_all(&chunk).await?;
            bytes = next;
        }
        if interrupted || stop.is_some_and(|n| bytes != n) {
            if youtube && partial && retries < 2 && total.is_some_and(|n| bytes < n) {
                retries += 1;
                sleep(Duration::from_secs(retries)).await;
                continue;
            }
            return Err(DOWNLOAD);
        }
        if bytes == 0 {
            return Err(DOWNLOAD);
        }
        if total.is_none_or(|n| n == bytes) {
            file.flush().await?;
            return Ok(bytes);
        }
    }
}

// Give the site extractor only an allowlisted and rebuilt single-video URL.
// All tracking, playlist and arbitrary user-supplied parameters are discarded.
fn watch_page(url: &Url) -> Result<Option<String>> {
    let host = url.host_str().ok_or(INVALID)?.trim_end_matches('.');
    let parts: Vec<_> = url
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect();
    let short = host == "youtu.be" || host == "www.youtu.be";
    if short
        || matches!(
            host,
            "youtube.com"
                | "www.youtube.com"
                | "m.youtube.com"
                | "music.youtube.com"
                | "www.youtube-nocookie.com"
        )
    {
        let id = match parts.as_slice() {
            [id] if short => id.to_string(),
            ["watch"] => url
                .query_pairs()
                .find(|(k, _)| k == "v")
                .ok_or(PAGE)?
                .1
                .into_owned(),
            ["shorts" | "embed" | "live", id] => id.to_string(),
            _ => return Err(PAGE),
        };
        if id.len() != 11
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(PAGE);
        }
        return Ok(Some(format!("https://www.youtube.com/watch?v={id}")));
    }
    if matches!(host, "vimeo.com" | "www.vimeo.com" | "player.vimeo.com") {
        let id = match parts.as_slice() {
            [id] | ["video", id] if id.len() <= 14 && id.chars().all(|c| c.is_ascii_digit()) => id,
            _ => return Err(PAGE),
        };
        return Ok(Some(format!("https://player.vimeo.com/video/{id}")));
    }
    Ok(None)
}

#[derive(Deserialize)]
struct HostedStream {
    url: String,
    available_at: Option<u64>,
    filesize: Option<u64>,
}

#[derive(Deserialize)]
struct HostedSelection {
    duration: Option<f64>,
    live_status: Option<String>,
    url: Option<String>,
    available_at: Option<u64>,
    filesize: Option<u64>,
    requested_formats: Option<Vec<HostedStream>>,
}

struct MediaPlan {
    streams: Vec<Stream>,
    wait: Duration,
    youtube: bool,
}

fn plan(metadata: &[u8], youtube: bool, now: u64) -> Result<MediaPlan> {
    let selection: HostedSelection = decode("HostedSelection", metadata).map_err(|_| HOSTED)?;
    if matches!(
        selection.live_status.as_deref(),
        Some("is_live" | "is_upcoming" | "post_live")
    ) {
        return Err(WAIT_FOR_RECORDING);
    }
    if selection
        .duration
        .is_some_and(|seconds| seconds > f64::from(LIMIT_SECONDS))
    {
        return Err(TOO_LONG);
    }
    let formats = match (selection.url, selection.requested_formats) {
        (Some(url), None) => vec![HostedStream {
            url,
            available_at: selection.available_at,
            filesize: selection.filesize,
        }],
        (None, Some(formats)) => formats,
        _ => return Err(HOSTED),
    };
    let mut available_at = selection.available_at.unwrap_or_default();
    let mut remaining = MAX_BYTES;
    let mut streams = vec![];
    for format in formats {
        let url = parse(&format.url)?;
        if url.scheme() != "https" {
            return Err(INVALID);
        }
        remaining = remaining
            .checked_sub(format.filesize.unwrap_or_default())
            .ok_or_else(Failure::too_large)?;
        available_at = available_at.max(format.available_at.unwrap_or_default());
        streams.push(Stream {
            url,
            size: format.filesize,
        });
    }
    // yt-dlp supplies a Unix timestamp per format. A bare --get-url loses it,
    // and YouTube may reject the entire stream if it is used too early.
    let delay = available_at.saturating_sub(now);
    if delay > 120 {
        return Err(WAIT_FOR_RECORDING);
    }
    Ok(MediaPlan {
        streams,
        wait: Duration::from_secs(delay),
        youtube,
    })
}

async fn media_links(page: &str) -> Result<MediaPlan> {
    let youtube = page.starts_with("https://www.youtube.com/");
    let mut resolver = Command::new("yt-dlp");
    resolver
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .args([
            "--ignore-config",
            "--no-plugin-dirs",
            "--no-playlist",
            "--no-cache-dir",
        ])
        .args([
            "--no-warnings",
            "--socket-timeout",
            "12",
            "--retries",
            "1",
            "--extractor-retries",
            "1",
        ])
        .args(["--js-runtimes", "node", "--user-agent", CLIENT])
        .arg("-f")
        .arg("b[protocol=https][height<=1080]/bv[protocol=https][height<=720]+ba[protocol=https]")
        .args([
            "--simulate",
            "--print",
            "%(.{duration,available_at,live_status,url,requested_formats,filesize})j",
            "--",
            page,
        ]);
    let output = timeout(Duration::from_secs(55), resolver.output())
        .await
        .map_err(|_| Failure::timeout())?
        .map_err(|_| Failure::new(
            "unavailable",
            "This host needs yt-dlp for watch pages. Try a direct video link or upload the file.",
        ))?;
    if !output.status.success() || output.stdout.len() > 256 * 1024 {
        return Err(if youtube { YOUTUBE_UNAVAILABLE } else { HOSTED });
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| HOSTED)?
        .as_secs();
    plan(&output.stdout, youtube, now)
}

pub async fn fetch(raw: &str, dir: &Path) -> Result<u64> {
    check("DownloadInput", &json!({ "url": raw }))?;
    let original = parse(raw)?;
    let plan = match watch_page(&original)? {
        Some(page) => media_links(&page).await?,
        None => MediaPlan {
            streams: vec![Stream {
                url: original,
                size: None,
            }],
            wait: Duration::ZERO,
            youtube: false,
        },
    };
    if !plan.wait.is_zero() {
        sleep(plan.wait).await;
    }
    let mut bytes = 0;
    for (stream, name) in plan.streams.into_iter().zip(["source", "soundtrack"]) {
        bytes += download(stream, &dir.join(name), MAX_BYTES - bytes, plan.youtube).await?;
    }
    check("DownloadOutput", &json!({ "bytes": bytes }))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_stream_honors_availability_even_after_the_old_cutoff() {
        let metadata = json!({
            "duration": 1548, "live_status": "was_live", "available_at": 1006,
            "url": "https://media.example.org/movie", "filesize": 70_493_217,
        })
        .to_string();
        let resolved = plan(metadata.as_bytes(), true, 1000).unwrap();
        assert_eq!(resolved.wait, Duration::from_secs(6));
        assert_eq!(resolved.streams[0].size, Some(70_493_217));
        assert_eq!(
            plan(metadata.as_bytes(), true, 1010).unwrap().wait,
            Duration::ZERO
        );
    }

    #[test]
    fn split_streams_wait_for_both_and_share_a_byte_budget() {
        let mut metadata = json!({
            "requested_formats": [
                {"url":"https://media.example.org/video", "available_at": 30, "filesize": 495_000_000},
                {"url":"https://media.example.org/audio", "available_at": 34, "filesize": 5_000_000}
            ]
        });
        let resolved = plan(metadata.to_string().as_bytes(), true, 25).unwrap();
        assert_eq!(resolved.wait, Duration::from_secs(9));
        assert_eq!(resolved.streams.len(), 2);
        metadata["requested_formats"][1]["filesize"] = json!(5_000_001);
        assert!(
            matches!(plan(metadata.to_string().as_bytes(), true, 25), Err(error) if error.code == "tooLarge")
        );
    }

    #[test]
    fn unreleased_oversized_and_unsafe_streams_fail_before_downloading() {
        let url = "https://media.example.org/movie";
        for (metadata, code) in [
            (json!({"url":url,"live_status":"is_live"}), "unsupported"),
            (
                json!({"url":url,"live_status":"is_upcoming"}),
                "unsupported",
            ),
            (json!({"url":url,"available_at":600}), "unsupported"),
            (json!({"url":url,"duration":3600.5}), "tooLong"),
            (json!({"url":url,"filesize":500_000_001}), "tooLarge"),
            (json!({"url":"https://127.0.0.1/internal"}), "invalid"),
            (json!({"url":"http://media.example.org/video"}), "invalid"),
            (
                json!({"requested_formats":[{"url":url},{"url":"https://host.ts.net/song"}]}),
                "invalid",
            ),
            (json!({"url":url,"filesize":0}), "download"),
            (json!({"url":url,"available_at":"later"}), "download"),
        ] {
            let result = plan(metadata.to_string().as_bytes(), true, 110);
            assert!(
                matches!(result, Err(reason) if reason.code == code),
                "{metadata}"
            );
        }
    }

    #[test]
    fn ranges_must_be_contiguous_and_consistent_with_the_same_file() {
        assert_eq!(
            content_range("bytes 10-19/30", 10, 19, Some(30), 30).unwrap(),
            (20, 30)
        );
        assert_eq!(
            content_range("bytes 20-29/30", 20, 40, None, 50).unwrap(),
            (30, 30)
        );
        for invalid in [
            "bytes 0-9/30",
            "bytes 11-19/30",
            "bytes 10-20/30",
            "bytes 10-19/29",
            "bytes 10-9/30",
            "bytes 10-19/*",
            "bytes 10-19/19",
            "10-19/30",
        ] {
            assert!(
                content_range(invalid, 10, 19, Some(30), 30).is_err(),
                "{invalid}"
            );
        }
        assert_eq!(
            content_range("bytes 0-5/60", 0, 5, None, 50)
                .unwrap_err()
                .code,
            "tooLarge"
        );
    }

    #[tokio::test]
    #[ignore = "requires a loopback HTTP listener"]
    async fn downloads_verified_parts_resumes_an_interruption_and_rejects_a_replay() {
        use axum::{Router, http::HeaderMap, routing::get};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = server.local_addr().unwrap();
        let app = Router::new()
            .route(
                "/media",
                get(|headers: HeaderMap| async move {
                    let (range, body) = match headers[header::RANGE].to_str().unwrap() {
                        "bytes=0-7" => ("bytes 0-3/8", "abcd"),
                        "bytes=4-7" => ("bytes 4-7/8", "efgh"),
                        other => panic!("unexpected range {other}"),
                    };
                    (
                        StatusCode::PARTIAL_CONTENT,
                        [
                            (header::CONTENT_RANGE, range),
                            (header::CONTENT_TYPE, "video/mp4"),
                        ],
                        body,
                    )
                }),
            )
            .route(
                "/interrupted",
                get(|headers: HeaderMap| async move {
                    // Declare an eight-byte range but close the chunked body
                    // after two bytes. The next request has to start at byte 2.
                    let (range, data) = match headers[header::RANGE].to_str().unwrap() {
                        "bytes=0-7" => ("bytes 0-7/8", "ab"),
                        "bytes=2-7" => ("bytes 2-7/8", "cdefgh"),
                        other => panic!("unexpected range {other}"),
                    };
                    let body =
                        axum::body::Body::from_stream(futures_util::stream::once(async move {
                            Ok::<_, std::io::Error>(data)
                        }));
                    (
                        StatusCode::PARTIAL_CONTENT,
                        [
                            (header::CONTENT_RANGE, range),
                            (header::CONTENT_TYPE, "video/mp4"),
                        ],
                        body,
                    )
                }),
            )
            .route(
                "/repeat",
                get(|| async {
                    (
                        StatusCode::PARTIAL_CONTENT,
                        [
                            (header::CONTENT_RANGE, "bytes 0-3/8"),
                            (header::CONTENT_TYPE, "video/mp4"),
                        ],
                        "abcd",
                    )
                }),
            );
        let task = tokio::spawn(async move { axum::serve(server, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source");
        let local = |route: &str| Stream {
            url: Url::parse(&format!("http://{addr}/{route}")).unwrap(),
            size: Some(8),
        };
        let client = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .build()
            .unwrap();
        for route in ["media", "interrupted"] {
            let bytes = transfer(local(route), &path, 8, true, client.clone())
                .await
                .unwrap();
            assert_eq!(bytes, 8);
            assert_eq!(std::fs::read(&path).unwrap(), b"abcdefgh");
        }
        assert!(
            transfer(local("repeat"), &path, 8, true, client)
                .await
                .is_err()
        );
        task.abort();
    }

    #[test]
    fn restrict_destinations() {
        for url in [
            "file:///private/data",
            "javascript:foo",
            "http://localhost/test",
            "http://local/",
            "https://a:b@example.com/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            // Both boundaries of the shared address space used by Tailscale.
            "http://100.64.0.0/",
            "http://100.127.255.255/",
            "https://my-node.ts.net",
            "http://169.254.169.254/",
            "http://0177.0.0.1/",
            "http://[fe80::1]/",
            "http://[fd00::1]/",
            "http://224.0.0.8",
            "http://192.168.0.0/",
            "https://example.com:4449/",
            "http://0x7f000001",
        ] {
            assert!(parse(url).is_err(), "accepted {url}");
        }
        for url in [
            "https://example.org/v?sig=123",
            "https://[2606:4700:4700::1111]/v",
            "http://93.184.216.34/",
        ] {
            assert!(parse(url).is_ok());
        }
    }

    #[test]
    fn extracts_only_an_id_for_supported_sites() {
        let convert = |s: &str| watch_page(&parse(s).unwrap()).unwrap();
        for url in [
            "https://youtu.be/abc-123_DEF?x",
            "https://youtube.com/shorts/abc-123_DEF",
            "https://www.youtube.com/watch?list=a&v=abc-123_DEF",
            "https://www.youtube.com/watch?v=abc-123_DEF&themeRefresh=1",
            "https://m.youtube.com/watch?v=abc-123_DEF&si=other",
        ] {
            assert_eq!(
                convert(url).unwrap(),
                "https://www.youtube.com/watch?v=abc-123_DEF"
            );
        }
        assert_eq!(
            convert("https://player.vimeo.com/video/12930").unwrap(),
            "https://player.vimeo.com/video/12930"
        );
        assert_eq!(convert("https://vimeo.com.example.com/video"), None);
        assert!(watch_page(&parse("https://www.youtube.com/playlist?list=foo").unwrap()).is_err());
    }
}
