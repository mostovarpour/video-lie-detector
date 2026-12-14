import {
  HistoryInput,
  HistoryItem,
  ShellInput,
  ShellOutput,
  type JobOutput,
} from "../../contracts/index.ts";

const key = "verity.recent.v1";
export function readHistory(): HistoryInput {
  try {
    const items = HistoryInput.parse(JSON.parse(localStorage.getItem(key) ?? "[]"));
    return items.filter((item) => item.expiresAt > Date.now());
  } catch {
    return [];
  }
}
export function saveHistory(items: HistoryInput) {
  const safe = HistoryInput.parse(items);
  try {
    if (safe.length) localStorage.setItem(key, JSON.stringify(safe));
    else localStorage.removeItem(key);
  } catch {
    /* The tab can still keep an in-memory history. */
  }
}
export function remember(items: HistoryInput, job: JobOutput) {
  const { id, createdAt, expiresAt, source, status } = job;
  const item = HistoryItem.parse({
    id,
    createdAt,
    expiresAt,
    source,
    ...(job.engine && { engine: job.engine }),
    status,
    ...(job.status === "complete" && { outcome: job.report.assessment.outcome }),
  });
  return HistoryInput.parse(
    [item, ...items.filter((i) => i.id !== id && i.expiresAt > Date.now())]
      .sort((a, b) => b.createdAt - a.createdAt)
      .slice(0, 16),
  );
}
export function routeId() {
  const route = ShellOutput.safeParse(window.location.hash);
  if (!route.success) return "";
  const id = ShellInput.safeParse(route.data.slice("#analysis/".length));
  return id.success ? id.data : "";
}
export function setRoute(id: string, replace = false) {
  const hash = ShellOutput.parse(ShellInput.parse(id) ? "#analysis/" + id : "");
  if (location.hash === hash) return;
  if (replace) history.replaceState(null, "", location.pathname + hash);
  else history.pushState(null, "", location.pathname + hash);
}
