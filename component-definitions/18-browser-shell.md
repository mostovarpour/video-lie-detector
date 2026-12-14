# Navigation and dialogs

Implemented by [App.tsx](../frontend/src/App.tsx) and [Dialogs.tsx](../frontend/src/Dialogs.tsx).

Read the initial URL fragment, restore a valid job after a reload, and handle browser history navigation. Only generated UUIDs enter the route. Keep the capability in the fragment, out of referrers and server access logs. The shell owns polling, cancellation, retry, history and modal navigation. Close dialogs via Escape or the close action and restore focus to the trigger.

Keep only the active URL submission in memory while it is pending or available for retry. Clear it on completion or navigation away. A retry submits the same URL and notes as a new job, replacing the failed entry in this tab. Never persist those inputs to local storage.

## Contract

```ts
export const ShellInput = z.union([z.literal(""), JobId]);
export const ShellOutput = z.union([z.literal(""), z.string().regex(/^#analysis\/[a-f0-9-]{36}$/)]);
export const DialogInput = z.discriminatedUnion("kind", [
  z.strictObject({ kind: z.literal("help") }),
  z.strictObject({ kind: z.literal("history"), items: HistoryInput }),
  z.strictObject({ kind: z.literal("delete"), id: JobId, name: DisplayName }),
]);
export const DialogOutput = HistoryOutput;
```
