import { ExportInput, ExportOutput } from "../../contracts/index.ts";
import { clock, limit, methods, outcomes, speechInfo } from "./format.ts";

export function textReport(input: ExportInput) {
  const job = ExportInput.parse(input);
  const { transcript, observations, assessment, references, media } = job.report;
  const date = new Date(job.createdAt).toISOString();
  const quote = (index: number) => {
    const line = transcript.segments[index]!;
    return clock(line.startMs) + "   " + line.text;
  };
  const content = [
    "Verity  /  Video analysis",
    job.source.name + "  ·  " + clock(media.durationMs) + "  ·  " + date,
    "",
    outcomes[assessment.outcome],
    limit,
    "Analysis model — " + (job.engine === "astra" ? "GPT-6.3 Astra" : "Local"),
    "Review method — " + methods[assessment.method],
    speechInfo[transcript.status],
    "Sampled frames — " + media.frameTimesMs.map(clock).join(", "),
    "",
    "FINDINGS",
    ...assessment.comparisons.flatMap((c) => [
      "",
      (c.relation === "conflict" ? "Possible conflict" : "Possible match") + " — " + c.reason,
      quote(c.claim),
      c.target === "statement"
        ? quote(c.index)
        : c.target === "frame"
          ? "Frame at " +
            clock(media.frameTimesMs[c.index]!) +
            "   " +
            observations.find((o) => o.index === c.index)!.detail
          : "User reference   " + references[c.index],
    ]),
    ...(!assessment.comparisons.length ? ["No specific comparisons to show."] : []),
    ...(assessment.questions.length
      ? [
          "",
          "QUESTIONS TO CHECK",
          ...assessment.questions.map((q) => quote(q.claim) + "\n" + q.question),
        ]
      : []),
    ...(references.length ? ["", "USER REFERENCES", ...references] : []),
    ...(observations.length
      ? [
          "",
          "AUTOMATIC FRAME READINGS",
          ...observations.map((o) => clock(o.atMs) + "   " + (o.detail || "No clear detail")),
        ]
      : []),
    "",
    "AUTOMATIC TRANSCRIPT",
    ...transcript.segments.map((_, index) => quote(index)),
  ].join("\n");
  return ExportOutput.parse({ name: "verity-" + date.slice(0, 10) + ".txt", content });
}

export function downloadReport(input: ExportInput) {
  const report = textReport(input);
  const url = URL.createObjectURL(new Blob([report.content], { type: "text/plain;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = report.name;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
