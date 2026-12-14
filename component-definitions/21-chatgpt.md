# ChatGPT connection

Implemented by [chatgpt.rs](../backend/src/chatgpt.rs) and [main.rs](../backend/src/main.rs).

The owner connects Verity in a browser on the host using [Sign in with ChatGPT](https://developers.openai.com/siwc/token-sharing-open-source/sign-in). A fresh single-use state, nonce and PKCE challenge bind the authorization to the host's loopback callback. Validate the returned ID token with the issuer's signing key, audience, expiry, subject and nonce. Save the installation ID, issued client ID and verified account mapping. Keep this installation's token set in a private file with restricted permissions.

Only accept the plan scope granted to Verity. Check the authorized [model catalog](https://developers.openai.com/siwc/token-sharing-open-source/models-and-inference) for the requested slug. Serialize token rotation. Bind pending analyses to the current sign-in. A sign-out attempts revocation, clears local tokens and invalidates pending authorizations. Only the local browser can initiate or disconnect a sign-in. The authenticated owner can check availability and request an analysis over Tailscale. No credentials flow to the browser UI, logs, history or exports.

On rotation, normalize a numeric or RFC 3339 refresh timestamp to Unix seconds. If a new identity token is returned, save the replacement credentials as pending and verify the signature and original subject before inference. Keep the registration when a terminal refresh error requires a new sign-in. Preserve the connection through transient outages.

## Contract

```ts
export const AstraSlug = z.literal("gpt-6.3-astra");
export const ConnectionState = z.enum([
  "signedOut",
  "ready",
  "permission",
  "unavailable",
  "reconnect",
  "offline",
  "limited",
]);
export const ChatGPTInput = z.enum(["status", "connect", "disconnect", "callback"]);
export const ChatGPTOutput = z.strictObject({
  state: ConnectionState,
  local: z.boolean(),
  port: z.int().min(1).max(65535),
  account: z.string().max(128).nullable(),
  model: AstraSlug,
});
export const ChatGPTCallback = z.looseObject({
  state: z.string().min(20).max(128),
  code: z.string().min(1).max(8192).optional(),
  client_id: z
    .string()
    .regex(/^[a-zA-Z0-9_.:-]{1,256}$/)
    .optional(),
  error: z.string().max(300).optional(),
});
export const OAuthGrant = z.looseObject({
  access_token: z.string().min(1).max(32768),
  refresh_token: z.string().min(1).max(32768),
  token_type: z.string().min(1).max(32),
  expires_in: z.int().positive(),
  id_token: z.string().min(1).max(32768).optional(),
  scope: z.string().max(4096).optional(),
  earliest_refresh_at: z.union([z.number().nonnegative(), z.string().min(1).max(128)]).nullish(),
});
export const OAuthProblem = z.looseObject({
  error: z.union([z.string(), z.looseObject({ code: z.string() })]),
});
export const IdentityClaims = z.looseObject({
  sub: z.string().min(1).max(512),
  iat: z.int().nonnegative(),
  nonce: z.string().max(256).optional(),
  email: z.string().max(512).optional(),
  azp: z.string().max(256).optional(),
});
export const SigningKeys = z.looseObject({
  keys: z
    .array(z.looseObject({ kid: z.string().min(1) }))
    .min(1)
    .max(128),
});
export const AccountModels = z.looseObject({
  models: z.array(z.looseObject({ slug: z.string(), visibility: z.string().optional() })).max(4096),
});
export const DisconnectOutput = z.strictObject({ revoked: z.boolean() });
export const AccountRecord = z.strictObject({
  host: z.string().startsWith("urn:uuid:"),
  client: z.string().min(1).nullable(),
  subject: z.string().min(1).nullable(),
  label: z.string().max(128).nullable(),
  welcomed: z.boolean(),
  session: z
    .strictObject({
      id: z.uuidv4(),
      access: z.string().min(1),
      refresh: z.string().min(1),
      identity: z.string().min(1),
      pending_identity: z.string().min(1).max(32768).optional(),
      permitted: z.boolean(),
      expires: z.int().positive(),
      refresh_after: z.int().nonnegative(),
    })
    .nullable(),
});
```
