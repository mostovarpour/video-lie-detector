# Public video download

Implemented by [download.rs](../backend/src/download.rs).

Resolve HTTP and HTTPS links on their standard ports. Validate every address before connecting. Pin DNS results and recheck redirects, including the final media URLs from a supported watch page. Keep credentials, local services and tailnet addresses out of reach. Stream into a file inside the job directory and enforce the limit even without a Content-Length header.

For a single YouTube or Vimeo video, rebuild the watch URL from its ID and ask yt-dlp for the selected formats and timing metadata. A recording of a previous live stream is valid. Reject ongoing streams and links above the duration or combined byte limit. Honor the latest [availability timestamp for the selected formats](https://github.com/yt-dlp/yt-dlp/blob/master/yt_dlp/downloader/common.py) before requesting any bytes. YouTube uses bounded [HTTP ranges](https://github.com/yt-dlp/yt-dlp/wiki/FAQ) of 8 MiB or less. Verify the start, end, total and received length of every part. A transient interruption can resume at the last byte written.

The output describes the resource the media component can open. The submitted URL and its query string are absent from the report. An error aborts the job and discards partial downloads.

## Contract

```ts
export const DownloadInput = z.strictObject({ url: PublicLink });
export const HostedStream = z.looseObject({
  url: z.string().min(1).max(32768),
  available_at: z.int().nonnegative().nullish(),
  filesize: z.int().positive().nullish(),
});
export const HostedSelection = z.looseObject({
  duration: z.number().nonnegative().nullish(),
  live_status: z.string().max(64).nullish(),
  url: HostedStream.shape.url.optional(),
  available_at: HostedStream.shape.available_at,
  filesize: HostedStream.shape.filesize,
  requested_formats: z.array(HostedStream).min(1).max(2).nullish(),
});
export const DownloadOutput = z.strictObject({ bytes: Bytes });
```
