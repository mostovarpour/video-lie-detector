# Browser API client

Implemented by [client.ts](../frontend/src/client.ts).

Translate a validated command into a same-origin request. Send metadata before a file and measure actual upload progress. Validate every response, including deletion and errors, before releasing it to a view. Use the UUID capability to construct media routes, never a remote URL from the user. Check that the metadata and binary payload correspond before sending any bytes.

## Contract

```ts
export const VideoFile = z.file().min(1).max(500_000_000);
export const Submission = z
  .strictObject({
    input: IntakeInput,
    file: VideoFile.optional(),
  })
  .refine(({ input, file }) =>
    input.kind === "upload"
      ? file?.size === input.bytes && file?.name === input.name
      : file === undefined,
  );
export const ClientInput = z.discriminatedUnion("action", [
  z.strictObject({ action: z.literal("status") }),
  HttpInput.extend({ action: z.literal("poll") }),
  HttpInput.extend({ action: z.literal("delete") }),
  z.strictObject({ action: z.literal("submit"), submission: Submission }),
]);
export const UploadProgress = z.int().min(0).max(100);
export const ClientOutput = z.union([JobOutput, DeleteOutput, HttpOutput, Failure, UploadProgress]);
```
