// Generated from component-definitions. Run npm run contracts.
import { z } from "zod";

// 01-intake.md
export const JobId = z.uuidv4();
export const Failure = z.strictObject({
  code: z.enum([
    "invalid",
    "tooLarge",
    "tooLong",
    "unavailable",
    "busy",
    "notFound",
    "download",
    "unsupported",
    "timeout",
    "internal",
    "forbidden",
    "chatgpt",
    "planLimit",
  ]),
  message: z.string().min(1).max(500),
});
export const Bytes = z.int().min(1).max(500_000_000);
export const ClipSeconds = z.number().min(0).max(3600);
export const DisplayName = z.string().min(1).max(180);
export const Notes = z.string().max(3000);
export const PublicLink = z.httpUrl().max(4096);
export const Engine = z.enum(["local", "astra"]);
export const IntakeInput = z.discriminatedUnion("kind", [
  z.strictObject({
    kind: z.literal("upload"),
    name: DisplayName,
    bytes: Bytes,
    notes: Notes,
    engine: Engine.optional(),
  }),
  z.strictObject({
    kind: z.literal("url"),
    url: PublicLink,
    notes: Notes,
    engine: Engine.optional(),
  }),
  z.strictObject({ kind: z.literal("sample"), notes: Notes, engine: Engine.optional() }),
]);
export const Source = z.strictObject({
  kind: z.enum(["upload", "url", "sample"]),
  name: DisplayName,
});
export const IntakeOutput = z.strictObject({ source: Source, bytes: Bytes });

// 02-download.md
export const DownloadInput = z.strictObject({ url: PublicLink });
export const HostedStream = z.looseObject({
  url: z.string().min(1).max(32768),
  available_at: z.int().nonnegative().nullish(),
  filesize: z.int().positive().nullish(),
});
export const HostedSelection = z.looseObject({
  duration: z.number().nonnegative().nullish(),
  live_status: z.string().max(64).nullish(),
  url: HostedStream.shape.url.optional(),
  available_at: HostedStream.shape.available_at,
  filesize: HostedStream.shape.filesize,
  requested_formats: z.array(HostedStream).min(1).max(2).nullish(),
});
export const DownloadOutput = z.strictObject({ bytes: Bytes });

// 03-media.md
export const MediaInput = IntakeOutput;
export const ProbeOutput = z.looseObject({
  format: z.looseObject({ duration: z.string().optional() }),
  streams: z.array(
    z.looseObject({
      codec_type: z.string().optional(),
      codec_name: z.string().optional(),
      width: z.int().optional(),
      height: z.int().optional(),
      disposition: z.looseObject({ attached_pic: z.int().optional() }).optional(),
    }),
  ),
});
export const Millis = z
  .int()
  .min(0)
  .max(ClipSeconds.maxValue! * 1000);
export const MediaOutput = z.strictObject({
  durationMs: Millis.min(1),
  hasAudio: z.boolean(),
  frameTimesMs: z.array(Millis).min(1).max(12),
});

// 04-transcription.md
export const TranscriptionInput = MediaOutput;
export const WhisperOutput = z.looseObject({
  transcription: z.array(
    z.looseObject({
      offsets: z.looseObject({ from: z.int(), to: z.int() }),
      text: z.string(),
    }),
  ),
});
export const Segment = z.strictObject({
  startMs: Millis,
  endMs: Millis,
  text: z.string().min(1).max(2000),
});
export const TranscriptionOutput = z.strictObject({
  status: z.enum(["speech", "noAudio", "silent", "unavailable"]),
  segments: z.array(Segment).max(5000),
});

// 05-vision.md
export const VisualInput = z.strictObject({ index: z.int().min(0).max(11), atMs: Millis });
export const VisualOutput = z.strictObject({ detail: z.string().max(450) });
export const BatchReadings = z.strictObject({
  readings: z
    .array(VisualOutput.extend({ index: VisualInput.shape.index }))
    .min(1)
    .max(12),
});
export const Observation = VisualInput.extend({ detail: VisualOutput.shape.detail });
export const Observations = z.array(Observation).max(12);

// 06-inference.md
export const EvidenceIndex = z.int().min(0).max(4999);
export const References = z.array(z.string().min(1).max(3000)).max(30);
export const InferenceInput = z.strictObject({
  statements: z.array(z.strictObject({ index: EvidenceIndex, text: Segment.shape.text })).max(5000),
  observations: z
    .array(z.strictObject({ index: VisualInput.shape.index, text: VisualOutput.shape.detail }))
    .max(12),
  references: z
    .array(z.strictObject({ index: z.int().min(0).max(29), text: References.element }))
    .max(30),
});
export const ModelEnvelope = z.looseObject({
  message: z.looseObject({ content: z.string().min(1).max(32000) }),
});
export const Comparison = z.strictObject({
  claim: EvidenceIndex,
  target: z.enum(["statement", "frame", "reference"]),
  index: EvidenceIndex,
  relation: z.enum(["conflict", "match"]),
  reason: z.string().min(1).max(500),
});
export const Question = z.strictObject({
  claim: EvidenceIndex,
  question: z.string().min(1).max(300),
});
export const Proposal = Comparison.extend({
  claimQuote: z.string().max(500),
  evidenceQuote: z.string().max(500),
});
export const InferenceOutput = z.strictObject({
  comparisons: z.array(Proposal).max(8),
  questions: z.array(Question).max(4),
});

// 07-linking.md
export const GroundingInput = z.strictObject({
  sources: InferenceInput,
  proposals: InferenceOutput,
});
export const GroundingOutput = z.strictObject({
  comparisons: z.array(Comparison).max(8),
  questions: z.array(Question).max(4),
});

// 08-assessment.md
export const AssessmentInput = z.strictObject({
  media: MediaOutput,
  transcript: TranscriptionOutput,
  references: References,
  observations: Observations,
});
export const Outcome = z.enum(["conflict", "noConflict", "insufficient"]);
export const AssessmentOutput = z.strictObject({
  method: z.enum(["vision", "text", "rules", "none"]),
  outcome: Outcome,
  comparisons: z.array(Comparison).max(16),
  questions: z.array(Question).max(6),
});
export const Report = AssessmentInput.extend({ assessment: AssessmentOutput });

// 09-jobs.md
export const JobInput = IntakeInput;
export const Stage = z.enum([
  "queued",
  "fetching",
  "preparing",
  "transcribing",
  "watching",
  "comparing",
]);
export const JobBase = z.strictObject({
  id: JobId,
  engine: Engine.optional(),
  source: Source,
  createdAt: z.int().positive(),
  expiresAt: z.int().positive(),
});
export const JobOutput = z.discriminatedUnion("status", [
  JobBase.extend({ status: z.literal("working"), stage: Stage }),
  JobBase.extend({ status: z.literal("complete"), report: Report }),
  JobBase.extend({ status: z.literal("failed"), error: Failure }),
]);

// 10-http.md
export const HttpInput = z.strictObject({ id: JobId });
export const TailnetOrigin = z
  .string()
  .regex(/^https:\/\/[a-z0-9-]+(?:\.[a-z0-9-]+)+\.ts\.net(?::[0-9]{1,5})?$/);
export const HttpOutput = z.strictObject({
  media: z.boolean(),
  speech: z.boolean(),
  hostedLinks: z.boolean(),
  tailnetOrigin: TailnetOrigin.nullable(),
});
export const DeleteOutput = z.strictObject({ deleted: z.literal(true) });
export const ResourceInput = z.discriminatedUnion("kind", [
  HttpInput.extend({ kind: z.literal("video") }),
  HttpInput.extend({ kind: z.literal("frame"), index: z.int().min(0).max(11) }),
]);
export const ResourceOutput = z.strictObject({
  contentType: z.enum(["video/mp4", "image/jpeg"]),
  bytes: z.int().positive(),
});

// 11-access.md
export const AccessInput = z.strictObject({
  host: z.string().min(1).max(300),
  origin: z.string().max(400).nullable(),
  login: z.string().min(1).max(1024).nullable(),
  method: z.string().min(1).max(20),
  fetchSite: z.string().max(40).nullable(),
  forwarded: z.boolean(),
});
export const AccessOutput = z.boolean();

// 12-browser-client.md
export const VideoFile = z.file().min(1).max(500_000_000);
export const Submission = z
  .strictObject({
    input: IntakeInput,
    file: VideoFile.optional(),
  })
  .refine(({ input, file }) =>
    input.kind === "upload"
      ? file?.size === input.bytes && file?.name === input.name
      : file === undefined,
  );
export const ClientInput = z.discriminatedUnion("action", [
  z.strictObject({ action: z.literal("status") }),
  HttpInput.extend({ action: z.literal("poll") }),
  HttpInput.extend({ action: z.literal("delete") }),
  z.strictObject({ action: z.literal("submit"), submission: Submission }),
]);
export const UploadProgress = z.int().min(0).max(100);
export const ClientOutput = z.union([JobOutput, DeleteOutput, HttpOutput, Failure, UploadProgress]);

// 13-browser-source.md
export const PickerInput = z.strictObject({
  services: HttpOutput.nullable(),
  error: z.string().nullable(),
});
export const PickerOutput = Submission;
export const PreviewInput = z.discriminatedUnion("kind", [
  z.strictObject({ kind: z.literal("sample") }),
  z.strictObject({ kind: z.literal("upload"), file: VideoFile }),
]);
export const PreviewOutput = z.discriminatedUnion("status", [
  z.strictObject({ status: z.literal("ready"), seconds: ClipSeconds }),
  z.strictObject({ status: z.literal("tooLong"), seconds: z.number().gt(ClipSeconds.maxValue!) }),
  z.strictObject({ status: z.literal("unsupported") }),
]);

// 14-browser-progress.md
export const WorkingJob = JobOutput.options[0];
export const CompleteJob = JobOutput.options[1];
export const FailedJob = JobOutput.options[2];
export const ProgressInput = z.union([
  WorkingJob,
  FailedJob.extend({ canResubmit: z.boolean().optional() }),
  z.strictObject({ status: z.literal("uploading"), percent: UploadProgress, source: Source }),
  z.strictObject({ status: z.literal("loading"), id: JobId }),
  z.strictObject({ status: z.literal("disconnected"), id: JobId, message: z.string() }),
]);
export const ProgressOutput = z.enum(["cancel", "home", "retry", "resubmit"]);

// 15-browser-report.md
export const ReviewInput = CompleteJob.refine(
  ({ report: r }) =>
    r.assessment.comparisons.every(
      (c) =>
        r.transcript.segments[c.claim] !== undefined &&
        (c.target === "statement"
          ? c.index !== c.claim && r.transcript.segments[c.index] !== undefined
          : c.target === "reference"
            ? r.references[c.index] !== undefined
            : r.observations.some(
                (o) => o.index === c.index && r.media.frameTimesMs[c.index] === o.atMs,
              )),
    ) &&
    r.assessment.questions.every((q) => r.transcript.segments[q.claim] !== undefined) &&
    r.transcript.segments.every((s) => s.startMs < s.endMs && s.endMs <= r.media.durationMs) &&
    r.media.frameTimesMs.every((t) => t < r.media.durationMs),
);
export const ReviewOutput = z.enum(["home", "delete", "export"]);
export const Seek = z.strictObject({ atMs: Millis, sequence: z.int().positive() });

// 16-browser-player.md
export const PlayerInput = z.strictObject({
  id: JobId,
  seek: Seek.nullable(),
  durationMs: Millis.min(1),
});
export const PlayerOutput = Millis;

// 17-browser-history.md
export const HistoryItem = JobBase.extend({
  status: z.enum(["working", "failed", "complete"]),
  outcome: Outcome.optional(),
});
export const HistoryInput = z.array(HistoryItem).max(16);
export const HistoryOutput = z.discriminatedUnion("action", [
  HttpInput.extend({ action: z.literal("open") }),
  HttpInput.extend({ action: z.literal("delete") }),
  z.strictObject({ action: z.literal("close") }),
]);

// 18-browser-shell.md
export const ShellInput = z.union([z.literal(""), JobId]);
export const ShellOutput = z.union([z.literal(""), z.string().regex(/^#analysis\/[a-f0-9-]{36}$/)]);
export const DialogInput = z.discriminatedUnion("kind", [
  z.strictObject({ kind: z.literal("help") }),
  z.strictObject({ kind: z.literal("history"), items: HistoryInput }),
  z.strictObject({ kind: z.literal("delete"), id: JobId, name: DisplayName }),
]);
export const DialogOutput = HistoryOutput;

// 19-browser-export.md
export const ExportInput = ReviewInput;
export const ExportOutput = z.strictObject({
  name: z.string().regex(/^verity-\d{4}-\d\d-\d\d\.txt$/),
  content: z.string().min(1),
});

// 20-browser-private-link.md
export const PrivateLinkInput = z.strictObject({ id: JobId, tailnetOrigin: TailnetOrigin });
export const PrivateLinkOutput = z.url().refine((value) => {
  const url = new URL(value);
  return (
    !url.username &&
    !url.password &&
    !url.search &&
    url.pathname === "/" &&
    TailnetOrigin.safeParse(url.origin).success &&
    url.hash.startsWith("#analysis/") &&
    JobId.safeParse(url.hash.slice("#analysis/".length)).success
  );
});

// 21-chatgpt.md
export const AstraSlug = z.literal("gpt-6.3-astra");
export const ConnectionState = z.enum([
  "signedOut",
  "ready",
  "permission",
  "unavailable",
  "reconnect",
  "offline",
  "limited",
]);
export const ChatGPTInput = z.enum(["status", "connect", "disconnect", "callback"]);
export const ChatGPTOutput = z.strictObject({
  state: ConnectionState,
  local: z.boolean(),
  port: z.int().min(1).max(65535),
  account: z.string().max(128).nullable(),
  model: AstraSlug,
});
export const ChatGPTCallback = z.looseObject({
  state: z.string().min(20).max(128),
  code: z.string().min(1).max(8192).optional(),
  client_id: z
    .string()
    .regex(/^[a-zA-Z0-9_.:-]{1,256}$/)
    .optional(),
  error: z.string().max(300).optional(),
});
export const OAuthGrant = z.looseObject({
  access_token: z.string().min(1).max(32768),
  refresh_token: z.string().min(1).max(32768),
  token_type: z.string().min(1).max(32),
  expires_in: z.int().positive(),
  id_token: z.string().min(1).max(32768).optional(),
  scope: z.string().max(4096).optional(),
  earliest_refresh_at: z.union([z.number().nonnegative(), z.string().min(1).max(128)]).nullish(),
});
export const OAuthProblem = z.looseObject({
  error: z.union([z.string(), z.looseObject({ code: z.string() })]),
});
export const IdentityClaims = z.looseObject({
  sub: z.string().min(1).max(512),
  iat: z.int().nonnegative(),
  nonce: z.string().max(256).optional(),
  email: z.string().max(512).optional(),
  azp: z.string().max(256).optional(),
});
export const SigningKeys = z.looseObject({
  keys: z
    .array(z.looseObject({ kid: z.string().min(1) }))
    .min(1)
    .max(128),
});
export const AccountModels = z.looseObject({
  models: z.array(z.looseObject({ slug: z.string(), visibility: z.string().optional() })).max(4096),
});
export const DisconnectOutput = z.strictObject({ revoked: z.boolean() });
export const AccountRecord = z.strictObject({
  host: z.string().startsWith("urn:uuid:"),
  client: z.string().min(1).nullable(),
  subject: z.string().min(1).nullable(),
  label: z.string().max(128).nullable(),
  welcomed: z.boolean(),
  session: z
    .strictObject({
      id: z.uuidv4(),
      access: z.string().min(1),
      refresh: z.string().min(1),
      identity: z.string().min(1),
      pending_identity: z.string().min(1).max(32768).optional(),
      permitted: z.boolean(),
      expires: z.int().positive(),
      refresh_after: z.int().nonnegative(),
    })
    .nullable(),
});

// 22-astra.md
export const AstraPart = z.discriminatedUnion("type", [
  z.strictObject({ type: z.literal("input_text"), text: z.string().min(1).max(500000) }),
  z.strictObject({
    type: z.literal("input_image"),
    image_url: z.string().startsWith("data:image/jpeg;base64,").max(4000000),
    detail: z.literal("high"),
  }),
]);
export const AstraInput = z.strictObject({
  model: AstraSlug,
  instructions: z.string().min(1).max(20000),
  stream: z.literal(true),
  store: z.literal(false),
  input: z
    .array(z.strictObject({ role: z.literal("user"), content: z.array(AstraPart).min(1).max(26) }))
    .length(1),
  text: z.strictObject({
    format: z.strictObject({
      type: z.literal("json_schema"),
      name: z.enum(["BatchReadings", "InferenceOutput"]),
      strict: z.literal(true),
      schema: z.record(z.string(), z.unknown()),
    }),
  }),
});
export const AstraEvent = z.looseObject({ type: z.string().min(1).max(128) });
export const AstraCompleted = z.looseObject({
  type: z.literal("response.completed"),
  response: z.looseObject({
    model: z.string().min(1).max(256),
    status: z.literal("completed"),
    output: z
      .array(
        z.looseObject({
          type: z.string().min(1),
          content: z
            .array(z.looseObject({ type: z.string(), text: z.string().optional() }))
            .optional(),
        }),
      )
      .min(1),
  }),
});
export const AstraOutput = z.union([BatchReadings, InferenceOutput]);

// 23-browser-model.md
export const ModelPickerInput = z.strictObject({ engine: Engine });
export const ModelPickerOutput = Engine;
export const LoginResult = z.enum([
  "welcome",
  "connected",
  "denied",
  "failed",
  "mismatch",
  "permission",
  "unavailable",
  "offline",
  "limited",
  "reconnect",
]);

export type JobId = z.infer<typeof JobId>;
export type Failure = z.infer<typeof Failure>;
export type Bytes = z.infer<typeof Bytes>;
export type ClipSeconds = z.infer<typeof ClipSeconds>;
export type DisplayName = z.infer<typeof DisplayName>;
export type Notes = z.infer<typeof Notes>;
export type PublicLink = z.infer<typeof PublicLink>;
export type Engine = z.infer<typeof Engine>;
export type IntakeInput = z.infer<typeof IntakeInput>;
export type Source = z.infer<typeof Source>;
export type IntakeOutput = z.infer<typeof IntakeOutput>;
export type DownloadInput = z.infer<typeof DownloadInput>;
export type HostedStream = z.infer<typeof HostedStream>;
export type HostedSelection = z.infer<typeof HostedSelection>;
export type DownloadOutput = z.infer<typeof DownloadOutput>;
export type MediaInput = z.infer<typeof MediaInput>;
export type ProbeOutput = z.infer<typeof ProbeOutput>;
export type Millis = z.infer<typeof Millis>;
export type MediaOutput = z.infer<typeof MediaOutput>;
export type TranscriptionInput = z.infer<typeof TranscriptionInput>;
export type WhisperOutput = z.infer<typeof WhisperOutput>;
export type Segment = z.infer<typeof Segment>;
export type TranscriptionOutput = z.infer<typeof TranscriptionOutput>;
export type VisualInput = z.infer<typeof VisualInput>;
export type VisualOutput = z.infer<typeof VisualOutput>;
export type BatchReadings = z.infer<typeof BatchReadings>;
export type Observation = z.infer<typeof Observation>;
export type Observations = z.infer<typeof Observations>;
export type EvidenceIndex = z.infer<typeof EvidenceIndex>;
export type References = z.infer<typeof References>;
export type InferenceInput = z.infer<typeof InferenceInput>;
export type ModelEnvelope = z.infer<typeof ModelEnvelope>;
export type Comparison = z.infer<typeof Comparison>;
export type Question = z.infer<typeof Question>;
export type Proposal = z.infer<typeof Proposal>;
export type InferenceOutput = z.infer<typeof InferenceOutput>;
export type GroundingInput = z.infer<typeof GroundingInput>;
export type GroundingOutput = z.infer<typeof GroundingOutput>;
export type AssessmentInput = z.infer<typeof AssessmentInput>;
export type Outcome = z.infer<typeof Outcome>;
export type AssessmentOutput = z.infer<typeof AssessmentOutput>;
export type Report = z.infer<typeof Report>;
export type JobInput = z.infer<typeof JobInput>;
export type Stage = z.infer<typeof Stage>;
export type JobBase = z.infer<typeof JobBase>;
export type JobOutput = z.infer<typeof JobOutput>;
export type HttpInput = z.infer<typeof HttpInput>;
export type TailnetOrigin = z.infer<typeof TailnetOrigin>;
export type HttpOutput = z.infer<typeof HttpOutput>;
export type DeleteOutput = z.infer<typeof DeleteOutput>;
export type ResourceInput = z.infer<typeof ResourceInput>;
export type ResourceOutput = z.infer<typeof ResourceOutput>;
export type AccessInput = z.infer<typeof AccessInput>;
export type AccessOutput = z.infer<typeof AccessOutput>;
export type VideoFile = z.infer<typeof VideoFile>;
export type Submission = z.infer<typeof Submission>;
export type ClientInput = z.infer<typeof ClientInput>;
export type UploadProgress = z.infer<typeof UploadProgress>;
export type ClientOutput = z.infer<typeof ClientOutput>;
export type PickerInput = z.infer<typeof PickerInput>;
export type PickerOutput = z.infer<typeof PickerOutput>;
export type PreviewInput = z.infer<typeof PreviewInput>;
export type PreviewOutput = z.infer<typeof PreviewOutput>;
export type WorkingJob = z.infer<typeof WorkingJob>;
export type CompleteJob = z.infer<typeof CompleteJob>;
export type FailedJob = z.infer<typeof FailedJob>;
export type ProgressInput = z.infer<typeof ProgressInput>;
export type ProgressOutput = z.infer<typeof ProgressOutput>;
export type ReviewInput = z.infer<typeof ReviewInput>;
export type ReviewOutput = z.infer<typeof ReviewOutput>;
export type Seek = z.infer<typeof Seek>;
export type PlayerInput = z.infer<typeof PlayerInput>;
export type PlayerOutput = z.infer<typeof PlayerOutput>;
export type HistoryItem = z.infer<typeof HistoryItem>;
export type HistoryInput = z.infer<typeof HistoryInput>;
export type HistoryOutput = z.infer<typeof HistoryOutput>;
export type ShellInput = z.infer<typeof ShellInput>;
export type ShellOutput = z.infer<typeof ShellOutput>;
export type DialogInput = z.infer<typeof DialogInput>;
export type DialogOutput = z.infer<typeof DialogOutput>;
export type ExportInput = z.infer<typeof ExportInput>;
export type ExportOutput = z.infer<typeof ExportOutput>;
export type PrivateLinkInput = z.infer<typeof PrivateLinkInput>;
export type PrivateLinkOutput = z.infer<typeof PrivateLinkOutput>;
export type AstraSlug = z.infer<typeof AstraSlug>;
export type ConnectionState = z.infer<typeof ConnectionState>;
export type ChatGPTInput = z.infer<typeof ChatGPTInput>;
export type ChatGPTOutput = z.infer<typeof ChatGPTOutput>;
export type ChatGPTCallback = z.infer<typeof ChatGPTCallback>;
export type OAuthGrant = z.infer<typeof OAuthGrant>;
export type OAuthProblem = z.infer<typeof OAuthProblem>;
export type IdentityClaims = z.infer<typeof IdentityClaims>;
export type SigningKeys = z.infer<typeof SigningKeys>;
export type AccountModels = z.infer<typeof AccountModels>;
export type DisconnectOutput = z.infer<typeof DisconnectOutput>;
export type AccountRecord = z.infer<typeof AccountRecord>;
export type AstraPart = z.infer<typeof AstraPart>;
export type AstraInput = z.infer<typeof AstraInput>;
export type AstraEvent = z.infer<typeof AstraEvent>;
export type AstraCompleted = z.infer<typeof AstraCompleted>;
export type AstraOutput = z.infer<typeof AstraOutput>;
export type ModelPickerInput = z.infer<typeof ModelPickerInput>;
export type ModelPickerOutput = z.infer<typeof ModelPickerOutput>;
export type LoginResult = z.infer<typeof LoginResult>;
