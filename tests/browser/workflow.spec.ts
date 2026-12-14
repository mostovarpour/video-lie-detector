import { test, expect, type Page } from "@playwright/test";
import { AxeBuilder } from "@axe-core/playwright";
import { readFile, stat } from "node:fs/promises";
import { randomUUID } from "node:crypto";
import { JobOutput } from "../../contracts/index";

const video = "frontend/public/sample/warehouse.mp4";
const remote = Boolean(process.env.VERITY_E2E_URL);
const errors: string[] = [];
test.beforeEach(async ({ page }) => {
  errors.length = 0;
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto("/");
});
test.afterEach(async () => {
  expect(errors).toEqual([]);
});

async function accessible(page: Page) {
  const result = await new AxeBuilder({ page })
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"])
    .analyze();
  expect(
    result.violations.map((v) => [v.id, v.nodes.map((n) => [n.target, n.failureSummary])]),
  ).toEqual([]);
}

test("the host offers an isolated sign-in and preserves local mode on cancellation", async ({
  page,
  request,
}, info) => {
  test.skip(remote, "Only change pending authorizations on the isolated server.");
  const picker = page.getByRole("button", { name: "Analysis model Local" });
  await expect(picker).toBeVisible();
  await page.screenshot({ path: info.outputPath("model-home.png"), fullPage: true });
  await picker.click();
  const connect = page.getByRole("link", { name: "Continue with ChatGPT" });
  await expect(connect).toHaveAttribute("href", "/auth/chatgpt");
  await expect(connect).toHaveAttribute("rel", /noreferrer/);
  await expect(page.getByRole("dialog")).toContainText("Sends sampled frames");
  await page.screenshot({ path: info.outputPath("model-signin.png") });
  await accessible(page);
  // Never follow the redirect off this test server.
  const start = await request.get("/auth/chatgpt", { maxRedirects: 0 });
  expect(start.status()).toBe(303);
  expect(start.headers()["cache-control"]).toContain("no-store");
  const url = new URL(start.headers().location!);
  expect(url.origin).toBe("https://auth.openai.com");
  expect(url.pathname).toBe("/api/accounts/authorize");
  expect(url.searchParams.get("client_id")).toBe("dynamic_agent_client");
  expect(url.searchParams.get("code_challenge_method")).toBe("S256");
  expect(url.searchParams.get("redirect_uri")).toBe("http://127.0.0.1:4329/auth/callback");
  expect(url.searchParams.get("scope")).toContain("chatgpt.tokens.use.direct");
  expect(url.searchParams.get("nonce")).toHaveLength(43);
  expect(url.searchParams.has("code_verifier")).toBe(false);
  const state = url.searchParams.get("state");
  expect(state).toHaveLength(43);
  const cancel = "/auth/callback?state=" + state + "&error=access_denied";
  await page.goto(cancel);
  await expect(page.getByRole("alert")).toContainText("cancelled sign-in");
  await expect(page).toHaveURL(/\/$/);
  await page.keyboard.press("Escape");
  await expect(picker).toBeVisible();
  const replay = await request.get(cancel, { maxRedirects: 0 });
  expect(replay.headers().location).toBe("/?chatgpt=failed");
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(state);
});

test("a phone can choose Astra after host authorization and sees a plan limit without fallback", async ({
  page,
}, info) => {
  let state = "signedOut";
  await page.route("**/api/chatgpt", (route) =>
    route.fulfill({
      json: {
        state,
        local: false,
        port: 4317,
        account: state === "ready" ? "s…@example.test" : null,
        model: "gpt-6.3-astra",
      },
    }),
  );
  const submitted: unknown[] = [];
  await page.route("**/api/analyses", async (route) => {
    submitted.push(route.request().postDataJSON());
    await route.fulfill({
      status: 429,
      json: { code: "planLimit", message: "Your ChatGPT plan has reached a usage limit." },
    });
  });
  await page.setViewportSize({ width: 320, height: 740 });
  await page.getByRole("button", { name: "Analysis model Local" }).click();
  const dialog = page.getByRole("dialog");
  await expect(dialog).toContainText("127.0.0.1:4317");
  await expect(dialog.getByRole("link", { name: "Continue with ChatGPT" })).toHaveCount(0);
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await accessible(page);
  state = "ready";
  await page.getByRole("button", { name: "Check again" }).click();
  await expect(dialog).toContainText("s…@example.test");
  await expect(dialog.getByRole("button", { name: "Disconnect" })).toHaveCount(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.screenshot({ path: info.outputPath("phone-ready.png") });
  await accessible(page);
  await page.getByRole("button", { name: "Use GPT-6.3 Astra" }).click();
  await page.reload();
  const astra = page.getByRole("button", { name: "Analysis model GPT-6.3 Astra" });
  await expect(astra).toBeVisible();
  await expect(page.getByText(/Astra receives sampled frames/)).toBeVisible();
  await expect(page.getByRole("link", { name: "Manage usage" })).toHaveAttribute(
    "href",
    "https://chatgpt.com/settings/usage",
  );
  await page.screenshot({ path: info.outputPath("phone-astra.png"), fullPage: true });
  await page.getByRole("button", { name: /Try a sample video/ }).click();
  await page.getByRole("button", { name: "Analyze video" }).click();
  await expect(page.getByRole("alert")).toContainText("usage limit");
  expect(submitted).toEqual([{ kind: "sample", notes: "", engine: "astra" }]);
  await astra.click();
  await page.getByRole("button", { name: /Local analysis/ }).click();
  await expect(page.getByRole("button", { name: "Analysis model Local" })).toBeVisible();
  await expect(page.getByRole("alert")).toHaveCount(0);
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain("example.test");
});

test("the host can select Astra from a new tab and disconnect it with confirmation", async ({
  page,
  context,
}) => {
  let connected = true;
  let deletes = 0;
  await context.route("**/api/chatgpt", async (route) => {
    if (route.request().method() === "DELETE") {
      deletes++;
      connected = false;
      await route.fulfill({ json: { revoked: true } });
    } else {
      await route.fulfill({
        json: {
          state: connected ? "ready" : "signedOut",
          local: true,
          port: 4317,
          account: null,
          model: "gpt-6.3-astra",
        },
      });
    }
  });
  await page.getByRole("button", { name: "Analysis model Local" }).click();
  const other = await context.newPage();
  await other.goto("/?chatgpt=welcome");
  await expect(other.getByRole("heading", { name: "ChatGPT connected" })).toBeVisible();
  await other.getByRole("button", { name: "Use GPT-6.3 Astra" }).click();
  await other.close();
  await expect(page.getByRole("dialog")).not.toBeVisible();
  await page.getByRole("button", { name: "Analysis model GPT-6.3 Astra" }).click();
  await page.getByRole("button", { name: "Disconnect", exact: true }).click();
  await page.getByRole("button", { name: "Cancel", exact: true }).click();
  expect(deletes).toBe(0);
  await page.getByRole("button", { name: "Disconnect", exact: true }).click();
  await page.getByRole("button", { name: "Yes, disconnect" }).click();
  await expect(page.getByText("ChatGPT disconnected.")).toBeVisible();
  await expect(page.getByRole("link", { name: "Continue with ChatGPT" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Analysis model Local" })).toBeVisible();
  expect(deletes).toBe(1);
});

for (const kind of ["url", "upload"] as const) {
  test(
    "Astra selection persists through " + kind + " submission, review and export",
    async ({ page }) => {
      const url = "https://www.youtube.com/watch?v=abc-123_DEF&themeRefresh=1";
      const id = randomUUID();
      const notes = "The delivery log lists six boxes.";
      const createdAt = Date.now();
      const source = { kind, name: kind === "url" ? "youtube.com" : "warehouse.mp4" };
      const job = { id, engine: "astra", source, createdAt, expiresAt: createdAt + 86_400_000 };
      await page.route("**/api/chatgpt", (route) =>
        route.fulfill({
          json: {
            state: "ready",
            local: true,
            model: "gpt-6.3-astra",
            port: 4317,
            account: "s…@example.test",
          },
        }),
      );
      const sent: unknown[] = [];
      // Keep both submissions in the browser so tests cannot use a real account.
      await page.route("**/api/analyses**", async (route) => {
        const request = route.request();
        if (request.method() === "POST") {
          if (kind === "url") {
            sent.push(request.postDataJSON());
          } else {
            const headers = request.headers();
            const form = await new Response(new Uint8Array(request.postDataBuffer()!), {
              headers: { "Content-Type": headers["content-type"]! },
            }).formData();
            // Chromium omits disk-backed file bytes from intercepted POST bodies.
            // The real upload workflow below verifies the complete binary transfer.
            const metadata = JSON.parse(String(form.get("metadata")));
            sent.push(metadata);
            expect((form.get("video") as File).name).toBe(source.name);
            expect(metadata.bytes).toBe((await stat(video)).size);
          }
          await route.fulfill({
            status: 202,
            json: { ...job, status: "working", stage: "comparing" },
          });
        } else if (request.url().endsWith("/video")) {
          await route.fulfill({ path: video, contentType: "video/mp4" });
        } else {
          await route.fulfill({
            json: {
              ...job,
              status: "complete",
              report: {
                media: { durationMs: 23000, hasAudio: true, frameTimesMs: [8000] },
                transcript: {
                  status: "speech",
                  segments: [{ startMs: 3000, endMs: 5200, text: "I arrived at nine." }],
                },
                observations: [{ index: 0, atMs: 8000, detail: "Arrival at eleven." }],
                references: [notes],
                assessment: {
                  method: "vision",
                  outcome: "conflict",
                  questions: [],
                  comparisons: [
                    {
                      claim: 0,
                      index: 0,
                      target: "frame",
                      relation: "conflict",
                      reason: "The log records a different arrival time.",
                    },
                  ],
                },
              },
            },
          });
        }
      });
      if (kind === "url") {
        await page.getByRole("button", { name: "Video URL" }).click();
        await page.getByRole("textbox", { name: "Paste a video link" }).fill(url);
      } else {
        await page.locator("input[type=file]").setInputFiles(video);
      }
      await page.getByRole("button", { name: "Add reference notes" }).click();
      await page.getByRole("textbox", { name: "Reference notes" }).fill(notes);
      await page.getByRole("button", { name: "Analysis model Local" }).click();
      await page.getByRole("button", { name: "Use GPT-6.3 Astra" }).click();
      await page.getByRole("button", { name: "Analyze video" }).click();
      await expect(page.getByRole("heading", { name: "Analysis report" })).toBeVisible();
      expect(sent).toHaveLength(1);
      expect(sent[0]).toMatchObject({
        kind,
        engine: "astra",
        notes,
        ...(kind === "url" ? { url } : { name: source.name }),
      });
      await expect(page.getByText("GPT-6.3 Astra", { exact: true })).toBeVisible();
      await page.reload();
      await expect(page.getByText("GPT-6.3 Astra", { exact: true })).toBeVisible();
      const download = page.waitForEvent("download");
      await page.getByRole("button", { name: "Export report" }).click();
      const content = await readFile(await (await download).path(), "utf8");
      expect(content).toContain("GPT-6.3 Astra");
      expect(content).not.toContain("example.test");
      expect(content).not.toContain(url);
      expect(content).not.toContain(id);
    },
  );
}

test("a failed link can be resubmitted in the same tab without saving the URL or notes", async ({
  page,
}) => {
  const url = "https://www.youtube.com/watch?v=abc-123_DEF&themeRefresh=1";
  const notes = "Private notes for this test only";
  const submitted: unknown[] = [];
  const jobs = new Map<string, object>();
  await page.route("**/api/analyses**", async (route) => {
    const request = route.request();
    if (request.method() === "POST") {
      submitted.push(request.postDataJSON());
      const id = randomUUID();
      const createdAt = Date.now();
      const base = {
        id,
        createdAt,
        expiresAt: createdAt + 86400000,
        source: { kind: "url", name: "youtube.com" },
      };
      jobs.set(id, {
        ...base,
        status: "failed",
        error:
          submitted.length === 1
            ? { code: "download", message: "YouTube declined the media request." }
            : { code: "tooLong", message: "Choose a shorter recording." },
      });
      await route.fulfill({ status: 202, json: { ...base, status: "working", stage: "fetching" } });
      return;
    }
    const id = request.url().split("/").at(-1)!;
    await route.fulfill({ json: jobs.get(id) });
  });
  await page.getByRole("button", { name: "Video URL" }).click();
  await page.getByRole("textbox", { name: "Paste a video link" }).fill(url);
  await page.getByRole("button", { name: "Add reference notes" }).click();
  await page.getByRole("textbox", { name: "Reference notes" }).fill(notes);
  await page.getByRole("button", { name: "Analyze video" }).click();
  await expect(page.getByRole("heading", { name: "Video download failed" })).toBeVisible();
  await expect(page.getByRole("alert")).toContainText("YouTube declined");
  await accessible(page);
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.getByRole("heading", { name: "Video exceeds 60 minutes" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Try again" })).toHaveCount(0);
  expect(submitted).toEqual([
    { kind: "url", url, notes },
    { kind: "url", url, notes },
  ]);
  const stored = await page.evaluate(() => JSON.stringify(localStorage));
  expect(stored).not.toContain("abc-123_DEF");
  expect(stored).not.toContain(notes);
  expect(stored).not.toContain([...jobs.keys()][0]!);
});

test("upload, compare, seek, export, reload and delete", async ({ page, request }, info) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator("input[type=file]").setInputFiles(video);
  await expect(page.getByText("warehouse.mp4", { exact: true })).toBeVisible();
  await expect
    .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.readyState))
    .toBeGreaterThan(0);
  await page.getByRole("button", { name: "Add reference notes" }).click();
  await page
    .getByRole("textbox", { name: "Reference notes" })
    .fill("The delivery log lists six boxes.");
  const pending = page.waitForResponse(
    (r) => r.url().endsWith("/api/analyses") && r.request().method() === "POST",
  );
  await page.getByRole("button", { name: "Analyze video" }).click();
  const response = await pending;
  expect(response.status()).toBe(202);
  const job = JobOutput.parse(await response.json());
  const path = "/api/analyses/" + job.id;
  try {
    await expect(page.getByRole("heading", { name: "Analysis report" })).toBeVisible({
      timeout: 140_000,
    });
    await expect(page.getByRole("heading", { name: "Possible contradiction" })).toBeVisible();
    const report = JobOutput.parse(await (await request.get(path)).json());
    if (report.status !== "complete") throw Error("Job not completed");
    expect(report.report.references).toEqual(["The delivery log lists six boxes."]);
    expect(
      report.report.assessment.comparisons.some(
        (c) => c.target === "statement" && c.relation === "conflict",
      ),
    ).toBe(true);
    console.log(
      "Method",
      report.report.assessment.method,
      "frames",
      report.report.observations.length,
      "comparisons",
      report.report.assessment.comparisons.length,
    );
    const media = await request.get(path + "/video", { headers: { Range: "bytes=4-103" } });
    expect(media.status()).toEqual(206);
    expect((await media.body()).length).toEqual(100);
    expect(media.headers()["cache-control"]).toContain("no-store");
    await page.screenshot({ path: info.outputPath("phone-report.png"), fullPage: true });
    if (remote) {
      await page.evaluate(() => {
        Object.defineProperty(navigator, "clipboard", {
          value: {
            writeText: async (text: string) => {
              document.body.dataset.testLink = text;
            },
          },
        });
      });
      const button = page.getByRole("button", { name: "Copy link", exact: true });
      await button.click();
      const copied = await page.locator("body").getAttribute("data-test-link");
      expect(copied).toEqual(page.url());
      const other = await page
        .context()
        .browser()!
        .newContext({ viewport: { width: 375, height: 800 } });
      try {
        const second = await other.newPage();
        await second.goto(copied!);
        await expect(second.getByRole("heading", { name: "Analysis report" })).toBeVisible();
        expect(await second.evaluate(() => document.body.scrollWidth)).toBe(375);
      } finally {
        await other.close();
      }
    }
    await page.getByRole("button", { name: "Transcript", exact: true }).click();
    await page
      .getByRole("button", { name: /Play from 00:1\d.*warehouse/i })
      .last()
      .click();
    await expect
      .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.currentTime))
      .toBeGreaterThan(14);
    await expect
      .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.paused))
      .toBe(false);
    await page.getByRole("button", { name: "Frames", exact: true }).click();
    await expect(page.getByRole("img", { name: /Frame [0-9]/ })).toHaveCount(4);
    await page.locator(".frame-cue").nth(1).click();
    await expect
      .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.currentTime))
      .toBeLessThan(12);
    const download = page.waitForEvent("download");
    await page.getByRole("button", { name: "Export report" }).click();
    const reportFile = await download;
    const text = await readFile(await reportFile.path(), "utf8");
    expect(text).toContain("The delivery log lists six boxes.");
    expect(text).toContain("Possible contradiction");
    expect(text).not.toContain(job.id);
    await page.reload();
    await expect(page.getByRole("heading", { name: "Analysis report" })).toBeVisible();
    await page.setViewportSize({ width: 1366, height: 860 });
    await page.screenshot({ path: info.outputPath("report.png"), fullPage: true });
    await page.getByRole("button", { name: "New analysis" }).click();
    await page.getByRole("button", { name: "History", exact: true }).click();
    await page
      .getByRole("dialog")
      .getByRole("button", { name: /^warehouse\.mp4/ })
      .click();
    await page.getByRole("button", { name: "Delete this analysis" }).click();
    await page.getByRole("button", { name: "Delete analysis", exact: true }).click();
    await expect(page.getByRole("heading", { name: "Video lie detector" })).toBeVisible();
    expect((await request.get(path)).status()).toBe(404);
    expect((await request.get(path + "/frames/0")).status()).toBe(404);
    await page.getByRole("button", { name: "History", exact: true }).click();
    await expect(page.getByText("No analyses yet")).toBeVisible();
  } finally {
    await request.delete(path);
  }
});

test("responds at phone, tablet and desktop sizes with accessible controls", async ({ page }) => {
  for (const width of [320, 375, 430, 580, 768, 820, 845, 1024, 1280, 1440, 1920]) {
    await page.setViewportSize({ width, height: 820 });
    expect(await page.evaluate(() => document.body.scrollWidth)).toBeLessThanOrEqual(width);
    await expect(page.getByRole("button", { name: "Analyze video" })).toBeVisible();
  }
  await accessible(page);
  await page.getByRole("button", { name: "How it works" }).click();
  await expect(page.getByText("Can a video prove a lie?")).toBeVisible();
  await accessible(page);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).not.toBeVisible();
  await page.getByRole("button", { name: "History", exact: true }).click();
  await expect(page.getByText("No analyses yet")).toBeVisible();
});

test("validates a video link, malformed file and private destination", async ({ page }) => {
  await page
    .locator("input[type=file]")
    .setInputFiles({ name: "nothing.mp4", mimeType: "video/mp4", buffer: Buffer.from("") });
  await expect(page.getByRole("alert")).toContainText("empty");
  await page.locator("input[type=file]").setInputFiles({
    name: "note.txt",
    mimeType: "text/plain",
    buffer: Buffer.from("not a video"),
  });
  await expect(page.getByRole("alert")).toContainText("MP4");
  await page.getByRole("button", { name: "Video URL" }).click();
  const field = page.getByRole("textbox", { name: "Paste a video link" });
  await field.fill("file:///tmp/filename");
  await page.getByRole("button", { name: "Analyze video" }).click();
  await expect(page.getByRole("alert")).toContainText("valid video URL");
  await field.fill("http://127.0.0.1/");
  await page.getByRole("button", { name: "Analyze video" }).click();
  await expect(page.getByRole("alert")).toContainText("public HTTP");
});

test("sample can be selected and analysis cancelled", async ({ page, request }) => {
  await page.getByRole("button", { name: /Try a sample/ }).click();
  await expect(page.getByText("The Friday pickup")).toBeVisible();
  await page.getByRole("button", { name: "Analyze video" }).click();
  await page.waitForURL("**/#analysis/*");
  const id = page.url().split("/").at(-1);
  await page.getByRole("button", { name: "Cancel analysis" }).click();
  await expect(page.getByRole("heading", { name: "Video lie detector" })).toBeVisible();
  expect((await request.get("/api/analyses/" + id)).status()).toBe(404);
});

test("sample playback and report are accessible", async ({ page, request }) => {
  test.skip(remote, "Run the offline fallback only on the isolated test server.");
  await page.getByRole("button", { name: /Try a sample/ }).click();
  await expect
    .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.currentTime))
    .toBeGreaterThan(0);
  await page.getByRole("button", { name: "Analyze video" }).click();
  await expect(page.getByRole("heading", { name: "Analyzing video" })).toBeVisible();
  await accessible(page);
  await expect(page.getByRole("heading", { name: "Analysis report" })).toBeVisible({
    timeout: 90_000,
  });
  const id = page.url().split("/").at(-1);
  try {
    await accessible(page);
    for (const name of ["Frames", "Transcript"]) {
      await page.getByRole("button", { name, exact: true }).click();
      await accessible(page);
    }
  } finally {
    await request.delete("/api/analyses/" + id);
  }
});

test("dropping a file previews it without uploading and removal clears the notes", async ({
  page,
}) => {
  const posts: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "POST") posts.push(request.url());
  });
  const dataTransfer = await page.evaluateHandle(async () => {
    const clip = await (await fetch("/sample/warehouse.mp4")).blob();
    const transfer = new DataTransfer();
    transfer.items.add(new File([clip], "dropped.mp4", { type: clip.type }));
    return transfer;
  });
  try {
    const dropzone = page.locator(".dropzone");
    await dropzone.dispatchEvent("dragenter", { dataTransfer });
    await expect(dropzone).toContainText("Drop to select");
    await dropzone.dispatchEvent("drop", { dataTransfer });
    await expect(page.getByText("dropped.mp4", { exact: true })).toBeVisible();
    await expect
      .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.readyState))
      .toBeGreaterThan(0);
    await page.getByRole("button", { name: "Add reference notes" }).click();
    await page.getByRole("textbox", { name: "Reference notes" }).fill("One source only");
    await page.getByRole("button", { name: "Remove video" }).click();
    await expect(dropzone).toBeVisible();
    await page.getByRole("button", { name: "Video URL" }).click();
    await page
      .getByRole("textbox", { name: "Paste a video link" })
      .fill("https://example.org/video.mp4");
    await page.getByRole("button", { name: "Add reference notes" }).click();
    await expect(page.getByRole("textbox", { name: "Reference notes" })).toHaveValue("");
    expect(posts).toEqual([]);
  } finally {
    await dataTransfer.dispose();
  }
});

test("a YouTube watch link preserves playback through the final frame sample", async ({
  page,
  request,
}) => {
  const url = process.env.VERITY_TEST_YOUTUBE;
  test.skip(!url, "Supply a public YouTube video with speech via VERITY_TEST_YOUTUBE.");
  test.setTimeout(46 * 60_000);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole("button", { name: "Video URL" }).click();
  await page.getByRole("textbox", { name: "Paste a video link" }).fill(url!);
  await page.getByRole("button", { name: "Analyze video" }).click();
  await page.waitForURL("**/#analysis/*");
  const path = "/api/analyses/" + page.url().split("/").at(-1);
  try {
    await page
      .locator(".review-player, .failure")
      .first()
      .waitFor({ timeout: 45 * 60_000 });
    const job = JobOutput.parse(await (await request.get(path)).json());
    if (job.status === "failed") throw Error(job.error.message);
    if (job.status !== "complete") throw Error("Video did not finish");
    const { media, transcript } = job.report;
    expect(transcript.status).toBe("speech");
    expect(media.durationMs).toBeGreaterThan(0);
    const expected = Number(process.env.VERITY_TEST_DURATION);
    if (expected > 0) expect(Math.abs(expected * 1000 - media.durationMs)).toBeLessThan(2000);
    await page.getByRole("button", { name: "Frames", exact: true }).click();
    await page.locator(".frame-cue").last().click();
    const last = media.frameTimesMs.at(-1)!;
    await expect
      .poll(
        () =>
          page
            .locator("video")
            .evaluate((v: HTMLVideoElement) =>
              v.readyState >= 2 && !v.seeking ? v.currentTime * 1000 : -1,
            ),
        { timeout: 20_000 },
      )
      .toBeGreaterThanOrEqual(last - 100);
    await expect(page.getByRole("heading", { name: "Analysis report" })).toBeVisible();
    expect(await page.evaluate(() => document.body.scrollWidth)).toBeLessThanOrEqual(390);
  } finally {
    await request.delete(path);
  }
});

test("a public video URL produces a playable report with insufficient speech", async ({
  page,
  request,
}) => {
  test.skip(!process.env.VERITY_TEST_LINKS, "Opt in to the network test with VERITY_TEST_LINKS=1.");
  await page.getByRole("button", { name: "Video URL" }).click();
  const url = "https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.mp4";
  await page.getByRole("textbox", { name: "Paste a video link" }).fill(url);
  await page.getByRole("button", { name: "Analyze video" }).click();
  await page.waitForURL("**/#analysis/*");
  const path = "/api/analyses/" + page.url().split("/").at(-1);
  try {
    await expect(page.getByRole("heading", { name: "Insufficient evidence" })).toBeVisible({
      timeout: 120_000,
    });
    const job = JobOutput.parse(await (await request.get(path)).json());
    expect(job.source.kind).toBe("url");
    if (job.status !== "complete") throw Error("Expected completed URL analysis");
    expect(job.report.assessment.comparisons).toEqual([]);
    expect(job.report.transcript.segments).toEqual([]);
    await expect
      .poll(() => page.locator("video").evaluate((v: HTMLVideoElement) => v.readyState))
      .toBeGreaterThan(0);
    await accessible(page);
  } finally {
    await request.delete(path);
  }
});
