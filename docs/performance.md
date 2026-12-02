# Performance

Measured on Windows 11 Pro 25H2, Radeon RX 7900 XT plus the processor's integrated GPU, 2560×1440 at
150 %, with the release profile of the workspace (`lto = "thin"`, `codegen-units = 1`, `opt-level = 3`).
Numbers on other hardware will differ.

## Reproducing

Snapix logs its own timings in `snapix.log` (`SNAPIX_LOG=info`, the default):

- `capture: … (T1 … after the request)`: request → every monitor's frame in memory;
- `overlay shown: T2 … after the request`: request → overlay on screen;
- `clipboard copy … in …`; `GPU ready in …`; the process memory once the GPU is ready.

`cargo test --release -p snapix-core --test redact -- patch_timing --nocapture` asserts the redaction patch
time.

## Results

| Measure | Result | Source |
| --- | --- | --- |
| Request → frame in memory (T1), DDA, one 1440p monitor | 10–16 ms | log |
| Request → overlay visible (T2) | 31–47 ms | log |
| Creating an overlay window | 18–33 ms (pre-created: 10–16 ms, so they are made on demand) | measured on raw wgpu |
| Selection → clipboard, PNG + DIBV5, 601×401 | 8 ms | log |
| Clipboard copy, 1717×1173 | 23 ms (release) | log |
| GPU ready after start | ~960 ms, on a thread: a capture before it waits for it | log |
| Memory at rest (device + egui painter) | 126–131 MB private / 95–100 MB working set | log, Task Manager |
| CPU at rest, also with the overlay open and the pointer still | 0 ms in 2 s | process times |
| Editor shapes, 2560×1440, 5 shapes | 0.3 ms raster; ~2.5 ms per full-size copy of the layer | timing test |
| OCR of a screenshot | 5–24 ms | measured |

The capture's CPU copy is the only full-frame copy on the capture path: the pixels are needed for the
document and the clipboard anyway. The editor rasterises its shape layer only over the image's rectangle on
screen, and only when the document, the shape being drawn, the view or the window size change.
