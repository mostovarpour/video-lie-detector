# Verity

Verity checks the claims in a video for contradictions. It transcribes English speech, examines sampled frames and compares statements with each other and with any notes you provide. Click a timestamp to replay the relevant moment.

**A video cannot establish that a person intended to deceive.** A discrepancy can come from a correction, another speaker, missing context or a transcription error. Verity makes no judgments from expressions, gaze, body language or vocal stress. For context, see [Vrij, Hartwig and Granhag’s review of nonverbal deception research](https://pubmed.ncbi.nlm.nih.gov/30609913/).

## Try it

1. Open [Verity on the host](http://127.0.0.1:4317/) or use the private HTTPS address printed by `./scripts/tailscale.sh status`.
2. Select **Try a sample video**, upload a file, drop it on the page or choose **Video URL**. The [fictional sample](docs/sample.md) contains a warehouse log and two conflicting arrival times.
3. Optionally select **Add reference notes**. Enter one detail per line, up to 30 nonempty lines and 3,000 characters total. Notes are treated as your account of events and may themselves be inaccurate.
4. Choose **Analysis model**. Verity starts in local mode. To use GPT-6.3 Astra with your ChatGPT plan, connect it once on the host as described below.
5. Select **Analyze video**. Review **Findings**, **Transcript** and **Frames**. Use **Export report** to save a text copy. **Copy link** opens the same report on another device with access to the host.

| Result | Interpretation |
| --- | --- |
| Possible contradiction | At least one pair of statements or pieces of evidence appears inconsistent. Replay both in context. |
| No contradictions found | The available comparisons did not reveal a conflict. Consistency alone cannot establish truth. |
| Insufficient evidence | There was too little usable material for a comparison. Check the recording and the speech engine status. |

### Use GPT-6.3 Astra with ChatGPT

Verity uses [Sign in with ChatGPT for personal apps](https://developers.openai.com/cookbook/articles/sign-in-with-chatgpt). Eligible Plus and Pro accounts can authorize usage under their plan or available credits. Verity checks for [GPT-6.3 Astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra) in the connected account’s model list. ChatGPT or Codex sign-in elsewhere does not give Verity permission. No API key is needed.

1. On the host computer, open [Verity on the loopback address](http://127.0.0.1:4317/). Select **Analysis model** and **Continue with ChatGPT**. The OpenAI page opens in another tab.
2. Sign in on OpenAI’s site, review the permissions and allow Verity to use the plan. Return to Verity and choose **Use GPT-6.3 Astra**. Signing in by itself sends no video for analysis.
3. On each other device, open Verity through Tailscale and choose **Analysis model** and **Use GPT-6.3 Astra**. Each browser remembers its selection. The host manages the account. Every authorized device using Astra draws on that same account.
4. To test it, choose the fictional sample and select **Analyze video**. Check **Review details** for the engine used and verify the two arrival times against the log near 00:08. The text export also names the engine.

| Mode | How it works |
| --- | --- |
| Local | The host runs frame reading and comparison through Ollama with Gemma 4 by default. If the model is unavailable, Verity can still check repeated statements and show frames for review. |
| GPT-6.3 Astra | The host transcribes speech with Whisper. Astra reads up to 12 sampled JPEGs without the transcript. A second step compares those readings, the English transcript and any reference notes. Larger overlapping transcript sections let it compare more distant statements. |

The [ChatGPT plan connection](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations) supports text and images for this workflow. Only choose Astra for material you are comfortable sharing with OpenAI. The video and audio files, source address, filename and private report link stay out of the model requests. Visible faces, text in frames and any personal information in the transcript or notes can still be included. Requests use streaming with response storage disabled. Verity checks the model's proposed quotes against the evidence before displaying them. Either model can miss context or misread details.

If access is unavailable, check the account and plan on the host, then choose **Check again**. If a usage limit is reached, review [ChatGPT usage settings](https://chatgpt.com/settings/usage) or choose **Local analysis**. Failed Astra requests stop the analysis. Verity never switches to another model or billing method automatically. To end the connection for all devices, open **Analysis model** on the host and confirm **Disconnect**. If remote revocation cannot be confirmed, disconnect Verity in ChatGPT settings too.

### Supported inputs

- **Files and links** up to 500 MB and 60 minutes. MP4, MOV, WebM, MKV and AVI are supported when the host can decode their streams. A file can often be analyzed even if the browser cannot preview it.
- **Links** to direct, public HTTP or HTTPS video files on standard ports. With [yt-dlp](https://github.com/yt-dlp/yt-dlp) installed, Verity can also resolve public YouTube watch, Shorts and share links, and some Vimeo pages with downloadable streams. Site restrictions or changes can prevent a download. Upload your own copy in that case. Login-only pages, private network URLs, encrypted streams and playlists are unsupported.
- **Speech** works best with one clear English speaker. The transcript does not identify individual speakers. The vision model reads up to 12 sampled frames, so brief details may be missed. The report may miss context across long transcript sections. Check each quote and frame before relying on a finding.

### YouTube troubleshooting

Paste a single public watch, share or Shorts URL. Verity discards tracking and playlist parameters, waits for the stream’s announced availability and retrieves the video in small verified ranges. You can analyze a finished live recording once YouTube makes it available. Active livestreams and upcoming premieres have to wait.

If the provider temporarily refuses a download, use **Try again** on the failure screen. The current tab can resubmit the link and notes until you navigate away or reload. If a link requires sign-in, use an authorized local copy. For repeated failures across public links on a new host, check that the service can run a current yt-dlp and Node.js. In a running macOS installation, `.runtime/verity.log` records the failed stage and error category without the video URL.

## Install on a new host

Use a current stable Rust toolchain, Node.js 22.18 or newer with npm, FFmpeg with libx264 and AAC, FFprobe, [whisper.cpp](https://github.com/ggml-org/whisper.cpp) with `whisper-cli`, curl and shasum. The project was tested on macOS with Node.js 24.

For local visual analysis, install [Ollama](https://ollama.com/) and run the local service on its default loopback port. Run `ollama pull gemma4` to install the default model. Install yt-dlp if you want to submit supported watch pages. Configure Tailscale and install `jq` if you want private remote access.

From the project directory, build once and start the local server.

```sh
./scripts/setup.sh
./scripts/start.sh
```

Setup installs locked npm dependencies, downloads the English Whisper base weights if needed, checks the download's SHA-256 and builds the frontend and the Rust release. The server listens on [127.0.0.1 port 4317](http://127.0.0.1:4317/). The Rust binary serves the compiled TypeScript app and API together. No cloud AI key is required.

### Use other devices with Tailscale

On macOS, stop a manually started server before installing the login service. Sign the Mac into Tailscale, enable HTTPS for your tailnet if necessary, and run the helper from this checkout.

```sh
./scripts/tailscale.sh up
./scripts/tailscale.sh status
```

Open the printed HTTPS address on an untagged device signed into the same Tailscale account. Keep the Mac awake, the user logged in and Tailscale connected. Start Ollama at login if you want local model analysis after a reboot. Astra works independently of Ollama.

The helper sets up the per-user `dev.verity.video` LaunchAgent and [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) on port 443. It checks for an existing listener first. It leaves other ports intact and keeps Funnel disabled for this route. The Rust server verifies the host and the [identity provided by Serve](https://tailscale.com/docs/features/tailscale-serve). Tagged devices lack a user identity and cannot use this route. Local processes on the host can connect directly to loopback.

| Command | Effect |
| --- | --- |
| `./scripts/tailscale.sh status` | Show the private routes, service state and local status. |
| `./scripts/tailscale.sh restart` | Reload the release binary. Export any reports you want to keep first. |
| `./scripts/tailscale.sh down` | Remove this app’s Serve route and unload its login service. |

For manual hosting, set `VERITY_TAILSCALE_HOST` to the machine’s full DNS name without a scheme or trailing dot. Set `VERITY_TAILSCALE_OWNER` to the exact login of the owning user. Start Verity with both variables and point `tailscale serve --bg --https=443 http://127.0.0.1:4317` at it on an unused HTTPS port. Keep the backend on loopback behind Serve. Avoid proxies that forward client-supplied identity headers.

### Privacy and lifetime

Uploads go to the host. Submitting a URL contacts the provider and its media hosts. FFmpeg and Whisper run locally in both modes. Local mode uses [structured output from Ollama](https://docs.ollama.com/capabilities/structured-outputs) at `127.0.0.1:11434`. Configure a local Ollama model. An explicit Astra submission sends the evidence described above to OpenAI using the host's connection.

Verity stores its own ChatGPT session in `.runtime/jobs-<port>/chatgpt.json` with owner-only permissions on macOS. Protect the host account and keep this file out of source control, logs and support requests. The connection survives a restart. Signing out removes local tokens and keeps the installation and account registration for a later sign-in. Only the direct host browser can start or disconnect a session. Other applications or users with local access to the host's loopback server can also use its connection.

Verity accepts four pending uploads or analyses at once and runs the expensive steps one at a time. Temporary media lives under `.runtime/jobs-<port>/` with a private directory per job. Completed reports are held in memory. The app retains up to 16 recent analyses for up to 24 hours. A server restart clears the history on the server. Expired links stop working immediately and a periodic sweep frees files. After an unclean exit, the next launch cleans abandoned job folders.

**History** is per browser. Local storage holds the model preference, a random report ID, display label, analysis mode, status, result and times. Treat report links as private. Anyone with access to the app and that link can view or delete the analysis. Deleting an analysis also removes its server-side video and frames. A text export stays on the device that downloaded it.

### Configuration

| Environment variable | Default | Purpose |
| --- | --- | --- |
| `VERITY_PORT` | `4317` | Loopback port for a manually started server. The macOS helper uses 4317. |
| `VERITY_WHISPER_MODEL` | `.runtime/models/ggml-base.en.bin` | Path to local Whisper weights for English audio. |
| `VERITY_CPU` | unset | Set to `1` to disable GPU acceleration for Whisper. |
| `VERITY_MODEL` | `gemma4:latest` | Local vision-capable Ollama model. Use `off` for transcript rules and manual frame review. |
| `VERITY_TAILSCALE_HOST` and `VERITY_TAILSCALE_OWNER` | unset | Enable owner-checked remote access. The macOS helper supplies both. |

These variables apply to the process starting the server. The LaunchAgent uses its own environment and the default model paths. If Ollama is unavailable the report identifies the narrower checks used. If Whisper cannot produce speech, Verity still shows the prepared video and frames.

## Develop

The [23 component definitions](component-definitions/README.md) are the source of truth for the Zod schemas. Each numbered Markdown file describes one responsibility, links to its implementation and defines its inputs and outputs. Browser components import the generated schemas and inferred types. Rust embeds the generated JSON Schema subset and validates serialized data alongside its typed structures. Regenerate contracts before rebuilding Rust.

```sh
. ./scripts/env.sh
npm run contracts
npm run build
cargo build --locked
cargo build --locked --release
```

For live UI development, run `npm run dev` alongside a server on port 4317. Vite proxies the API to the same Rust backend. Use the actual loopback port 4317 for ChatGPT sign-in and sign-out. The production app reads `dist/` from disk. Restart the service after rebuilding Rust.

### Checks

```sh
. ./scripts/env.sh
npm test
npm run typecheck
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked -- --include-ignored
npx playwright install chromium
npm run test:e2e
node scripts/smoke.ts
```

Build the frontend and debug server first. The additional Rust tests require a loopback HTTP listener and FFmpeg encoders for the listed formats. Browser checks use an isolated server on 4329 and the local speech engine. Set `VERITY_TEST_BROWSER` to an existing Chromium executable if needed. Set `VERITY_TEST_LINKS=1` to include the real public MP4 check. Set `VERITY_TEST_YOUTUBE` to a public YouTube URL with English speech for a complete download, analysis and playback test. Optionally set `VERITY_TEST_DURATION` to the expected number of seconds to catch truncation.

The smoke script starts another isolated server on 4327. Add `--vision` to exercise local model readings and grounded comparisons. Add `--links` for a public silent MP4 and `--hosted` for a public YouTube video. Only the link tests need network access after setup. The tests remove their reports afterward.

Automated ChatGPT tests use synthetic keys, tokens and inference responses on loopback. They check sign-in, denial, expiration, rotation, model selection, plan limits, evidence validation and revocation. They spend no ChatGPT usage. To check a connected account, use the fictional sample in the deployed app.
