import { useCallback, useEffect, useRef, useState } from "react";
import { CircleHelp, History } from "lucide-react";
import type {
  DialogInput,
  DialogOutput,
  HistoryInput,
  HttpOutput,
  JobOutput,
  ProgressInput,
  ProgressOutput,
  ReviewOutput,
  Submission,
} from "../../contracts/index.ts";
import { ApiError, readJob, removeJob, services, submit } from "./client";
import { Dialogs } from "./Dialogs";
import { downloadReport } from "./export";
import { readHistory, remember, routeId, saveHistory, setRoute } from "./history";
import { Progress } from "./Progress";
import { Review } from "./Review";
import { SourcePicker } from "./SourcePicker";

type View = JobOutput | ProgressInput | null;
const initialView = (): View => (routeId() ? { status: "loading", id: routeId() } : null);
const errorText = (error: unknown) =>
  error instanceof ApiError
    ? error.message
    : "Couldn’t connect to the server. Check your connection and try again.";

export function App() {
  const [view, setView] = useState<View>(initialView);
  const [health, setHealth] = useState<HttpOutput | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [items, setItems] = useState<HistoryInput>(readHistory);
  const [modal, setModal] = useState<DialogInput | null>(null);
  const [removing, setRemoving] = useState(false);
  const [modalError, setModalError] = useState("");
  const [fromHistory, setFromHistory] = useState(false);
  const upload = useRef<AbortController | null>(null);
  // Only the active tab can retry a link. Never persist a URL or notes in history.
  const [pendingLink, setPendingLink] = useState<{ id: string; submission: Submission } | null>(
    null,
  );
  const pollId = view && (view.status === "loading" || view.status === "working") ? view.id : "";
  const activeId = view && "id" in view ? view.id : "";

  const record = useCallback((job: JobOutput) => {
    if (job.status === "complete") setPendingLink(null);
    setItems((list) => remember(list, job));
    setView(job);
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    services(controller.signal)
      .then(setHealth)
      .catch(() => {});
    const onBack = () => {
      upload.current?.abort();
      setPendingLink(null);
      setModal(null);
      setView(initialView());
      setError(null);
    };
    window.addEventListener("popstate", onBack);
    return () => {
      controller.abort();
      upload.current?.abort();
      window.removeEventListener("popstate", onBack);
    };
  }, []);
  useEffect(() => {
    saveHistory(items);
  }, [items]);
  useEffect(() => {
    if (!pollId) return;
    const controller = new AbortController();
    let timer = 0;
    let failures = 0;
    async function refresh() {
      try {
        const job = await readJob(pollId, controller.signal);
        if (controller.signal.aborted) return;
        record(job);
        failures = 0;
        if (job.status === "working") timer = window.setTimeout(refresh, 1000);
      } catch (reason) {
        if (controller.signal.aborted) return;
        if (reason instanceof ApiError && reason.code === "notFound") {
          setItems((list) => list.filter((i) => i.id !== pollId));
        } else if (++failures < 3) {
          timer = window.setTimeout(refresh, 1800 * failures);
          return;
        }
        setView({ status: "disconnected", id: pollId, message: errorText(reason) });
      }
    }
    void refresh();
    return () => {
      controller.abort();
      window.clearTimeout(timer);
    };
  }, [pollId, record]);

  function go(id = "", replace = false) {
    upload.current?.abort();
    setPendingLink((pending) => (pending?.id === id ? pending : null));
    setRoute(id, replace);
    setView(initialView());
    setError(null);
    setModal(null);
    setModalError("");
    window.scrollTo(0, 0);
  }

  async function submitVideo(submission: Submission, replaceFailed = false) {
    const { input } = submission;
    setError(null);
    const source = {
      kind: input.kind,
      name:
        input.kind === "upload"
          ? input.name
          : input.kind === "sample"
            ? "The Friday pickup"
            : new URL(input.url).hostname.slice(0, 160),
    };
    const controller = new AbortController();
    upload.current = controller;
    const progress = (percent: number) => {
      if (!controller.signal.aborted) setView({ status: "uploading", percent, source });
    };
    progress(0);
    window.scrollTo(0, 0);
    try {
      const job = await submit(submission, progress, controller.signal);
      if (controller.signal.aborted) return;
      setPendingLink(input.kind === "url" ? { id: job.id, submission } : null);
      if (replaceFailed) setItems((list) => list.filter((item) => item.id !== activeId));
      setRoute(job.id, replaceFailed);
      record(job);
    } catch (reason) {
      if (!controller.signal.aborted) {
        if (replaceFailed && view?.status === "failed") {
          setView({
            ...view,
            error: {
              code: reason instanceof ApiError ? reason.code : "unavailable",
              message: errorText(reason),
            },
          });
        } else {
          setView(null);
          setError(errorText(reason));
        }
      }
    } finally {
      if (upload.current === controller) upload.current = null;
    }
  }

  async function progressAction(action: ProgressOutput) {
    if (action === "resubmit") {
      if (view?.status === "failed" && pendingLink?.id === view.id) {
        await submitVideo(pendingLink.submission, true);
      }
      return;
    }
    if (action === "retry") {
      go(activeId, true);
      return;
    }
    if (action === "cancel" && activeId) {
      try {
        await removeJob(activeId);
        setItems((list) => list.filter((i) => i.id !== activeId));
      } catch (reason) {
        setView({ status: "disconnected", id: activeId, message: errorText(reason) });
        return;
      }
    }
    go("", action === "cancel");
  }

  function reviewAction(action: ReviewOutput) {
    if (view?.status !== "complete") return;
    if (action === "export") downloadReport(view);
    if (action === "home") go();
    if (action === "delete") {
      setFromHistory(false);
      setModal({ kind: "delete", id: view.id, name: view.source.name });
    }
  }

  function showHistory() {
    const current = items.filter((item) => item.expiresAt > Date.now());
    setItems(current);
    setModal({ kind: "history", items: current });
  }
  const historyOpen = modal?.kind === "history";
  useEffect(() => {
    if (!historyOpen) return;
    const controller = new AbortController();
    async function sync() {
      const next = await Promise.all(
        items.map(async (item) => {
          try {
            return await readJob(item.id, controller.signal);
          } catch (error) {
            return error instanceof ApiError && error.code === "notFound" ? item.id : null;
          }
        }),
      );
      if (controller.signal.aborted) return;
      setItems((current) =>
        next.reduce<HistoryInput>((list, result) => {
          if (result === null) return list;
          if (typeof result === "string") return list.filter((item) => item.id !== result);
          return remember(list, result);
        }, current),
      );
    }
    void sync();
    return () => controller.abort();
  }, [historyOpen]);

  async function dialogAction(event: DialogOutput) {
    setModalError("");
    if (event.action === "close") {
      if (modal?.kind === "delete" && fromHistory) showHistory();
      else setModal(null);
      return;
    }
    if (event.action === "open") {
      go(event.id);
      return;
    }
    if (modal?.kind === "history") {
      const selected = items.find((i) => i.id === event.id);
      if (selected) {
        setFromHistory(true);
        setModal({ kind: "delete", id: selected.id, name: selected.source.name });
      }
    } else if (modal?.kind === "delete") {
      setRemoving(true);
      try {
        await removeJob(event.id);
        const rest = items.filter((i) => i.id !== event.id);
        setItems(rest);
        if (activeId === event.id) go("", true);
        setModal(fromHistory ? { kind: "history", items: rest } : null);
      } catch (reason) {
        setModalError(errorText(reason));
      } finally {
        setRemoving(false);
      }
    }
  }

  return (
    <>
      <header className="site-header">
        <div className="header-inner">
          <a
            href="/"
            className="brand"
            aria-label="Verity home"
            onClick={(e) => {
              if (!e.metaKey && !e.ctrlKey) {
                e.preventDefault();
                go();
              }
            }}
          >
            <img src="/verity.svg" width={39} height={39} alt="" />
            Verity
          </a>
          <nav aria-label="Main">
            <button
              type="button"
              className="help-button"
              onClick={() => setModal({ kind: "help" })}
            >
              <CircleHelp />
              How it works
            </button>
            <button type="button" className="history-button" onClick={showHistory}>
              <History />
              History
            </button>
          </nav>
        </div>
      </header>
      {(!view || view.status === "uploading") && (
        <div hidden={!!view}>
          <SourcePicker
            data={{ services: health, error }}
            clearError={() => setError(null)}
            onSubmit={submitVideo}
          />
        </div>
      )}
      {view &&
        (view.status === "complete" ? (
          <Review
            key={view.id}
            data={view}
            tailnetOrigin={health?.tailnetOrigin ?? null}
            onAction={reviewAction}
          />
        ) : (
          <Progress
            data={
              view.status === "failed"
                ? { ...view, canResubmit: pendingLink?.id === view.id }
                : view
            }
            onAction={progressAction}
          />
        ))}
      {modal && (
        <Dialogs
          data={modal.kind === "history" ? { ...modal, items } : modal}
          busy={removing}
          problem={modalError}
          onAction={dialogAction}
        />
      )}
    </>
  );
}
