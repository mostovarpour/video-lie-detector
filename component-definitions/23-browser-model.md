# Analysis model picker

Implemented by [ModelPicker.tsx](../frontend/src/ModelPicker.tsx) and [SourcePicker.tsx](../frontend/src/SourcePicker.tsx).

Start in local mode. Let the user explicitly select GPT-6.3 Astra once Verity has permission to use it. Explain the data transfer and link to the user's ChatGPT usage controls. Remember only the selected engine on this browser. Show sign-in and sign-out actions on the host. Other devices see the host connection status. No sign-in triggers the analysis of an existing video.

## Contract

```ts
export const ModelPickerInput = z.strictObject({ engine: Engine });
export const ModelPickerOutput = Engine;
export const LoginResult = z.enum([
  "welcome",
  "connected",
  "denied",
  "failed",
  "mismatch",
  "permission",
  "unavailable",
  "offline",
  "limited",
  "reconnect",
]);
```
