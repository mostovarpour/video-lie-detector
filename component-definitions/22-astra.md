# Astra via the ChatGPT plan

Implemented by [astra.rs](../backend/src/astra.rs).

Use only a Verity-authorized session at the public Responses endpoint. Send a text and image request for indexed frame readings, then compare the readings, transcript and optional notes as text. Never send the original video, audio, file name, source URL or report capability. Do not attach tools. Use the [subscription request format](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations) with streaming enabled and storage disabled. Bound the response size, accept only a terminal completed response for the requested model and validate its JSON again with the original component contract. Quota, authorization, refusal and incomplete results are explicit errors.

## Contract

```ts
export const AstraPart = z.discriminatedUnion("type", [
  z.strictObject({ type: z.literal("input_text"), text: z.string().min(1).max(500000) }),
  z.strictObject({
    type: z.literal("input_image"),
    image_url: z.string().startsWith("data:image/jpeg;base64,").max(4000000),
    detail: z.literal("high"),
  }),
]);
export const AstraInput = z.strictObject({
  model: AstraSlug,
  instructions: z.string().min(1).max(20000),
  stream: z.literal(true),
  store: z.literal(false),
  input: z
    .array(z.strictObject({ role: z.literal("user"), content: z.array(AstraPart).min(1).max(26) }))
    .length(1),
  text: z.strictObject({
    format: z.strictObject({
      type: z.literal("json_schema"),
      name: z.enum(["BatchReadings", "InferenceOutput"]),
      strict: z.literal(true),
      schema: z.record(z.string(), z.unknown()),
    }),
  }),
});
export const AstraEvent = z.looseObject({ type: z.string().min(1).max(128) });
export const AstraCompleted = z.looseObject({
  type: z.literal("response.completed"),
  response: z.looseObject({
    model: z.string().min(1).max(256),
    status: z.literal("completed"),
    output: z
      .array(
        z.looseObject({
          type: z.string().min(1),
          content: z
            .array(z.looseObject({ type: z.string(), text: z.string().optional() }))
            .optional(),
        }),
      )
      .min(1),
  }),
});
export const AstraOutput = z.union([BatchReadings, InferenceOutput]);
```
