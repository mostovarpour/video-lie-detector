# The Friday pickup

[Watch the sample](../frontend/public/sample/warehouse.mp4) · [View the portrait](../frontend/public/sample/portrait.jpg)

This is a fictional interview created for Verity. The MP4 combines a still portrait, a waveform, locally synthesized narration using Kokoro's `am_michael` voice and a warehouse log. It is about 23 seconds long. The speaker and the record were invented for this example.

Select **Try a sample video** and then **Analyze video**. The driver describes one stop and gives two different arrival times, nine and eleven. Select either quote to hear it in context. The log near 00:08 lists 11:00 AM and six boxes. The spoken count agrees with the log. With a local vision model running, check the frame reading against that image. Automatic readings and segment times can vary.

The example exercises a real analysis of the video file. The report contains no prewritten findings. The conflicting times illustrate why a discrepancy merits review even when its cause is unknown.

## Narration

> On Friday, I made just one stop at the warehouse. I arrived at the warehouse at nine in the morning. There were six boxes waiting for me by the loading dock. I checked the label on each one before loading the van. Traffic was terrible on Friday. I arrived at the warehouse at eleven in the morning. I still finished my route just before lunch.

## Portrait generation

The portrait was created with the built-in imagegen tool and encoded as `frontend/public/sample/portrait.jpg`. The final sample is `frontend/public/sample/warehouse.mp4`. Both are bundled with the app. Image generation and voice synthesis are unnecessary at runtime.

The original image prompt follows verbatim.

```text
Use case: photorealistic-natural
Asset type: editorial still for a fictional sample interview in a video review app.
A beautiful, candid documentary film still of one fictional man in his early 30s recording an interview in a dark modern podcast studio. He has thick slightly wavy tousled dark brown hair, olive skin, subtle short groomed beard stubble, and expressive brown eyes. He wears a dark charcoal crewneck tee beneath a midnight navy overshirt. He is speaking thoughtfully mid-sentence with lips slightly parted, looking slightly to the LEFT toward the unseen interviewer. A studio broadcast microphone on a black boom arm enters from the lower left, just below his mouth, not covering his face. No headphones.
Near-square composition, medium-close portrait from mid-chest up, head centered horizontally, the top of his hair fully visible at 9% from the top, eyes approximately 39% down the image, shoulders filling the bottom. Luminous warm natural soft key light on his face from the left, gentle blue edge light on the right side of his hair. Very shallow depth of field, creamy bokeh. Out-of-focus rich deep midnight blue and teal acoustic wall, a slim vertical warm practical amber lamp glowing in the far left background. Rich tonal depth, tactile natural skin texture, fine film grain, high-end documentary photography, 50mm lens. Believable and understated, not posed. No text, no graphic overlays, no frames, absolutely no logos or watermarks.
```
