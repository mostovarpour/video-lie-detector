# Private report links

Implemented by [PrivateLink.tsx](../frontend/src/PrivateLink.tsx).

Offer a link for opening this report on another device signed into the same Tailscale account. Build the link from the server's configured HTTPS origin and the job capability. Leave out original media URLs, names and user notes. Copy only after a user action. If clipboard access is denied, show a selectable link. The link expires with the report.

## Contract

```ts
export const PrivateLinkInput = z.strictObject({ id: JobId, tailnetOrigin: TailnetOrigin });
export const PrivateLinkOutput = z.url().refine((value) => {
  const url = new URL(value);
  return (
    !url.username &&
    !url.password &&
    !url.search &&
    url.pathname === "/" &&
    TailnetOrigin.safeParse(url.origin).success &&
    url.hash.startsWith("#analysis/") &&
    JobId.safeParse(url.hash.slice("#analysis/".length)).success
  );
});
```
