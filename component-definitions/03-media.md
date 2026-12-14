# Media inspection and playback

Implemented by [media.rs](../backend/src/media.rs).

Read only the job's local file. Use FFprobe to identify actual video streams, reject unsupported containers and enforce the time and geometry limits. Remux or transcode for browser playback. Extract ordered JPEG samples and, when an audio stream exists, mono 16 kHz PCM for speech recognition. Times are zero-based milliseconds on the playback clock. The frame number is its index in `frameTimesMs`.

The probe response is an external format. Ignore extra metadata. No original tags, filesystem paths or subprocess error output are part of the report. Accept clips up to 60 minutes. Scale the playback bitrate to the clip length to stay inside the storage budget.

## Contract

```ts
export const MediaInput = IntakeOutput;
export const ProbeOutput = z.looseObject({
  format: z.looseObject({ duration: z.string().optional() }),
  streams: z.array(
    z.looseObject({
      codec_type: z.string().optional(),
      codec_name: z.string().optional(),
      width: z.int().optional(),
      height: z.int().optional(),
      disposition: z.looseObject({ attached_pic: z.int().optional() }).optional(),
    }),
  ),
});
export const Millis = z
  .int()
  .min(0)
  .max(ClipSeconds.maxValue! * 1000);
export const MediaOutput = z.strictObject({
  durationMs: Millis.min(1),
  hasAudio: z.boolean(),
  frameTimesMs: z.array(Millis).min(1).max(12),
});
```
