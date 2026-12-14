import { useEffect, useState } from "react";
import { Check, Link2 } from "lucide-react";
import { PrivateLinkInput, PrivateLinkOutput } from "../../contracts/index.ts";

export function PrivateLink({ data }: { data: PrivateLinkInput }) {
  const { tailnetOrigin, id } = PrivateLinkInput.parse(data);
  const url = PrivateLinkOutput.parse(tailnetOrigin + "/#analysis/" + id);
  const [state, setState] = useState<"ready" | "copied" | "manual">("ready");
  useEffect(() => {
    if (state !== "copied") return;
    const timer = window.setTimeout(() => setState("ready"), 3000);
    return () => window.clearTimeout(timer);
  }, [state]);
  async function copy() {
    if (state === "manual") {
      setState("ready");
      return;
    }
    try {
      await navigator.clipboard.writeText(url);
      setState("copied");
    } catch {
      setState("manual");
    }
  }
  return (
    <span className="private-link">
      <button
        type="button"
        className="secondary"
        onClick={copy}
        title="Open on a device signed in to your Tailscale account"
        aria-label={state === "copied" ? "Link copied" : "Copy link"}
      >
        {state === "copied" ? <Check size={17} /> : <Link2 size={17} />}
        <span aria-live="polite">{state === "copied" ? "Link copied" : "Copy link"}</span>
      </button>
      {state === "manual" && (
        <label>
          Private Tailscale link
          <input
            type="text"
            readOnly
            value={url}
            autoFocus
            onFocus={(e) => e.target.select()}
            onClick={(e) => e.currentTarget.select()}
          />
        </label>
      )}
    </span>
  );
}
