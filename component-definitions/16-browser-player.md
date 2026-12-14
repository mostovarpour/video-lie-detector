# Video playback

Implemented by [Player.tsx](../frontend/src/Player.tsx).

Stream the prepared MP4 through the protected resource URL with native volume, fullscreen and seek controls. Follow evidence jumps on the millisecond clock. Emit the current playback time for transcript highlighting. Playback failures do not erase the text report.

## Contract

```ts
export const PlayerInput = z.strictObject({
  id: JobId,
  seek: Seek.nullable(),
  durationMs: Millis.min(1),
});
export const PlayerOutput = Millis;
```
