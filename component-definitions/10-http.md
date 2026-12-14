# Private HTTP gateway

Implemented by [main.rs](../backend/src/main.rs) and [client.ts](../frontend/src/client.ts).

Serve the TypeScript build and same-origin API from one loopback port. Support Tailscale Serve for remote HTTPS access, with a configured host and owner identity check. Reject cross-origin writes. Disable caching for API responses.

POST /api/analyses accepts IntakeInput and returns a JobOutput with status 202. GET /api/analyses/{id} returns JobOutput. DELETE on that path returns DeleteOutput. GET /api/status returns HttpOutput. Failures use Failure. The video and frame subroutes consume ResourceInput and return binary ResourceOutput representations with standard range semantics.

The [ChatGPT connection](21-chatgpt.md) defines the account routes. GET /api/chatgpt returns ChatGPTOutput. DELETE /api/chatgpt returns DisconnectOutput on the host. GET /auth/chatgpt begins a sign-in. GET /auth/callback accepts ChatGPTCallback and redirects with a short result code. Disable caching and omit referrers on both authentication routes.

## Contract

```ts
export const HttpInput = z.strictObject({ id: JobId });
export const TailnetOrigin = z
  .string()
  .regex(/^https:\/\/[a-z0-9-]+(?:\.[a-z0-9-]+)+\.ts\.net(?::[0-9]{1,5})?$/);
export const HttpOutput = z.strictObject({
  media: z.boolean(),
  speech: z.boolean(),
  hostedLinks: z.boolean(),
  tailnetOrigin: TailnetOrigin.nullable(),
});
export const DeleteOutput = z.strictObject({ deleted: z.literal(true) });
export const ResourceInput = z.discriminatedUnion("kind", [
  HttpInput.extend({ kind: z.literal("video") }),
  HttpInput.extend({ kind: z.literal("frame"), index: z.int().min(0).max(11) }),
]);
export const ResourceOutput = z.strictObject({
  contentType: z.enum(["video/mp4", "image/jpeg"]),
  bytes: z.int().positive(),
});
```
