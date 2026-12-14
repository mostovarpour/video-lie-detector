# Analysis lifecycle and private storage

Implemented by [jobs.rs](../backend/src/jobs.rs).

Allocate one random capability and a private directory per request. Bound the number of uploads and serialize heavy analysis. Only a holder of the capability may poll, read media, or delete a job. Deletion cancels queued and running work. Expiry and shutdown remove private files. Never include user notes, URL queries or a transcript in logs.

State advances from a pending stage to either a complete report or a structured failure. All absolute timestamps use Unix milliseconds. The browser can resume a job by its ID after reloading.

Bind each Astra job to the session authorized at submission. Check that session again before each inference request. Preserve the selected engine on every job state. The optional field allows older local history entries to load. Keep connection records outside temporary media directories.

## Contract

```ts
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
```
