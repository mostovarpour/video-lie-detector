# Speech transcription

Implemented by [transcribe.rs](../backend/src/transcribe.rs).

The audio artifact is a PCM WAV from Media. Distinguish missing audio, silence, failed recognition and actual speech. Keep the recognizer's wording when splitting segments. Remove empty annotations, clamp times to the clip, and omit output without usable words. A timestamp is a navigation aid, not a speaker identity.

## Contract

```ts
export const TranscriptionInput = MediaOutput;
export const WhisperOutput = z.looseObject({
  transcription: z.array(
    z.looseObject({
      offsets: z.looseObject({ from: z.int(), to: z.int() }),
      text: z.string(),
    }),
  ),
});
export const Segment = z.strictObject({
  startMs: Millis,
  endMs: Millis,
  text: z.string().min(1).max(2000),
});
export const TranscriptionOutput = z.strictObject({
  status: z.enum(["speech", "noAudio", "silent", "unavailable"]),
  segments: z.array(Segment).max(5000),
});
```
