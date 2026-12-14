import { AlertCircle, ArrowLeft, Check, LoaderCircle } from "lucide-react";
import { ProgressInput, ProgressOutput, type Failure, type Stage } from "../../contracts/index.ts";
import { Waveform } from "./Art";
import { ManageUsage } from "./ModelPicker";

const tasks: Record<Stage, string> = {
  queued: "Waiting to start",
  fetching: "Downloading video",
  preparing: "Preparing video",
  transcribing: "Transcribing speech",
  watching: "Reviewing video frames",
  comparing: "Comparing claims",
};
const failureTitles: Record<Failure["code"], string> = {
  download: "Video download failed",
  tooLong: "Video exceeds 60 minutes",
  tooLarge: "Video exceeds 500 MB",
  timeout: "Analysis timed out",
  unsupported: "Video unavailable or unsupported",
  unavailable: "Service unavailable",
  invalid: "Check the video source",
  busy: "Analysis queue is full",
  forbidden: "Access denied",
  notFound: "Analysis unavailable",
  internal: "Analysis interrupted",
  chatgpt: "Check the ChatGPT connection",
  planLimit: "ChatGPT usage limit reached",
};
export function Progress({
  data,
  onAction,
}: {
  data: ProgressInput;
  onAction: (action: ProgressOutput) => void;
}) {
  const job = ProgressInput.parse(data);
  const send = (event: ProgressOutput) => onAction(ProgressOutput.parse(event));
  if (job.status === "failed" || job.status === "disconnected") {
    const canResubmit =
      job.status === "failed" &&
      job.canResubmit &&
      ["download", "timeout", "internal", "busy", "unavailable"].includes(job.error.code);
    return (
      <main className="page-width">
        <section className="surface progress failure" role="alert">
          <span className="empty-icon">
            <AlertCircle size={28} />
          </span>
          <h1>
            {job.status === "failed" ? failureTitles[job.error.code] : "Analysis unavailable"}
          </h1>
          <p>{job.status === "failed" ? job.error.message : job.message}</p>
          {job.status === "failed" && job.engine === "astra" && <ManageUsage />}
          <div className="row-actions">
            <button className="secondary" onClick={() => send("home")}>
              <ArrowLeft size={17} />
              New analysis
            </button>
            {(job.status === "disconnected" || canResubmit) && (
              <button className="primary" onClick={() => send(canResubmit ? "resubmit" : "retry")}>
                Try again
              </button>
            )}
          </div>
        </section>
      </main>
    );
  }
  const current = job.status === "working" ? job.stage : "queued";
  const stages: Stage[] = ["preparing", "transcribing", "watching", "comparing"];
  if (job.status === "working" && job.source.kind === "url") stages.unshift("fetching");
  const step = stages.indexOf(current);
  return (
    <main className="page-width">
      <section className="surface progress">
        <Waveform active />
        <div aria-live="polite">
          <h1>
            {job.status === "uploading"
              ? job.source.kind === "upload"
                ? "Uploading video"
                : "Starting analysis"
              : job.status === "loading"
                ? "Opening analysis"
                : "Analyzing video"}
          </h1>
          {job.status !== "loading" && <p className="source-title">{job.source.name}</p>}
          {job.status === "working" && job.engine === "astra" && (
            <p className="source-title">GPT-6.3 Astra · Using ChatGPT plan</p>
          )}
          {job.status === "uploading" && job.source.kind === "upload" && (
            <progress aria-label="Video upload" value={job.percent} max="100" />
          )}
          {job.status === "working" && (
            <ol className="stage-list">
              {stages.map((stage, index) => (
                <li
                  key={stage}
                  aria-current={current === stage ? "step" : undefined}
                  className={index < step ? "done" : index === step ? "active" : ""}
                >
                  {index < step ? (
                    <Check />
                  ) : index === step ? (
                    <LoaderCircle className="spin" />
                  ) : (
                    <i />
                  )}
                  {tasks[stage]}
                </li>
              ))}
            </ol>
          )}
        </div>
        {job.status === "working" && (
          <p className="progress-caption">
            {current === "queued" ? "Your video is in the queue. " : ""}You can return to this
            analysis from History.
          </p>
        )}
        <div className="row-actions">
          {job.status !== "loading" && (
            <button className="secondary" onClick={() => send("cancel")}>
              Cancel analysis
            </button>
          )}
          {job.status !== "uploading" && (
            <button className="primary" onClick={() => send("home")}>
              <ArrowLeft size={17} />
              Back to home
            </button>
          )}
        </div>
      </section>
    </main>
  );
}
