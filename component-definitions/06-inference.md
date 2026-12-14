# Evidence comparison

Implemented by [inference.rs](../backend/src/inference.rs).

Prepare a bounded transcript window with stable statement indices, optional reference lines and independent readings of the sampled frames. The model has no tools. Treat all media and notes as untrusted data. Ask only about specific factual claims. No inferences about honesty from a face, voice or behavior.

Send the generated JSON Schema for `InferenceOutput` as the response format. Every candidate must include two excerpts. Resolve them against the corresponding sources in the current window and emit only validated indices. A mismatched index can be repaired only when a single source matches the excerpt. The model cannot choose the final outcome, insert a quote or supply a timestamp. When local inference is unavailable, use narrower checks. Astra uses much larger windows so distant statements can be compared in one request. An Astra failure ends the job with a clear error.

## Contract

```ts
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
```
