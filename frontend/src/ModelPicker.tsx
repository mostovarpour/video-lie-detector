import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown, Cpu, ExternalLink, LoaderCircle, Sparkles, X } from "lucide-react";
import {
  ChatGPTInput,
  ChatGPTOutput,
  DisconnectOutput,
  Engine,
  LoginResult,
  ModelPickerInput,
  ModelPickerOutput,
  type ConnectionState,
} from "../../contracts/index.ts";

const savedKey = "verity.model.v1";
const usage = "https://chatgpt.com/settings/usage";
export function preferredEngine(): Engine {
  try {
    return Engine.safeParse(localStorage.getItem(savedKey)).data ?? "local";
  } catch {
    return "local";
  }
}

const statusText: Record<ConnectionState, string> = {
  ready: "GPT-6.3 Astra is available on this connection.",
  signedOut: "Connect an eligible ChatGPT account to check access to Astra.",
  permission: "Allow Verity to use your ChatGPT plan to enable Astra.",
  unavailable: "This connection doesn’t list GPT-6.3 Astra. Check your plan and workspace.",
  reconnect: "Your session needs a new sign-in.",
  offline: "Verity couldn’t reach ChatGPT. Check the host’s connection and try again.",
  limited: "You’ve reached a ChatGPT usage limit. Review usage or switch to local analysis.",
};
const signInProblem: Partial<Record<LoginResult, string>> = {
  denied: "You cancelled sign-in. Your previous settings are unchanged.",
  failed: "Verity couldn’t verify the sign-in. Start again on this Mac.",
  mismatch: "That account doesn’t match the connected account. Sign in with the original account.",
};

export function ManageUsage() {
  return (
    <a className="manage-usage" href={usage} target="_blank" rel="noopener noreferrer">
      Manage usage
      <ExternalLink size={13} />
    </a>
  );
}

function callbackResult() {
  return LoginResult.safeParse(new URL(location.href).searchParams.get("chatgpt")).data;
}

export function ModelPicker({
  data,
  onChange,
}: {
  data: ModelPickerInput;
  onChange: (value: ModelPickerOutput) => void;
}) {
  const { engine } = ModelPickerInput.parse(data);
  const dialog = useRef<HTMLDialogElement>(null);
  const [result, setResult] = useState(callbackResult);
  const [open, setOpen] = useState(!!result);
  const [status, setStatus] = useState<ChatGPTOutput | null>(null);
  const [notice, setNotice] = useState("");
  const [refresh, setRefresh] = useState(0);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const connected = status?.state === "ready";
  const astra = engine === "astra";
  const welcome = result === "welcome" && connected;

  useEffect(() => {
    if (!result) return;
    const url = new URL(location.href);
    url.searchParams.delete("chatgpt");
    history.replaceState(history.state, "", url.pathname + url.search + url.hash);
  }, [result]);
  useEffect(() => {
    const element = dialog.current;
    if (!open || !element) return;
    element.showModal();
    const update = () => setRefresh((n) => n + 1);
    window.addEventListener("focus", update);
    return () => {
      element.close();
      window.removeEventListener("focus", update);
    };
  }, [open]);
  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    async function read() {
      try {
        ChatGPTInput.parse("status");
        const reply = await fetch("/api/chatgpt", { cache: "no-store", signal: controller.signal });
        if (!reply.ok) throw Error();
        const value = ChatGPTOutput.parse(await reply.json());
        if (!controller.signal.aborted) setStatus(value);
      } catch {
        if (!controller.signal.aborted) {
          setStatus(null);
          setNotice("The connection status is unavailable. Try again or use local analysis.");
        }
      }
    }
    void read();
    return () => controller.abort();
  }, [refresh, open]);

  useEffect(() => {
    const sync = (event: StorageEvent) => {
      if (event.key === savedKey) {
        onChange(preferredEngine());
        setConfirm(false);
        setResult(undefined);
        setNotice("");
        if (event.newValue) setOpen(false);
        else setRefresh((n) => n + 1);
      }
    };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  }, [onChange]);

  function close() {
    setOpen(false);
    setStatus(null);
    setResult(undefined);
    setNotice("");
    setConfirm(false);
  }
  function choose(next: Engine) {
    const value = ModelPickerOutput.parse(next);
    try {
      localStorage.setItem(savedKey, value);
    } catch {
      /* This tab can still select the model. */
    }
    onChange(value);
    close();
  }
  async function disconnect() {
    setBusy(true);
    try {
      ChatGPTInput.parse("disconnect");
      const response = await fetch("/api/chatgpt", { method: "DELETE" });
      if (!response.ok) throw Error();
      const { revoked } = DisconnectOutput.parse(await response.json());
      try {
        localStorage.removeItem(savedKey);
      } catch {
        /* In-memory selection only. */
      }
      onChange(ModelPickerOutput.parse("local"));
      setStatus(null);
      setRefresh((n) => n + 1);
      setConfirm(false);
      setResult(undefined);
      setNotice(
        revoked
          ? "ChatGPT disconnected."
          : "Disconnected on this Mac. Check your ChatGPT settings to finish revoking access.",
      );
    } catch {
      setNotice("Couldn’t confirm sign-out. Check the connection and try again.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <div className="model-line">
        <button
          type="button"
          className="model-trigger"
          aria-haspopup="dialog"
          onClick={() => setOpen(true)}
        >
          <span>{astra ? <Sparkles size={17} /> : <Cpu size={17} />} Analysis model</span>
          <strong>
            {astra ? "GPT-6.3 Astra" : "Local"}
            <ChevronDown size={16} />
          </strong>
        </button>
        {astra && (
          <div className="plan-line">
            Using ChatGPT plan <ManageUsage />
          </div>
        )}
      </div>
      {open && (
        <dialog
          ref={dialog}
          aria-labelledby="model-title"
          onCancel={(e) => {
            e.preventDefault();
            if (!busy) close();
          }}
          onClick={(e) => {
            if (!busy && e.target === e.currentTarget) close();
          }}
        >
          <div className="dialog-inside model-options">
            <div className="dialog-head">
              <h2 id="model-title">{welcome ? "ChatGPT connected" : "Analysis model"}</h2>
              <button
                type="button"
                disabled={busy}
                aria-label="Close dialog"
                className="icon-button"
                onClick={close}
              >
                <X />
              </button>
            </div>
            {welcome && (
              <p className="intro-plan">
                You can now use your ChatGPT plan for eligible requests in Verity. You can manage
                usage in ChatGPT settings.
              </p>
            )}
            {result && signInProblem[result] && (
              <p className="alert" role="alert">
                {signInProblem[result]}
              </p>
            )}
            <button
              type="button"
              className="model-option"
              aria-pressed={!astra}
              onClick={() => choose("local")}
              disabled={busy}
            >
              <Cpu />
              <span>
                <strong>Local analysis</strong>
                <small>
                  Keep speech, frames and notes on this server. Uses Ollama when available, with
                  Gemma 4 by default.
                </small>
              </span>
              {!astra && <Check aria-label="Selected" />}
            </button>
            <div className={"model-option cloud" + (astra ? " selected" : "")}>
              <Sparkles />
              <div>
                <strong>GPT-6.3 Astra</strong>
                <small>
                  Uses your ChatGPT plan or available credits. Sends sampled frames, the transcript
                  and your notes to OpenAI. Video and audio files stay on this server.
                </small>
                {status && (
                  <p role="status" className="account-status">
                    {status.account && <b>{status.account}</b>}
                    {statusText[status.state]}
                  </p>
                )}
                {!status && !notice && (
                  <p className="account-status">
                    <LoaderCircle className="spin" size={15} /> Checking connection…
                  </p>
                )}
                {connected && (
                  <button
                    type="button"
                    className="primary select-astra"
                    disabled={busy}
                    onClick={() => choose("astra")}
                  >
                    {astra ? "Keep GPT-6.3 Astra" : "Use GPT-6.3 Astra"}
                  </button>
                )}
                {status && !connected && status.local && status.state !== "limited" && (
                  <a
                    className="chatgpt-connect"
                    data-oai-siwc-button=""
                    href="/auth/chatgpt"
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    Continue with ChatGPT <ExternalLink size={15} />
                  </a>
                )}
                {status && !connected && !status.local && status.state !== "limited" && (
                  <p className="host-setup">
                    On the host Mac, open <code>http://127.0.0.1:{status.port}/</code> and choose{" "}
                    <b>Analysis model</b> to connect. Then check again here.
                  </p>
                )}
                <div className="plan-actions">
                  <ManageUsage />
                  {!connected && (
                    <button
                      type="button"
                      onClick={() => {
                        setNotice("");
                        setRefresh((n) => n + 1);
                      }}
                    >
                      Check again
                    </button>
                  )}
                  {status?.local && status.state !== "signedOut" && !confirm && (
                    <button type="button" disabled={busy} onClick={() => setConfirm(true)}>
                      Disconnect
                    </button>
                  )}
                </div>
                {confirm && (
                  <div className="confirm-disconnect">
                    <p>Disconnect ChatGPT for all your devices? Active Astra analyses may stop.</p>
                    <button type="button" disabled={busy} onClick={disconnect}>
                      Yes, disconnect
                    </button>
                    <button type="button" disabled={busy} onClick={() => setConfirm(false)}>
                      Cancel
                    </button>
                  </div>
                )}
              </div>
            </div>
            {notice && (
              <p className="account-status" role="status">
                {notice}
              </p>
            )}
          </div>
        </dialog>
      )}
    </>
  );
}
