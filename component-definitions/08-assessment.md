# Assessment and evidence links

Implemented by [assessment.rs](../backend/src/assessment.rs).

Combine the selected model's candidates with local checks for opposing and incompatible repeated statements. Reject dangling indices, self-comparisons, duplicates, speculation and unsupported frame descriptions. Cite the original text and images by index. Unverified prompts are kept separate from evidence.

One grounded discrepancy is a possible conflict. Agreement or multiple statements without a detected conflict cannot establish truth. A clip with no usable speech or too little comparable material yields insufficient evidence. The assessment contains no score for a person's honesty.

## Contract

```ts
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
```
