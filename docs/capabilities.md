# Platform capabilities

Snapix depends on some behaviours of Windows and of its libraries that were measured or are checked by
tests rather than assumed. Results below are from Windows 11 Pro 25H2 (build 26200), Radeon RX 7900 XT
(driver 32.0.31021.5001) plus the processor's integrated Radeon GPU, one 2560×1440 SDR monitor at 144 Hz
and 150 % scaling. Tests that need what a machine lacks print `SKIPPED`.

    cargo test -p snapix-win -- --nocapture --test-threads 1

## Capture

| Capability | Result | Consequence |
| --- | --- | --- |
| DXGI Desktop Duplication, device kept per adapter | 7.0 ms p95 per 1440p monitor (49 ms when the device is created on the spot) | the backend; one D3D11 device per adapter is kept alive |
| GDI `BitBlt` of the monitor | 21.8 ms p95, same image as DDA | the fallback when DDA fails |
| Windows.Graphics.Capture, one session per monitor | 63–83 ms, with or without the yellow border (`RequestAccessAsync(Borderless)` is `Allowed` for an unpackaged exe) | not used for screenshots |
| DDA's first frame after `DuplicateOutput` | `LastPresentTime = 0` and **all black** (20/20 tries); the image arrives 8–10 ms later, after 2–3 acquisitions, and matches GDI (0–0.3 % of pixels differ when the content didn't change) | a frame is accepted only with `LastPresentTime != 0`, within 250 ms, else GDI. Not verified: a desktop that never repaints |
| DDA and the mouse pointer | the pointer is not in the frame | drawn with `DrawIconEx` at its hot spot when asked (`win/tests/capture.rs`) |
| `GetWindowRect` of a maximised window | 11 px past the screen on every side | DWM's `DWMWA_EXTENDED_FRAME_BOUNDS` is used: it equals the work area |
| Shadow of a normal window | 9 px left, right and below, none above (150 %), outside the DWM frame bounds | a window capture has no shadow |
| "Visible" windows that are cloaked | 4 on the test desktop (`DWMWA_CLOAKED = 2`) | cloaked windows are left out of the window list |
| `DWMWA_WINDOW_CORNER_PREFERENCE` | returns 0 (default): the corner radius can't be read | the rounded corners of a captured window keep what was behind them |
| Rotation direction of `DXGI_OUTDUPL_DESC.Rotation` | **not verified** (no portrait monitor) | unit tests check `Frame::upright`, not DXGI's convention |

## Windows and the GPU

| Capability | Result | Consequence |
| --- | --- | --- |
| wgpu adapter enumeration | 600–740 ms: a D3D12 device is created on every adapter (discrete, integrated, WARP), then 30–46 ms for the device | the device is made on a thread at start-up and kept |
| Device memory, `MemoryHints::Performance` / `MemoryUsage` | +227 / +51 MB private, +70 / +9 MB working set | `MemoryUsage` |
| egui-wgpu and native textures | values are passed straight through to the non-sRGB surface | the frozen frame is `Bgra8Unorm`; an sRGB view comes out much darker |
| DWM show animation of a new window | ~250 ms zoom-and-fade | turned off on the overlay with `DWMWA_TRANSITIONS_FORCEDISABLED` |
| egui-winit and `RedrawRequested` | reports `repaint: true` for it | a redraw is never requested because of a redraw, or windows repaint forever |

## Text recognition

`Windows.Media.Ocr` works from an unpackaged exe with the languages installed in Windows (here en-US and
it-IT); without one the error is `OcrLanguageMissing`.

| Capability | Result |
| --- | --- |
| `MaxImageDimension` | 10000 px; a larger image gives `E_INVALIDARG`, so it is scaled down first |
| Accuracy, rendered Segoe UI, by word | Italian 100 % from 12 px (95.7 % at 11 px); English 91.3 % at 12 px, 95.7 % at 15 px, 100 % at 24 px |
| Hard cases | paths like `C:\Users\…` are lost below 24 px; an e-mail address was misread at 18 px; enlarging 2× doesn't help consistently |
| Time | 5–24 ms per image |

## Clipboard

| Capability | Result |
| --- | --- |
| PNG + CF_DIBV5 + CF_HDROP in one transaction | written and read back (`win/tests/capture.rs`; the real clipboard only with `SNAPIX_TEST_CLIPBOARD=1`) |
| History and cloud exclusion formats | documented by Microsoft; **not verified**: clipboard history was off on the test machine |
| Pasting into Explorer, Paint, Office, browsers and chat apps | checked by hand only |
