import { useEffect, useRef, useState, type DragEvent, type FormEvent } from "react";
import {
  AlertCircle,
  ArrowRight,
  Check,
  Clipboard,
  FileText,
  FileVideo,
  Link2,
  LockKeyhole,
  Play,
  Plus,
  ScanLine,
  Upload,
  X,
} from "lucide-react";
import {
  ClipSeconds,
  PickerInput,
  PickerOutput,
  PreviewInput,
  PreviewOutput,
  PublicLink,
  VideoFile,
} from "../../contracts/index.ts";
import { VideoArt, Waveform } from "./Art";
import { ModelPicker, preferredEngine } from "./ModelPicker";
import { clock, size } from "./format";

interface Props {
  data: PickerInput;
  onSubmit: (submission: PickerOutput) => void;
  clearError: () => void;
}

type Selection = PreviewInput | null;

function Preview({
  selection,
  ready,
}: {
  selection: PreviewInput;
  ready: (result: PreviewOutput) => void;
}) {
  const selected = PreviewInput.parse(selection);
  const file = selected.kind === "sample" ? null : selected.file;
  const [src, setSrc] = useState(file ? "" : "/sample/warehouse.mp4");
  const [unsupported, setUnsupported] = useState(false);
  useEffect(() => {
    const url = file ? URL.createObjectURL(file) : "/sample/warehouse.mp4";
    setSrc(url);
    setUnsupported(false);
    return () => {
      if (file) URL.revokeObjectURL(url);
    };
  }, [file]);
  if (unsupported)
    return (
      <div className="preview-error">
        <FileVideo size={40} />
        <strong>Preview unavailable</strong>
        <span>You can still analyze this file. Verity will prepare a playable copy.</span>
      </div>
    );
  return src ? (
    <video
      src={src}
      key={src}
      controls
      playsInline
      autoPlay={!file}
      preload="metadata"
      aria-label="Selected video preview"
      onLoadedMetadata={(event) => {
        const seconds = event.currentTarget.duration;
        if (Number.isFinite(seconds) && seconds >= 0)
          ready(
            PreviewOutput.parse({
              status: ClipSeconds.safeParse(seconds).success ? "ready" : "tooLong",
              seconds,
            }),
          );
      }}
      onError={() => {
        setUnsupported(true);
        ready(PreviewOutput.parse({ status: "unsupported" }));
      }}
    />
  ) : null;
}

function Sample({ choose }: { choose: () => void }) {
  return (
    <button type="button" className="sample" onClick={choose}>
      <img src="/sample/portrait.jpg" width="1000" height="1000" alt="" fetchPriority="high" />
      <span className="photo-shade" />
      <span aria-hidden="true" className="frame-marks">
        <i />
        <i />
        <i />
        <i />
      </span>
      <span className="sample-bottom">
        <Waveform />
        <span className="sample-label">
          <span className="play">
            <Play size={17} fill="currentColor" strokeWidth={1.5} />
          </span>
          <span>Try a sample video</span>
          <span className="duration">00:23</span>
        </span>
      </span>
    </button>
  );
}

const supported = /\.(mp4|mov|webm|mkv|avi|m4v|3gp)$/i;
export function SourcePicker({ data, onSubmit, clearError }: Props) {
  const [engine, setEngine] = useState(preferredEngine);
  const { services, error } = PickerInput.parse(data);
  const [mode, setMode] = useState<"upload" | "url">("upload");
  const [selection, setSelection] = useState<Selection>(null);
  const [preview, setPreview] = useState<PreviewOutput>();
  const [url, setUrl] = useState("");
  const [notes, setNotes] = useState("");
  const [notesOpen, setNotesOpen] = useState(false);
  const [problem, setProblem] = useState("");
  const [drag, setDrag] = useState(false);
  const [fileKey, setFileKey] = useState(0);
  const picker = useRef<HTMLInputElement>(null);
  const link = useRef<HTMLInputElement>(null);
  const notesBox = useRef<HTMLTextAreaElement>(null);
  const depth = useRef(0);
  const active = mode === "upload" ? selection : null;
  const selectedFile = active?.kind === "upload" ? active.file : null;
  const hasInput = !!active || (mode === "url" && url.trim().length > 0);
  const sample = active?.kind === "sample";
  const chosenName = sample ? "The Friday pickup" : selectedFile?.name;
  const durationError = active && preview?.status === "tooLong";
  const warning = durationError ? "Choose a clip no longer than 60 minutes." : problem || error;
  const forgetError = () => {
    setProblem("");
    clearError();
  };
  const select = (value: Selection) => {
    forgetError();
    setMode("upload");
    setSelection(value);
    setPreview(undefined);
    setFileKey((k) => k + 1);
    setNotes("");
    setNotesOpen(false);
  };
  function fileChosen(files: FileList | null) {
    if (!files?.length) return;
    const file = files[0]!;
    if (files.length > 1) {
      setProblem("Choose just one video at a time.");
      return;
    }
    if (!supported.test(file.name) && !file.type.startsWith("video/")) {
      setProblem("Choose an MP4, MOV, WebM, MKV or AVI video.");
      return;
    }
    const parsed = VideoFile.safeParse(file);
    if (!parsed.success) {
      setProblem(
        file.size
          ? "Choose a video no larger than 500 MB."
          : "This file is empty. Choose a different video.",
      );
      return;
    }
    if (file.name.length > 180) {
      setProblem("Shorten the file name to 180 characters or fewer.");
      return;
    }
    select({ kind: "upload", file });
  }
  const acceptDrop = (e: DragEvent) => {
    e.preventDefault();
    depth.current = 0;
    setDrag(false);
    fileChosen(e.dataTransfer.files);
  };
  function changeMode(next: "url" | "upload") {
    if (mode === next) return;
    forgetError();
    setMode(next);
    setNotesOpen(false);
    setNotes("");
    if (next === "url") requestAnimationFrame(() => link.current?.focus());
  }
  async function paste() {
    try {
      setUrl((await navigator.clipboard.readText()).trim());
      forgetError();
    } catch {
      setProblem("Paste the link directly into the video URL field.");
    }
    link.current?.focus();
  }

  function analyze(e: FormEvent) {
    e.preventDefault();
    e.currentTarget.parentElement?.querySelector("video")?.pause();
    forgetError();
    const context = notes.trim();
    const provider = engine === "astra" ? { engine } : {};
    if (context.split(/\r?\n/).filter((v) => v.trim()).length > 30) {
      setProblem("Use at most 30 lines of reference notes.");
      setNotesOpen(true);
      notesBox.current?.focus();
      return;
    }
    if (mode === "url") {
      const result = PublicLink.safeParse(url.trim());
      if (!result.success) {
        setProblem(
          /^https?:\/\//i.test(url.trim())
            ? "Use a public HTTP or HTTPS link with a valid domain."
            : "Enter a valid video URL beginning with https:// or http://.",
        );
        link.current?.focus();
        return;
      }
      onSubmit(
        PickerOutput.parse({
          input: { kind: "url", url: result.data, notes: context, ...provider },
        }),
      );
    } else if (sample) {
      onSubmit(PickerOutput.parse({ input: { kind: "sample", notes: context, ...provider } }));
    } else if (selectedFile) {
      if (!durationError)
        onSubmit(
          PickerOutput.parse({
            input: {
              kind: "upload",
              ...provider,
              bytes: selectedFile.size,
              name: selectedFile.name,
              notes: context,
            },
            file: selectedFile,
          }),
        );
    } else {
      picker.current?.click();
    }
  }

  return (
    <main className="home page-width">
      <div className="intro">
        <h1>Video lie detector</h1>
        <p>Check spoken claims against the footage and spot contradictions.</p>
      </div>
      <section className="intake-card surface" aria-label="Video analyzer">
        <form className="picker" onSubmit={analyze} noValidate>
          <div className="switcher" role="group" aria-label="Video source">
            <button
              type="button"
              aria-pressed={mode === "upload"}
              onClick={() => changeMode("upload")}
            >
              <Upload />
              Upload file
            </button>
            <button type="button" aria-pressed={mode === "url"} onClick={() => changeMode("url")}>
              <Link2 />
              Video URL
            </button>
          </div>
          <input
            ref={picker}
            type="file"
            hidden
            aria-label="Video file"
            accept="video/*,.mp4,.mov,.m4v,.webm,.mkv,.avi,.3gp"
            onChange={(event) => {
              fileChosen(event.target.files);
              event.target.value = "";
            }}
          />
          {mode === "upload" && !active && (
            <button
              type="button"
              className={"dropzone" + (drag ? " dragging" : "")}
              onClick={() => picker.current?.click()}
              onDragEnter={(e) => {
                e.preventDefault();
                depth.current++;
                setDrag(true);
              }}
              onDragLeave={() => {
                depth.current--;
                if (depth.current <= 0) setDrag(false);
              }}
              onDragOver={(event) => {
                event.preventDefault();
                event.dataTransfer.dropEffect = "copy";
              }}
              onDrop={acceptDrop}
            >
              <VideoArt />
              <strong>{drag ? "Drop to select your video" : "Drag and drop your video"}</strong>
              <span className="browse">
                or <span>browse files</span>
              </span>
              <span className="formats">
                MP4, MOV, WebM, MKV, AVI <i /> 500 MB <i /> 60 min
              </span>
            </button>
          )}
          {mode === "url" && (
            <div className={"link-panel" + (hasInput ? " compact" : "")}>
              {!hasInput && <VideoArt link />}
              <label htmlFor="video-url">Paste a video link</label>
              <div className="link-field">
                <Link2 size={18} />
                <input
                  type="url"
                  id="video-url"
                  placeholder="https://…"
                  maxLength={4096}
                  ref={link}
                  value={url}
                  autoCorrect="off"
                  autoCapitalize="off"
                  spellCheck="false"
                  onChange={(e) => {
                    setUrl(e.target.value);
                    forgetError();
                  }}
                />
                {url ? (
                  <button
                    type="button"
                    aria-label="Clear URL"
                    onClick={() => {
                      setUrl("");
                      forgetError();
                      link.current?.focus();
                    }}
                  >
                    <X />
                  </button>
                ) : (
                  <button type="button" aria-label="Paste from clipboard" onClick={paste}>
                    <Clipboard />
                  </button>
                )}
              </div>
              <p>
                {services?.hostedLinks
                  ? "Direct video files and public YouTube links"
                  : "Use a direct link to a public video file"}
                <br />
                Up to 500 MB · 60 minutes
              </p>
            </div>
          )}
          {active && (
            <div className="file-choice" onDragOver={(e) => e.preventDefault()} onDrop={acceptDrop}>
              <div className="chosen-file">
                <span className="file-icon">
                  <FileVideo size={26} />
                </span>
                <div>
                  <strong title={chosenName}>{chosenName}</strong>
                  <span>
                    {sample ? "Fictional sample" : size(selectedFile!.size)}
                    {preview && "seconds" in preview ? " · " + clock(preview.seconds * 1000) : ""}
                  </span>
                </div>
                <button
                  type="button"
                  aria-label="Remove video"
                  className="icon-button"
                  onClick={() => select(null)}
                >
                  <X size={19} />
                </button>
              </div>
              {sample ? (
                <p>
                  A driver describes a Friday delivery. Compare the interview with the warehouse log
                  shown in the clip.
                </p>
              ) : (
                <span className="selected-note">
                  <Check size={16} />
                  Video selected
                </span>
              )}
            </div>
          )}
          {hasInput && (
            <div className="notes">
              <button
                type="button"
                aria-expanded={notesOpen}
                className="text-button"
                onClick={() => {
                  setNotesOpen(!notesOpen);
                  if (!notesOpen) requestAnimationFrame(() => notesBox.current?.focus());
                }}
              >
                {notesOpen ? <X /> : notes ? <FileText /> : <Plus />}
                {notesOpen
                  ? "Hide reference notes"
                  : notes
                    ? "Edit reference notes"
                    : "Add reference notes"}
                {!notes && !notesOpen && <span>Optional</span>}
              </button>
              {notesOpen && (
                <textarea
                  aria-label="Reference notes"
                  ref={notesBox}
                  maxLength={3000}
                  value={notes}
                  onChange={(e) => {
                    setNotes(e.target.value);
                    forgetError();
                  }}
                  placeholder="Add facts to compare with the video, one per line."
                />
              )}
            </div>
          )}
          <ModelPicker
            data={{ engine }}
            onChange={(next) => {
              setEngine(next);
              forgetError();
            }}
          />
          {warning && (
            <p className="alert" role="alert">
              <AlertCircle />
              {warning}
            </p>
          )}
          <button className="primary analyze" type="submit" disabled={!!durationError}>
            <ScanLine size={21} />
            Analyze video
            <ArrowRight className="submit-arrow" size={18} />
          </button>
        </form>
        <div className={"media-window" + (active ? " preview" : "")}>
          {active ? (
            <Preview key={fileKey} selection={active} ready={setPreview} />
          ) : (
            <Sample
              choose={() => {
                setNotes("");
                setNotesOpen(false);
                select({ kind: "sample" });
              }}
            />
          )}
        </div>
      </section>
      <aside className="privacy">
        <LockKeyhole size={15} />
        <span>
          {engine === "astra"
            ? "Astra receives sampled frames, transcript and notes. Video and audio files stay on this server."
            : "Processed privately on this server. Videos are deleted within 24 hours."}
        </span>
      </aside>
      {services && (!services.media || !services.speech) && (
        <p className="alert availability" role="status">
          <AlertCircle />
          {!services.media
            ? "FFmpeg is unavailable on the host."
            : "Speech recognition is unavailable. Check the Whisper installation on the host."}
        </p>
      )}
    </main>
  );
}
