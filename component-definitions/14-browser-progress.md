# Analysis progress

Implemented by [Progress.tsx](../frontend/src/Progress.tsx).

Show the measured upload percentage followed by the current server stage. Do not manufacture a progress percentage for inference. The user can stop a running job or leave it processing while returning to the source picker. Disconnected and failed requests are recoverable from the same screen.

Show the reason for a failure in the heading. Reconnect to an existing job after a lost connection. For a failed link download, allow resubmission only while the original request is in this tab's memory. Keep the actual link and reference notes out of the progress data and saved history.

Show ChatGPT plan usage during an Astra analysis. Distinguish connection problems from usage limits and link to usage management. An error must never initiate an automatic submission to another model.

## Contract

```ts
export const WorkingJob = JobOutput.options[0];
export const CompleteJob = JobOutput.options[1];
export const FailedJob = JobOutput.options[2];
export const ProgressInput = z.union([
  WorkingJob,
  FailedJob.extend({ canResubmit: z.boolean().optional() }),
  z.strictObject({ status: z.literal("uploading"), percent: UploadProgress, source: Source }),
  z.strictObject({ status: z.literal("loading"), id: JobId }),
  z.strictObject({ status: z.literal("disconnected"), id: JobId, message: z.string() }),
]);
export const ProgressOutput = z.enum(["cancel", "home", "retry", "resubmit"]);
```
