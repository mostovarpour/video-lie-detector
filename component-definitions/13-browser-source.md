# Source picker and preview

Implemented by [SourcePicker.tsx](../frontend/src/SourcePicker.tsx).

Offer a local file picker, drag and drop, a link field and the built-in fictional interview. File bytes stay in the browser until submission. Show a local preview via a temporary object URL. Release the URL when the file changes or the view closes. For external URLs leave the fetch to the Rust downloader. Validate the source, display name, size and optional notes before emitting a submission.

Use the [model picker](23-browser-model.md) for URLs, uploads and the fictional sample. Each request carries the selected engine. An omitted selection is local. Changing the selection alone never submits a video.

## Contract

```ts
export const PickerInput = z.strictObject({
  services: HttpOutput.nullable(),
  error: z.string().nullable(),
});
export const PickerOutput = Submission;
export const PreviewInput = z.discriminatedUnion("kind", [
  z.strictObject({ kind: z.literal("sample") }),
  z.strictObject({ kind: z.literal("upload"), file: VideoFile }),
]);
export const PreviewOutput = z.discriminatedUnion("status", [
  z.strictObject({ status: z.literal("ready"), seconds: ClipSeconds }),
  z.strictObject({ status: z.literal("tooLong"), seconds: z.number().gt(ClipSeconds.maxValue!) }),
  z.strictObject({ status: z.literal("unsupported") }),
]);
```
