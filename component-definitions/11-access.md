# Local and Tailscale access

Implemented by [main.rs](../backend/src/main.rs) and [the macOS service helper](../scripts/tailscale.sh).

Listen on loopback. For direct connections require a local Host and reject forwarded identity. For Tailscale require the configured DNS name and the exact login supplied by Tailscale Serve. Accept state-changing browser requests only from the matching origin. A missing or mismatched remote identity denies access. Do not include the login value in the status response or logs.

The macOS helper manages a per-user LaunchAgent and the HTTPS proxy on port 443. It checks for port conflicts and does not replace other listeners or enable Funnel. Configuration includes the private hostname and account login returned by the local Tailscale daemon. The HTTP gateway can expose the configured HTTPS origin to build a same-account report link.

The owner may use the connected model through Tailscale. Only a direct loopback request on the server port can begin authorization, receive the OAuth callback or disconnect ChatGPT. Verify the one-time state on the callback.

When explicitly restarting the macOS service, first allow graceful shutdown. If an old streaming connection holds it open beyond the grace period, replace the process only after confirming the loopback listener has closed and the old service PID is unchanged. Check the new process and its status endpoint.

## Contract

```ts
export const AccessInput = z.strictObject({
  host: z.string().min(1).max(300),
  origin: z.string().max(400).nullable(),
  login: z.string().min(1).max(1024).nullable(),
  method: z.string().min(1).max(20),
  fetchSite: z.string().max(40).nullable(),
  forwarded: z.boolean(),
});
export const AccessOutput = z.boolean();
```
