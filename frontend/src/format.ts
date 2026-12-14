import type { Outcome, TranscriptionOutput, AssessmentOutput } from "../../contracts/index.ts";

export function clock(ms: number) {
  const seconds = Math.floor(ms / 1000);
  return [Math.floor(seconds / 60), seconds % 60]
    .map((n) => n.toString().padStart(2, "0"))
    .join(":");
}
export function size(bytes: number) {
  return bytes >= 1_000_000
    ? (bytes / 1_000_000).toFixed(1) + " MB"
    : Math.max(1, Math.round(bytes / 1000)) + " KB";
}
export const outcomes: Record<Outcome, string> = {
  conflict: "Possible contradiction",
  noConflict: "No contradictions found",
  insufficient: "Insufficient evidence",
};
export const methods: Record<AssessmentOutput["method"], string> = {
  vision: "Speech and sampled frames",
  text: "Transcript comparison",
  rules: "Repeated statement checks",
  none: "No spoken claims",
};
export const speechInfo: Record<TranscriptionOutput["status"], string> = {
  speech: "Transcription can mishear names, numbers and words. Check the original audio.",
  noAudio: "This video has no audio track. Use a clip with a speaker you can hear.",
  silent: "No clear speech was detected. Try a clip with clear English audio.",
  unavailable:
    "The speech engine could not transcribe this clip. Check Whisper on the host and try again.",
};
export const limit =
  "A contradiction can be a mistake or a correction. Video alone can’t establish whether someone intended to deceive.";
