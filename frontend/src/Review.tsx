import { useMemo, useRef, useState } from "react";
import { PrivateLink } from "./PrivateLink";
import {
  AlertTriangle,
  ArrowLeft,
  Check,
  CheckCircle2,
  CircleHelp,
  Clock3,
  Cpu,
  Download,
  FileText,
  Film,
  Info,
  ListChecks,
  MessagesSquare,
  Play,
  ScanLine,
  ShieldQuestion,
  Trash2,
} from "lucide-react";
import {
  ReviewInput,
  ReviewOutput,
  Seek,
  type Comparison,
  type Segment,
} from "../../contracts/index.ts";
import { resource } from "./client";
import { Player } from "./Player";
import { clock, limit, methods, outcomes, speechInfo } from "./format";

const panels = [
  { name: "Findings", icon: ListChecks },
  { name: "Transcript", icon: FileText },
  { name: "Frames", icon: Film },
] as const;
type Tab = (typeof panels)[number]["name"];
type Jump = (time: number) => void;

function Cue({ line, jump, current = false }: { line: Segment; jump: Jump; current?: boolean }) {
  return (
    <button
      className={"cue" + (current ? " playing" : "")}
      onClick={() => jump(line.startMs)}
      aria-current={current ? "time" : undefined}
    >
      <span className="time">
        <Play size={11} fill="currentColor" />
        <span className="visually-hidden">Play from </span>
        {clock(line.startMs)}
      </span>
      <span>{line.text}</span>
    </button>
  );
}

function Pair({ item, job, jump }: { item: Comparison; job: ReviewInput; jump: Jump }) {
  const { transcript, observations, references } = job.report;
  const observation =
    item.target === "frame" ? observations.find((o) => o.index === item.index) : null;
  return (
    <article className={"finding " + item.relation}>
      <div className="finding-label">
        {item.relation === "conflict" ? (
          <>
            <AlertTriangle />
            Possible conflict
          </>
        ) : (
          <>
            <CheckCircle2 />
            Supporting detail
          </>
        )}
      </div>
      <p>{item.reason}</p>
      <div className="cue-list">
        <Cue line={transcript.segments[item.claim]!} jump={jump} />
        {item.target === "statement" && <Cue line={transcript.segments[item.index]!} jump={jump} />}
        {item.target === "reference" && (
          <div className="reference">
            <strong>Your reference</strong>
            {references[item.index]}
          </div>
        )}
        {observation && (
          <button className="frame-cue" onClick={() => jump(observation.atMs)}>
            <img
              loading="lazy"
              src={resource({ id: job.id, kind: "frame", index: item.index })}
              alt=""
            />
            <span>
              <strong>Frame at {clock(observation.atMs)}</strong>
              {observation.detail}
            </span>
          </button>
        )}
      </div>
    </article>
  );
}

export function Review({
  data,
  onAction,
  tailnetOrigin,
}: {
  data: ReviewInput;
  onAction: (action: ReviewOutput) => void;
  tailnetOrigin: string | null;
}) {
  const job = useMemo(() => ReviewInput.parse(data), [data]);
  const { media, transcript, assessment, references, observations } = job.report;
  const [tab, setTab] = useState<Tab>("Findings");
  const [seek, setSeek] = useState<Seek | null>(null);
  const [time, setTime] = useState(0);
  const sequence = useRef(0);
  const jump: Jump = (atMs) => setSeek(Seek.parse({ atMs, sequence: ++sequence.current }));
  const send = (event: ReviewOutput) => onAction(ReviewOutput.parse(event));
  const issues = assessment.comparisons.filter((c) => c.relation === "conflict").length;
  const icon = issues ? (
    <AlertTriangle />
  ) : assessment.outcome === "noConflict" ? (
    <CheckCircle2 />
  ) : (
    <ShieldQuestion />
  );
  const summary = issues
    ? issues +
      (issues === 1 ? " comparison needs review." : " comparisons need review.") +
      " A conflict doesn’t prove a lie."
    : assessment.outcome === "insufficient"
      ? transcript.status === "speech"
        ? "There isn’t enough comparable speech or evidence to check this account."
        : speechInfo[transcript.status]
      : "No clear conflict stood out. This alone can’t confirm the account is true.";
  return (
    <main className="page-width report">
      <div className="report-tools">
        <button className="text-button back" onClick={() => send("home")}>
          <ArrowLeft />
          New analysis
        </button>
        <div>
          {tailnetOrigin && <PrivateLink data={{ id: job.id, tailnetOrigin }} />}
          <button className="secondary" onClick={() => send("export")}>
            <Download size={16} />
            Export report
          </button>
          <button
            className="icon-button remove"
            aria-label="Delete this analysis"
            title="Delete this analysis"
            onClick={() => send("delete")}
          >
            <Trash2 size={18} />
          </button>
        </div>
      </div>
      <h1>Analysis report</h1>
      <p className="report-file">
        {job.source.name} <span>·</span> {clock(media.durationMs)}
        {job.source.kind === "sample" ? " · Fictional sample" : ""}
      </p>
      <div className="report-layout">
        <div className="media-column">
          <Player data={{ id: job.id, durationMs: media.durationMs, seek }} onTime={setTime} />
          <div className="details">
            <h2>Review details</h2>
            <dl>
              <div>
                <dt>
                  <Cpu />
                  Analysis model
                </dt>
                <dd>{job.engine === "astra" ? "GPT-6.3 Astra" : "Local"}</dd>
              </div>
              <div>
                <dt>
                  <ScanLine />
                  Method
                </dt>
                <dd>{methods[assessment.method]}</dd>
              </div>
              <div>
                <dt>
                  <MessagesSquare />
                  Transcript
                </dt>
                <dd>
                  {transcript.segments.length}{" "}
                  {transcript.segments.length === 1 ? "segment" : "segments"}
                </dd>
              </div>
              <div>
                <dt>
                  <Film />
                  Frames sampled
                </dt>
                <dd>{media.frameTimesMs.length}</dd>
              </div>
              <div>
                <dt>
                  <Clock3 />
                  Expires by
                </dt>
                <dd>
                  {new Date(job.expiresAt).toLocaleString([], {
                    month: "short",
                    day: "numeric",
                    hour: "numeric",
                    minute: "2-digit",
                  })}
                </dd>
              </div>
            </dl>
            {references.length > 0 && (
              <details>
                <summary>Your reference notes</summary>
                {references.map((line, i) => (
                  <p key={i}>{line}</p>
                ))}
              </details>
            )}
            {assessment.method === "rules" && (
              <p className="detail-warning">
                Local AI comparison was unavailable. Only repeated wording, negation and number
                changes were checked.
              </p>
            )}
            {assessment.method === "text" && (
              <p className="detail-warning">
                Frame reading was unavailable. These comparisons use text only.
              </p>
            )}
            {assessment.method === "vision" && observations.length < media.frameTimesMs.length && (
              <p className="detail-warning">
                Only {observations.length} sampled frames could be read.
              </p>
            )}
          </div>
        </div>
        <section className="surface results">
          <div className={"summary " + assessment.outcome} aria-live="polite">
            <span>{icon}</span>
            <div>
              <h2>{outcomes[assessment.outcome]}</h2>
              <p>{summary}</p>
            </div>
          </div>
          <div className="tabs" role="group" aria-label="Report view">
            {panels.map(({ name, icon: Icon }) => (
              <button key={name} onClick={() => setTab(name)} aria-pressed={name === tab}>
                <Icon />
                {name}
              </button>
            ))}
          </div>
          {tab === "Findings" && (
            <div className="findings">
              {assessment.comparisons.map((c, index) => (
                <Pair key={index} item={c} job={job} jump={jump} />
              ))}
              {!assessment.comparisons.length && (
                <div className="empty compact-empty">
                  {assessment.outcome === "noConflict" ? (
                    <Check size={26} />
                  ) : (
                    <CircleHelp size={26} />
                  )}
                  <h3>No direct comparisons to show</h3>
                  <p>
                    {transcript.status === "speech"
                      ? "Review the transcript or add reference notes to check a specific detail."
                      : "You can still inspect the sampled frames."}
                  </p>
                  <button
                    className="text-button"
                    onClick={() => setTab(transcript.status === "speech" ? "Transcript" : "Frames")}
                  >
                    {transcript.status === "speech" ? "View transcript" : "View frames"}
                  </button>
                </div>
              )}
              {assessment.questions.length > 0 && (
                <div className="questions">
                  <h3>Questions to verify</h3>
                  {assessment.questions.map((q, i) => (
                    <button
                      className="cue"
                      key={i}
                      onClick={() => jump(transcript.segments[q.claim]!.startMs)}
                    >
                      <span className="time">{clock(transcript.segments[q.claim]!.startMs)}</span>
                      <span>{q.question}</span>
                    </button>
                  ))}
                </div>
              )}
              <p className="small-note">
                <Info />
                {limit}
              </p>
            </div>
          )}
          {tab === "Transcript" && (
            <div className="transcript">
              <p className="small-note">
                <Info />
                {speechInfo[transcript.status]}
              </p>
              {transcript.segments.map((line, index) => (
                <Cue
                  line={line}
                  key={index}
                  jump={jump}
                  current={line.startMs <= time && time < line.endMs}
                />
              ))}
            </div>
          )}
          {tab === "Frames" && (
            <div className="frames">
              <p className="small-note">
                <Info />
                Frames are sampled across the video. Check automatic readings against the footage.
              </p>
              {media.frameTimesMs.map((atMs, index) => (
                <button key={atMs} className="frame-cue" onClick={() => jump(atMs)}>
                  <img
                    src={resource({ id: job.id, kind: "frame", index })}
                    alt={"Frame " + (index + 1)}
                    loading="lazy"
                  />
                  <span>
                    <strong>
                      <Play size={10} fill="currentColor" />
                      {clock(atMs)}
                    </strong>
                    {observations.find((o) => o.index === index)?.detail || "Play this moment"}
                  </span>
                </button>
              ))}
            </div>
          )}
        </section>
      </div>
    </main>
  );
}
