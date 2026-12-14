# Report and evidence viewer

Implemented by [Review.tsx](../frontend/src/Review.tsx).

Present the evidence outcome separately from the question of intent. A finding may link to another timestamped statement, a sampled frame or a reference line. Display the transcript and frame readings alongside the original video. Validate that every comparison index resolves. Keep user notes and AI readings attributed to their sources. The browser can export the current report or ask the shell to start over or delete it.

Display the model selected for this job alongside the actual analysis method. Reloading the report or changing the browser's current model leaves this attribution intact.

## Contract

```ts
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
```
