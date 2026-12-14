import { strict as assert } from "node:assert";
import { randomUUID } from "node:crypto";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { resolve } from "node:path";
import { test } from "node:test";
import {
  Bytes,
  ChatGPTOutput,
  AstraInput,
  AstraOutput,
  HistoryInput,
  IntakeInput,
  JobOutput,
  PreviewOutput,
  ResourceInput,
  ReviewInput,
  Submission,
  VisualOutput,
  PrivateLinkOutput,
  type CompleteJob,
} from "../contracts/index.ts";
import { remember } from "../frontend/src/history.ts";
import { clock } from "../frontend/src/format.ts";
import { textReport } from "../frontend/src/export.ts";

const makeReport = (): CompleteJob => ({
  id: randomUUID(),
  status: "complete",
  createdAt: Date.now(),
  expiresAt: Date.now() + 86400000,
  source: { kind: "url", name: "public.example" },
  report: {
    media: { durationMs: 15000, hasAudio: true, frameTimesMs: [8000] },
    transcript: {
      status: "speech",
      segments: [
        { startMs: 1000, endMs: 3000, text: "The box was red." },
        { startMs: 10000, endMs: 14000, text: "The box was blue." },
      ],
    },
    references: ["A reference from a user"],
    observations: [{ index: 0, atMs: 8000, detail: "A blue box" }],
    assessment: {
      method: "vision",
      outcome: "conflict",
      questions: [],
      comparisons: [
        {
          claim: 0,
          target: "statement",
          index: 1,
          relation: "conflict",
          reason: "The descriptions of the box differ.",
        },
        {
          claim: 1,
          target: "frame",
          index: 0,
          relation: "match",
          reason: "A blue box is visible.",
        },
      ],
    },
  },
});

test("preview duration agrees with the processing limit", () => {
  assert(PreviewOutput.safeParse({ status: "ready", seconds: 1548 }).success);
  assert(PreviewOutput.safeParse({ status: "ready", seconds: 3600 }).success);
  assert(PreviewOutput.safeParse({ status: "tooLong", seconds: 3600.001 }).success);
  assert(PreviewOutput.safeParse({ status: "unsupported" }).success);
  assert(!PreviewOutput.safeParse({ status: "ready", seconds: 3600.001 }).success);
  assert(!PreviewOutput.safeParse({ status: "ready", seconds: Infinity }).success);
  assert(!PreviewOutput.safeParse({ status: "unsupported", seconds: 5 }).success);
});

test("Astra is opt-in, reports name the engine and browser data excludes credentials", () => {
  const input = { kind: "sample", notes: "" };
  assert.equal(IntakeInput.parse(input).engine, undefined);
  assert.equal(IntakeInput.parse({ ...input, engine: "astra" }).engine, "astra");
  assert(!IntakeInput.safeParse({ ...input, engine: "other" }).success);
  const job = makeReport();
  assert.match(textReport(job).content, /Analysis model — Local/);
  job.engine = "astra";
  assert.match(textReport(job).content, /GPT-6.3 Astra/);
  assert.equal(remember([], job)[0]?.engine, "astra");
  const safe = { state: "ready", model: "gpt-6.3-astra", local: false, port: 4317, account: null };
  assert(ChatGPTOutput.safeParse(safe).success);
  for (const key of ["access_token", "refresh_token", "id_token", "identity", "session"]) {
    assert(!ChatGPTOutput.safeParse({ ...safe, [key]: "fake" }).success);
    assert(!JobOutput.safeParse({ ...job, [key]: "fake" }).success);
  }
});

test("Astra requests allow only explicit streaming text and inline images", () => {
  const request = {
    model: "gpt-6.3-astra",
    stream: true,
    store: false,
    instructions: "Read",
    input: [
      {
        role: "user",
        content: [
          { type: "input_image", image_url: "data:image/jpeg;base64,YQ==", detail: "high" },
        ],
      },
    ],
    text: {
      format: {
        type: "json_schema",
        strict: true,
        name: "BatchReadings",
        schema: { type: "object" },
      },
    },
  };
  assert(AstraInput.safeParse(request).success);
  for (const extra of [
    { store: true },
    { stream: false },
    { tools: [] },
    { model: "another-model" },
    { input: [{ role: "user", content: [{ type: "input_video", url: "https://example.test" }] }] },
  ]) {
    assert(!AstraInput.safeParse({ ...request, ...extra }).success);
  }
  assert(AstraOutput.safeParse({ readings: [{ index: 0, detail: "A log" }] }).success);
  assert(!AstraOutput.safeParse({ readings: [{ index: 12, detail: "A log" }] }).success);
  assert(!AstraOutput.safeParse({ comparisons: [], questions: [], truthScore: 1 }).success);
});

test("each component has an implementation, a prose definition and a Zod boundary", () => {
  const folder = "component-definitions";
  for (const file of readdirSync(folder).filter((f) => /^\d+-.+\.md$/.test(f))) {
    const text = readFileSync(resolve(folder, file), "utf8");
    assert.match(text, /^# .+/);
    assert.match(text, /export const \w+Input\s*=/);
    assert.match(text, /export const \w+Output\s*=/);
    const paths = [...text.matchAll(/\]\((\.\.\/.+?)\)/g)];
    assert(paths.length > 0, file);
    for (const match of paths)
      assert(existsSync(resolve(folder, match[1]!)), file + " links to missing code " + match[1]);
  }
});

test("requests are closed objects, and alternatives cannot be mixed", () => {
  const sample = { kind: "sample", notes: "" };
  assert(IntakeInput.safeParse(sample).success);
  assert(!IntakeInput.safeParse({ ...sample, url: "https://example.com" }).success);
  assert(!IntakeInput.safeParse({ kind: "url", url: "file:///private", notes: "" }).success);
  assert(!IntakeInput.safeParse({ kind: "url", url: "data:text/html,content", notes: "" }).success);
  assert(IntakeInput.safeParse({ kind: "url", url: "https://youtu.be/test", notes: "" }).success);
  assert(!IntakeInput.safeParse({ kind: "sample", notes: "X".repeat(3001) }).success);
  assert(!VisualOutput.safeParse({ detail: "a", truthScore: 0.99 }).success);
  assert(!ResourceInput.safeParse({ kind: "frame", id: randomUUID(), index: 12 }).success);
  assert(!ResourceInput.safeParse({ kind: "frame", id: "../anything", index: 1 }).success);
});

test("upload metadata must match the file and the server's actual byte limit", () => {
  assert(Bytes.safeParse(500_000_000).success);
  for (const invalid of [0, 0.5, 500_000_001, Number.NaN, "500"])
    assert(!Bytes.safeParse(invalid).success);
  const file = new File(["abc"], "demo.mp4", { type: "video/mp4" });
  const input = { kind: "upload", bytes: 3, name: file.name, notes: "" };
  assert(Submission.safeParse({ input, file }).success);
  assert(!Submission.safeParse({ input }).success);
  assert(!Submission.safeParse({ input: { ...input, bytes: 1 }, file }).success);
  assert(!Submission.safeParse({ input: { kind: "sample", notes: "" }, file }).success);
});

test("bad timestamps or dangling evidence are rejected before rendering", () => {
  const job = makeReport();
  assert(ReviewInput.safeParse(job).success);
  const pair = job.report.assessment.comparisons[0]!;
  for (const bad of [0, 2, 600]) {
    pair.index = bad;
    assert(!ReviewInput.safeParse(job).success);
  }
  pair.index = 1;
  job.report.observations[0]!.atMs = 100;
  assert(!ReviewInput.safeParse(job).success);
  job.report.observations[0]!.atMs = 8000;
  job.report.transcript.segments[0]!.startMs = 4000;
  assert(!ReviewInput.safeParse(job).success);
  assert(!JobOutput.safeParse({ ...job, status: "working", stage: "queued" }).success);
});

test("history only keeps metadata, removes stale entries, deduplicates and caps its size", () => {
  const first = makeReport();
  let entries = remember(remember([], first), first);
  assert.equal(entries.length, 1);
  assert.equal(entries[0]!.outcome, "conflict");
  assert(!JSON.stringify(entries).includes("box"));
  assert(!JSON.stringify(entries).includes("reference"));
  entries[0]!.expiresAt = 1;
  entries = remember(entries, makeReport());
  assert.equal(entries.length, 1);
  for (let i = 0; i < 20; i++) entries = remember(entries, makeReport());
  assert.equal(entries.length, 16);
  assert(!HistoryInput.safeParse([{ ...entries[0], url: "https://example.org" }]).success);
});

test("human-readable export includes sources and timestamps but excludes the access capability", () => {
  const job = makeReport();
  const { content } = textReport(job);
  for (const part of [
    "00:01",
    "00:08",
    "00:10",
    "A blue box",
    "A reference from a user",
    "intended to deceive",
  ])
    assert(content.includes(part));
  assert(!content.includes(job.id));
  assert.equal(clock(1199999), "19:59");
});

test("private report links must point to an HTTPS tailnet origin", () => {
  const path = "/#analysis/" + randomUUID();
  assert(PrivateLinkOutput.safeParse("https://node.tail123.ts.net" + path).success);
  for (const origin of [
    "http://node.tail123.ts.net",
    "https://example.com",
    "https://node.tail123.ts.net.example.com",
    "https://user@node.tail123.ts.net",
  ]) {
    assert(!PrivateLinkOutput.safeParse(origin + path).success);
  }
  assert(!PrivateLinkOutput.safeParse("https://node.tail123.ts.net/#analysis/foo").success);
});
