# Capturador 1.1.0

- **Correct colors on HDR monitors (Windows).** Captures of windows that render in HDR no longer come out too bright or washed out. Region, window, monitor and desktop captures now match the screen at any "SDR content brightness" level, and are still saved as regular PNG files.
- **Keep the HDR original (Windows).** A new setting under General, off by default, adds a lossless `.jxr` next to the PNG when the capture has light or color that does not fit in SDR. Saving the capture copies both files. The clipboard and drag and drop still use the PNG.

Known limits: scrolling captures of windows that render in HDR can still look too bright. Combined images are SDR only.
