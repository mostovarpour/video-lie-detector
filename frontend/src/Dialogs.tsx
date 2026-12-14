import { useEffect, useRef } from "react";
import {
  CheckCircle2,
  ChevronRight,
  Clock3,
  FileVideo,
  History,
  Link2,
  LockKeyhole,
  MessageSquareQuote,
  ScanLine,
  SearchCheck,
  Trash2,
  X,
} from "lucide-react";
import { DialogInput, DialogOutput } from "../../contracts/index.ts";
import { outcomes } from "./format";

interface Props {
  data: DialogInput;
  onAction: (action: DialogOutput) => void;
  busy: boolean;
  problem: string;
}
export function Dialogs({ data, onAction, busy, problem }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const state = DialogInput.parse(data);
  const send = (event: DialogOutput) => {
    if (!busy) onAction(DialogOutput.parse(event));
  };
  const close = () => send({ action: "close" });
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    return () => el.close();
  }, [state.kind]);

  return (
    <dialog
      ref={dialog}
      aria-labelledby="dialog-title"
      onCancel={(event) => {
        event.preventDefault();
        close();
      }}
      onClick={(event) => {
        if (event.target === event.currentTarget) close();
      }}
    >
      <div className="dialog-inside">
        <div className="dialog-head">
          <h2 id="dialog-title">
            {state.kind === "help"
              ? "How it works"
              : state.kind === "history"
                ? "Analysis history"
                : "Delete analysis?"}
          </h2>
          <button
            type="button"
            disabled={busy}
            className="icon-button"
            aria-label="Close dialog"
            onClick={close}
          >
            <X />
          </button>
        </div>
        {state.kind === "help" && (
          <>
            <div className="steps">
              <section>
                <span>
                  <MessageSquareQuote />
                </span>
                <div>
                  <h3>Transcribe the speech</h3>
                  <p>
                    Upload a clip or paste a public link. Short videos with one speaker and clear
                    English audio work best. Use a video up to 500 MB and 60 minutes.
                  </p>
                </div>
              </section>
              <section>
                <span>
                  <ScanLine />
                </span>
                <div>
                  <h3>Review the footage</h3>
                  <p>
                    The selected model checks sampled frames for details such as dates and receipts.
                    It can miss brief events.
                  </p>
                </div>
              </section>
              <section>
                <span>
                  <SearchCheck />
                </span>
                <div>
                  <h3>Compare the evidence</h3>
                  <p>
                    Verity looks for conflicting statements and compares them with visible details
                    and any notes you add. Tap a timestamp to check the original.
                  </p>
                </div>
              </section>
            </div>
            <div className="info-block">
              <h3>Can a video prove a lie?</h3>
              <p>
                No. A contradiction may reflect a mistake, a different speaker or a misheard word.
                Verity doesn’t score faces, voices or intent. A consistent account can still be
                false.
              </p>
            </div>
            <p className="small-note">
              <LockKeyhole />
              Local analysis runs on this server. Astra sends sampled frames, transcript and notes
              to OpenAI using your ChatGPT plan. Links contact the video provider. The server keeps
              up to 16 analyses for 24 hours or until a restart. You can delete them sooner.
            </p>
          </>
        )}
        {state.kind === "history" && (
          <>
            {state.items.length === 0 ? (
              <div className="empty">
                <span className="empty-icon">
                  <History size={30} />
                </span>
                <h3>No analyses yet</h3>
                <p>Videos you analyze in this browser will appear here for up to 24 hours.</p>
              </div>
            ) : (
              <>
                <p className="history-intro">
                  Recent videos from this browser, kept for up to 24 hours.
                </p>
                <div className="history-list">
                  {state.items.map((item) => (
                    <div className="history-row" key={item.id}>
                      <button type="button" onClick={() => send({ action: "open", id: item.id })}>
                        <span className="file-icon">
                          {item.source.kind === "url" ? <Link2 /> : <FileVideo />}
                        </span>
                        <span className="file-detail">
                          <strong>{item.source.name}</strong>
                          <span>
                            {item.status === "working" ? (
                              <Clock3 />
                            ) : item.status === "complete" ? (
                              <CheckCircle2 />
                            ) : null}
                            {item.outcome
                              ? outcomes[item.outcome]
                              : item.status === "working"
                                ? "Processing"
                                : "Analysis failed"}
                            {" · "}
                            {new Date(item.createdAt).toLocaleTimeString([], {
                              hour: "numeric",
                              minute: "2-digit",
                            })}
                          </span>
                        </span>
                        <ChevronRight size={15} />
                      </button>
                      <button
                        type="button"
                        onClick={() => send({ action: "delete", id: item.id })}
                        aria-label={"Delete " + item.source.name}
                        className="icon-button remove"
                      >
                        <Trash2 size={17} />
                      </button>
                    </div>
                  ))}
                </div>
              </>
            )}
          </>
        )}
        {state.kind === "delete" && (
          <>
            <p className="confirm-text">
              This will permanently remove <strong>{state.name}</strong>, its transcript and any
              findings from this server.
            </p>
            <div className="confirm-actions">
              <button className="secondary" disabled={busy} onClick={close}>
                Cancel
              </button>
              <button
                className="danger"
                disabled={busy}
                onClick={() => send({ action: "delete", id: state.id })}
              >
                {busy ? "Deleting…" : "Delete analysis"}
              </button>
            </div>
          </>
        )}
        {problem && (
          <p role="alert" className="alert">
            {problem}
          </p>
        )}
      </div>
    </dialog>
  );
}
