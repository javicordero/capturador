# Capturador 1.1.2

- **Scrolling captures on HDR monitors (Windows).** Long captures of windows that render in HDR now keep the colors you see on screen, both when you scroll the window and when you stretch a region past its edge. Before, they came out too bright and washed out.
- **Steadier stitching in HDR.** Browsers can change a few almost black pixels between frames when they render in HDR. Those changes no longer stop the capture from growing.

Known limits: if HDR content only appears after you scroll, its brightest areas may lose detail. Scrolling captures are saved as PNG only, without the optional HDR original.
