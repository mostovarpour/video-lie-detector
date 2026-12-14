# Recent analyses

Implemented by [history.ts](../frontend/src/history.ts) and [Dialogs.tsx](../frontend/src/Dialogs.tsx).

Remember recent capabilities and display metadata only in this browser. Never store the file, complete URL, transcript, or user notes in local storage. Reject corrupted history and drop expired rows. Check availability on reopening. Confirm destructive removal. If storage is unavailable retain in-memory history for this tab.

## Contract

```ts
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
```
