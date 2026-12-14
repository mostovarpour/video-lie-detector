import { strict as assert } from "node:assert";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { openAsBlob } from "node:fs";
import { setTimeout as delay } from "node:timers/promises";
import { DeleteOutput, Failure, HttpOutput, IntakeInput, JobOutput } from "../contracts/index.ts";

const port = process.env.SMOKE_PORT ?? "4327";
const api = "http://127.0.0.1:" + port + "/api";
const vision = process.argv.includes("--vision");
const server = spawn("target/debug/verity", [], {
  env: {
    ...process.env,
    VERITY_PORT: port,
    ...(!vision && { VERITY_MODEL: "off", VERITY_CPU: "1" }),
  },
  stdio: ["ignore", "inherit", "inherit"],
});
const exited = once(server, "exit");

async function post(input: IntakeInput | FormData) {
  const response = await fetch(api + "/analyses", {
    method: "POST",
    ...(input instanceof FormData
      ? { body: input }
      : {
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(IntakeInput.parse(input)),
        }),
  });
  if (!response.ok) throw Error(Failure.parse(await response.json()).message);
  assert.equal(response.status, 202);
  return JobOutput.parse(await response.json());
}

async function run(input: IntakeInput | FormData) {
  let job = await post(input);
  const path = api + "/analyses/" + job.id;
  const start = Date.now();
  let prior = "";
  try {
    while (job.status === "working") {
      assert(Date.now() - start < 300000, "analysis timed out");
      if (job.stage !== prior)
        console.log(job.stage, Math.round((Date.now() - start) / 1000) + "s");
      prior = job.stage;
      await delay(500);
      job = JobOutput.parse(await (await fetch(path)).json());
    }
    if (job.status === "failed") throw Error(job.error.message);
    const range = await fetch(path + "/video", { headers: { Range: "bytes=0-31" } });
    assert.equal(range.status, 206);
    assert.equal((await range.arrayBuffer()).byteLength, 32);
    const image = await fetch(path + "/frames/0");
    assert.equal(image.headers.get("content-type"), "image/jpeg");
    assert((await image.arrayBuffer()).byteLength > 100);
    console.log(job.source.name, job.report.transcript.status, job.report.assessment);
    return job.report;
  } finally {
    DeleteOutput.parse(await (await fetch(path, { method: "DELETE" })).json());
    assert.equal((await fetch(path)).status, 404);
    assert.equal((await fetch(path + "/video")).status, 404);
  }
}

try {
  for (let n = 0; n < 30; n++) {
    if (server.exitCode !== null) throw Error("The test server could not start.");
    try {
      const status = await fetch(api + "/status");
      const health = HttpOutput.parse(await status.json());
      console.log(health);
      break;
    } catch {
      await delay(100);
    }
  }
  const form = new FormData();
  const video = await openAsBlob("frontend/public/sample/warehouse.mp4", { type: "video/mp4" });
  form.append(
    "metadata",
    JSON.stringify(
      IntakeInput.parse({ kind: "upload", name: "sample.mp4", bytes: video.size, notes: "" }),
    ),
  );
  form.append("video", video, "sample.mp4");
  const report = await run(form);
  assert.equal(report.transcript.status, "speech");
  assert.equal(report.assessment.outcome, "conflict");
  assert(
    report.assessment.comparisons.some(
      (c) => c.target === "statement" && c.relation === "conflict",
    ),
  );
  if (vision) {
    assert.equal(report.assessment.method, "vision");
    assert(report.observations.some((o) => o.detail.includes("11:00")));
    assert(
      !report.assessment.comparisons.some(
        (c) => c.relation === "conflict" && /six boxes|6 boxes/i.test(c.reason),
      ),
    );
    const second = await run({ kind: "sample", notes: "The delivery log lists six boxes." });
    for (const data of [report, second]) {
      assert.equal(data.assessment.method, "vision");
      assert.equal(data.assessment.outcome, "conflict");
      for (const pair of data.assessment.comparisons) {
        if (pair.target === "frame") {
          assert.equal(pair.index, 1, "The record is visible in the second frame only.");
        }
        assert(!/\b8625\b/.test(pair.reason));
      }
    }
    assert(
      [report, second].some((r) => r.assessment.comparisons.some((c) => c.target === "frame")),
    );
  }
  if (process.argv.includes("--hosted")) {
    const hosted = await run({ kind: "url", url: "https://youtu.be/jNQXAC9IVRw", notes: "" });
    assert.equal(hosted.transcript.status, "speech");
  }
  if (process.argv.includes("--links")) {
    const silent = await run({
      kind: "url",
      url: "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4",
      notes: "",
    });
    assert.equal(silent.assessment.outcome, "insufficient");
    assert.equal(silent.transcript.segments.length, 0);
  }
  console.log("Smoke checks passed");
} finally {
  server.kill("SIGTERM");
  await exited;
}
