# Report export

Implemented by [export.ts](../frontend/src/export.ts).

Build a human-readable UTF-8 text report in the browser. Include the source, selected analysis model, method, uncertainty, time references, comparisons, visible details, optional notes and full transcript. Never include account information, an access capability or a private source URL. Keep the generated download local.

## Contract

```ts
export const ExportInput = ReviewInput;
export const ExportOutput = z.strictObject({
  name: z.string().regex(/^verity-\d{4}-\d\d-\d\d\.txt$/),
  content: z.string().min(1),
});
```
