# Component definitions

These Markdown files define the data passed between the pieces of Verity. Each numbered file links to its implementation, documents its behavior and includes an executable TypeScript block with Zod input and output schemas. The number sets the dependency order.

| Component | Responsibility |
| --- | --- |
| [01 · Intake](01-intake.md) | Validate one upload, public link or sample and optional reference notes. |
| [02 · Download](02-download.md) | Resolve supported watch pages and fetch a bounded public media file. |
| [03 · Media](03-media.md) | Inspect actual streams, transcode for playback and extract audio and stills. |
| [04 · Transcription](04-transcription.md) | Turn English audio into timestamped statements. |
| [05 · Vision](05-vision.md) | Read each sampled image independently of the transcript. |
| [06 · Inference](06-inference.md) | Compare windows of statements, frame readings and notes using the selected model. |
| [07 · Source verification](07-linking.md) | Check each proposed pair of excerpts against its sources. |
| [08 · Assessment](08-assessment.md) | Combine supported comparisons and basic consistency checks into a report. |
| [09 · Jobs](09-jobs.md) | Queue work, maintain private temporary files, cancel and expire reports. |
| [10 · HTTP](10-http.md) | Serve the UI, status, analyses, video ranges and images. |
| [11 · Access](11-access.md) | Check the local host, Tailscale identity and browser origin. |
| [12 · Browser client](12-browser-client.md) | Encode submissions and validate responses in the browser. |
| [13 · Source picker](13-browser-source.md) | Preview a file or sample and collect a link and optional notes. |
| [14 · Progress](14-browser-progress.md) | Display upload measurements and processing stages. |
| [15 · Review](15-browser-report.md) | Present findings and link evidence to the original media. |
| [16 · Player](16-browser-player.md) | Stream a protected video and seek to evidence timestamps. |
| [17 · History](17-browser-history.md) | Keep a limited browser-local list and confirm deletion. |
| [18 · Browser shell](18-browser-shell.md) | Navigate between analyses, manage polling and show dialogs. |
| [19 · Export](19-browser-export.md) | Produce a readable text report without a private link. |
| [20 · Private links](20-browser-private-link.md) | Build a report link for the owner's other devices. |
| [21 · ChatGPT connection](21-chatgpt.md) | Authorize plan access on the host and manage the session and model catalog. |
| [22 · Astra](22-astra.md) | Stream structured readings and comparisons from GPT-6.3 Astra. |
| [23 · Model picker](23-browser-model.md) | Choose local analysis or Astra on each browser and show plan controls. |

## Change a component

1. Edit the numbered Markdown file first. For a new component, add one `## Contract` heading and one fenced `ts` block. Export named Zod values with `export const` and include names ending in `Input` and `Output`. Reuse earlier definitions. Include `-browser-` in the filename for browser-only schemas.
2. Run `npm run contracts`. The [generator](../scripts/contracts.ts) extracts the blocks, creates [TypeScript parsers and inferred types](../contracts/index.ts) and exports the cross-language subset to [JSON Schema](../contracts/server.json) using [Zod's draft 2020-12 conversion](https://zod.dev/json-schema).
3. Update the Rust or TypeScript implementation and the relevant tests. Rust [compiles the validators](../backend/src/contract.rs) from the embedded bundle. Rebuild the binary after any shared contract change. The browser imports the Zod schemas directly.
4. Run `npm test`, `npm run typecheck` and `cargo test --locked`. Include both generated files in the change. `npm run contracts:check` fails if either one is stale.

Keep browser-specific types such as `File` and custom Zod refinements in browser definitions. Shared schemas describe serializable data. Files travel as binary streams with validated metadata. The server separately enforces stream sizes, network destinations, index validity, timing and other checks that require access to actual resources.

The generator executes local TypeScript from the definitions during a build. Treat edits to these files as code changes. No supplied video or user notes are interpreted as code.
