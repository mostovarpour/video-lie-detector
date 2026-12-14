import { useEffect, useRef, useState } from "react";
import { PlayerInput, PlayerOutput } from "../../contracts/index.ts";
import { resource } from "./client";

export function Player({
  data,
  onTime,
}: {
  data: PlayerInput;
  onTime: (time: PlayerOutput) => void;
}) {
  const { id, seek, durationMs } = PlayerInput.parse(data);
  const media = useRef<HTMLVideoElement>(null);
  const [failed, setFailed] = useState(false);
  const at = seek?.atMs;
  const sequence = seek?.sequence;
  useEffect(() => {
    const el = media.current;
    if (at === undefined || !el) return;
    el.currentTime = at / 1000;
    void el.play().catch(() => {
      /* A browser can require an explicit press on Play. */
    });
    if (window.matchMedia("(max-width: 820px)").matches)
      el.scrollIntoView({
        block: "nearest",
        behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches
          ? "instant"
          : "smooth",
      });
  }, [at, sequence]);
  return (
    <div className="review-player">
      {failed ? (
        <div className="preview-error">
          Video playback is unavailable. The transcript and frame readings are still listed below.
        </div>
      ) : (
        <video
          controls
          playsInline
          preload="metadata"
          ref={media}
          aria-label="Analyzed video"
          src={resource({ kind: "video", id })}
          poster={resource({ kind: "frame", index: 0, id })}
          onError={() => setFailed(true)}
          onTimeUpdate={(event) =>
            onTime(
              PlayerOutput.parse(
                Math.min(
                  durationMs,
                  Math.max(0, Math.round(event.currentTarget.currentTime * 1000)),
                ),
              ),
            )
          }
        />
      )}
    </div>
  );
}
