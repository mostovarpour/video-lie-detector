# Video intake

Implemented by [intake.rs](../backend/src/intake.rs) and [the browser client](../frontend/src/client.ts).

Accept one source. A JSON request carries a sample or a public link. A multipart upload carries a JSON `metadata` field first and one `video` field containing exactly the declared number of bytes. The upload's display name never becomes a path. Limit the body while streaming. The optional notes are separate user-supplied evidence, one item per line.

Only an explicit `engine: "astra"` request can send evidence to OpenAI. Every other accepted submission stays local. The engine selected for this job is fixed at submission time.

The output is a display label and the actual size of the local video. Treat media bytes as opaque until inspection. The job directory is a private, process-owned capability rather than part of the public wire format. All component errors use `Failure`.

## Contract

```ts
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
```
