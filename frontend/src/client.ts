import {
  ClientInput,
  DeleteOutput,
  Failure,
  HttpOutput,
  JobOutput,
  ResourceInput,
  ReviewInput,
  UploadProgress,
  type Submission,
} from "../../contracts/index.ts";

export class ApiError extends Error {
  code: Failure["code"];
  constructor(failure: Failure) {
    super(failure.message);
    this.code = failure.code;
  }
}

function message(input: unknown): ApiError {
  const error = Failure.safeParse(input);
  return new ApiError(
    error.success
      ? error.data
      : {
          code: "unavailable",
          message: "Unable to reach Verity. Check your connection and try again.",
        },
  );
}

function jobResponse(data: unknown) {
  const result = JobOutput.safeParse(data);
  if (!result.success) throw message(data);
  if (result.data.status === "complete") {
    const verified = ReviewInput.safeParse(result.data);
    if (!verified.success)
      throw new Error("Some evidence links were invalid. Please analyze the video again.");
  }
  return result.data;
}

async function request(path: string, method = "GET", signal?: AbortSignal) {
  const response = await fetch("/api/" + path, { method, signal, cache: "no-store" });
  const data: unknown = await response.json().catch(() => null);
  if (!response.ok) throw message(data);
  return data;
}

export async function services(signal: AbortSignal) {
  ClientInput.parse({ action: "status" });
  return HttpOutput.parse(await request("status", "GET", signal));
}

export async function readJob(id: string, signal?: AbortSignal) {
  ClientInput.parse({ action: "poll", id });
  return jobResponse(await request("analyses/" + id, "GET", signal));
}

export async function removeJob(id: string) {
  ClientInput.parse({ action: "delete", id });
  try {
    DeleteOutput.parse(await request("analyses/" + id, "DELETE"));
  } catch (error) {
    if (!(error instanceof ApiError && error.code === "notFound")) throw error;
  }
}

export function resource(resource: ResourceInput) {
  const r = ResourceInput.parse(resource);
  return "/api/analyses/" + r.id + (r.kind === "frame" ? "/frames/" + r.index : "/video");
}

export function submit(
  submission: Submission,
  onProgress: (n: number) => void,
  signal: AbortSignal,
) {
  ClientInput.parse({ action: "submit", submission });
  const { input, file } = submission;
  return new Promise<JobOutput>((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open("POST", "/api/analyses");
    xhr.responseType = "json";
    xhr.timeout = 610_000;
    const abort = () => xhr.abort();
    if (signal.aborted) {
      reject(signal.reason);
      return;
    }
    signal.addEventListener("abort", abort, { once: true });
    xhr.onloadend = () => signal.removeEventListener("abort", abort);
    xhr.onabort = () => reject(new DOMException("Upload cancelled", "AbortError"));
    xhr.onerror = xhr.ontimeout = () => reject(message(null));
    xhr.onload = () => {
      try {
        if (xhr.status !== 202) throw message(xhr.response);
        resolve(jobResponse(xhr.response));
      } catch (error) {
        reject(error);
      }
    };
    xhr.upload.onprogress = ({ lengthComputable, loaded, total }) => {
      if (lengthComputable && total > 0)
        onProgress(UploadProgress.parse(Math.floor((loaded / total) * 100)));
    };
    if (file) {
      const body = new FormData();
      body.append("metadata", JSON.stringify(input));
      body.append("video", file);
      xhr.send(body);
    } else {
      xhr.setRequestHeader("Content-Type", "application/json");
      xhr.send(JSON.stringify(input));
    }
  });
}
