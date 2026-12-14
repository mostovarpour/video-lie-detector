# Frame reading

Implemented by [vision.rs](../backend/src/vision.rs).

Read sampled stills independently of the transcript and notes. The local vision model receives one JPEG per call. GPT-6.3 Astra receives an indexed batch of JPEGs and must supply one reading per frame. The server attaches each original frame index and time. Do not infer intent, identity or emotions.

An empty observation means no detail was recovered. If local inference is unavailable, provide frames for manual review. For a failed ChatGPT request, stop and report the error. Never substitute another provider silently.

## Contract

```ts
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
```
