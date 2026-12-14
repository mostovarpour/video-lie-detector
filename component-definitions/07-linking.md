# Source verification

Implemented by [grounding.rs](../backend/src/grounding.rs).

Link model proposals to the observed evidence before assessment. The model sees the same indexed texts that the verifier uses. Compare normalized tokens to handle punctuation, number words and clock notation. Require a real excerpt from both the spoken claim and the cited target. If an excerpt is missing or a proposed repair has multiple matches, discard that comparison. All displayed quotes and times come from the original indexed data.

Number and time normalization is also used by the rule-based comparison fallback.

## Contract

```ts
export const GroundingInput = z.strictObject({
  sources: InferenceInput,
  proposals: InferenceOutput,
});
export const GroundingOutput = z.strictObject({
  comparisons: z.array(Comparison).max(8),
  questions: z.array(Question).max(4),
});
```
