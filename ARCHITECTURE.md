# Snapix architecture

Three crates, pure Rust (no C/C++ in the build graph: `cargo tree -i cc --workspace -e all` is empty).
Dependencies point one way: `snapix` → `snapix-win` → `snapix-core`.

| Crate | Path | Role |
| --- | --- | --- |
| `snapix-core` | `core/` | Everything that is not Windows, GPU or UI, and has no Windows dependency: the editing core, Beautify, export encoding, desktop coordinates, the overlay's selection logic, settings, shortcut strings. |
| `snapix-win` | `win/` | Every call into Win32/WinRT behind small safe functions: capture, monitors, windows, clipboard, OCR, shortcuts, tray, single instance, atomic writes, paths. HRESULTs become typed errors. |
| `snapix` | `app/` | The tray app: winit event loop, wgpu (DX12) rendering, egui UI (overlay, editor, Settings, first run), the worker threads. |

## Capture

- **Request** (shortcut, tray icon or menu, `--capture`) → the capture thread (`app/src/worker.rs`) →
  `UserEvent::Shot` → the overlay → selection → `compose` → the after-capture action. A request while
  another one is in progress is ignored.
- **Backend** (`win/src/capture.rs`): DXGI Desktop Duplication on a D3D11 device kept per adapter (7 ms p95
  per 1440p monitor), with GDI `BitBlt` when DDA fails (remote sessions, secure desktop, unsupported
  adapter). The duplication is created on every capture; its first frame (`LastPresentTime = 0`) is all
  black, so a frame is accepted only with `LastPresentTime != 0`, within 250 ms, else GDI. Frames are turned
  upright from `DXGI_OUTDUPL_DESC.Rotation`. The cursor, when requested, is drawn with `DrawIconEx` at its hot
  spot. The CPU copy is accepted: the pixels are needed anyway for the document and the clipboard.
- **Coordinates** (`core/src/desktop.rs`): physical pixels of the virtual desktop (`i32`, may be negative);
  the process is Per-Monitor DPI Aware v2 (manifest). `Desktop` finds the monitor under a point, clips a
  region, and `compose` builds a region from several monitors (gaps stay transparent). Unit tests run on
  simulated layouts: mixed scaling, monitors left of and above the primary, a portrait monitor.
- **Windows** (`win/src/toplevel.rs`): the selectable windows in z-order with their DWM frame bounds (no
  shadow; a maximised window's bounds are the work area). Left out: hidden, minimised, cloaked (other virtual
  desktops, suspended UWP), click-through overlays, the desktop, Snapix's own windows.
- **Display change**: `WM_DISPLAYCHANGE` closes an open overlay with a warning. When DDA fails with a
  lost device or `DXGI_ERROR_ACCESS_LOST`, that capture uses GDI and the outputs are enumerated again for the
  next one.

## Overlay

- One borderless topmost window per monitor, created on demand (18–33 ms), showing the frozen frame as a
  `Bgra8Unorm` texture with nearest sampling (egui-wgpu passes native textures straight through, so an sRGB
  view would come out darker). DWM transitions are disabled (`toplevel::no_transitions`): the window appears
  at once instead of zooming in.
- The selection logic is `core/src/pick.rs`: Region (drag; a click takes the window under the pointer), Window,
  Screen; a movement under 3 px is a click. The overlay draws the dimming, the border and the size label.
- The last selection is kept in memory with its monitor layout: **repeat** applies it directly when
  `Desktop::same_layout` holds, else opens the overlay.

## Editor

- **Model**: `DocState` is an immutable snapshot (shared `Arc`s); `Edit::apply` is pure and returns a new
  state; `History` moves between snapshots (a gesture is one entry). Every shape or redaction has a stable
  `ObjectId`. All geometry is in image space; the source pixels are never changed.
- **Rendering**: `render` is the single source of truth for export, copy and the golden tests. The window
  (`app/src/editor/window.rs`) draws the image (source + adjustments + redaction patches, the export's pixels)
  as a GPU texture on a mesh, so crop and orientation are exact, and the shapes rasterised by tiny-skia with
  the export's paths at screen resolution, over the image's rectangle only.
- **Redactions** (`redact.rs`): each becomes a patch (the pixels of its box after the effect), cached by the
  redaction and the earlier patches it depends on. Solid replaces every pixel the area touches (conservative
  mask, alpha 255). Only Solid hides data.
- **Text** (`text.rs`): cosmic-text shaping and wrapping, skrifa glyph outlines; Lato embedded.
- **Counter and spotlight** (`model.rs`, `geom.rs`): a counter stores its number when it is made
  (`DocState::next_counter`); a spotlight is one even-odd path (a large rectangle plus the area), selected
  only inside its area.
- **Interaction** (`markup.rs`, `select.rs`, `crop.rs`, `textedit.rs`): input arrives in image coordinates;
  the toolbar, the Inspector, the menu bar and the tests press the same named buttons. The egui UI (`ui.rs`)
  draws only controls, handles and frames, never document content. Floating panels move only by their header.
- **Tooltips** (`ui/tip.rs`): above the control they name, since the pointer's arrow covers what is below it;
  under the arrow only where there is no room above. The toolbar starts at `style::BAR_TOP` to leave them
  that room, and the fitted image starts below the toolbar (`style::PANEL_TOP`).
- **Menu bar** (`menu.rs`): native Win32 menus through muda: File, Edit, View and Settings. An
  item's id is `<window id>:<action>`; `Editor::menu` runs what the item's shortcut or button does, so the keys
  are only shown as text. The toolbar holds the tools and the main actions on one row; rotate, flip and Copy
  text are in the menus.
  muda draws only the bar dark; the popup menus (submenus, the tray menu) are made dark for the process by
  `toplevel::dark_menus` (uxtheme's `SetPreferredAppMode`, by ordinal). A language change in Settings rewrites
  the open editors' menu texts at once (`EditorMenu::relabel`).

## Beautify

- **Style** (`core/src/beautify.rs`): background (none, colour, gradient, wallpaper, image, with blur),
  padding, corners, shadow, border, aspect ratio, light or dark window frame. `layout` grows the canvas to the
  aspect ratio, never crops, and puts the content on whole pixels. `render` draws it with tiny-skia (shadow =
  the shape blurred with three box blurs). `auto` picks a gradient from the dominant hue.
- The style is not part of the history: it is a render pass after `flatten`. The last style and the presets
  are in `beautify.toml`, so `settings.toml` stays the user's. Presets export to JSON
  (`{"format": "snapix-presets", "version": 1, …}`); importing clamps values and refuses other formats and
  newer versions.
- **Editing on the preview** (`app/src/editor/beauty.rs`): the preview is the same `render` on a scaled-down
  document. `editor::view_on_preview` maps the document onto the preview's content rectangle, so the tools,
  handles and Inspector work there; zoom and pan are off. During a gesture the preview is held and the live
  document drawn over it; it is rendered again when the gesture ends. Cropping switches back to the Edit view.

## Export

- `render` → Beautify (when on) → `encode` (`core/src/export.rs`), in memory, then an atomic write
  (`win/src/atomic.rs`: hidden temp file in the destination folder, verified, renamed).
- **Only the final pixels are written**: PNG has only `IHDR`, `sRGB`, `IDAT`, `IEND`; JPEG only `SOI`,
  `APP0`, tables, `SOS`, `EOI`; no EXIF, XMP, ICC or text chunks.
- A non-leak test (`core/tests/export.rs`) exports a document over a "secret" image with a solid redaction and
  a crop in every format, decodes it and checks that every redacted pixel has the solid colour, that the file
  has only the allowed chunks or segments, and that the size is the crop's.

## Clipboard and privacy

- `win/src/clipboard.rs`: PNG + CF_DIBV5 in one transaction, from a message-only owner window (works from a
  worker), retried while another program holds the clipboard. Every copy also writes
  `%TEMP%\Snapix\clip\Snapix_<date>.png` for CF_HDROP; files older than 24 h are deleted at start-up and then every hour, never on
  exit, because a paste can come much later.
- The raw capture copied right after the selection is **private**: it also carries the three formats
  Microsoft documents in
  [Clipboard Formats](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats) ("Cloud
  Clipboard and Clipboard History Formats"). A copy from the editor is not private.

| Format | Data | Documented effect |
| --- | --- | --- |
| `ExcludeClipboardContentFromMonitorProcessing` | Any | No format goes into the history or gets synced |
| `CanIncludeInClipboardHistory` | DWORD `0` | Excluded from the local history |
| `CanUploadToCloudClipboard` | DWORD `0` | Not synced |

These formats do not hide the content from other programs reading the clipboard, from third-party clipboard
managers or from Remote Desktop redirection. The UI and the README say so.

## Windows integration

- **Host window** (`win/src/host.rs`): a hidden top-level window (a message-only one doesn't receive
  `TaskbarCreated`) for `WM_HOTKEY`, `WM_COPYDATA`, the tray icon and `WM_DISPLAYCHANGE`.
- **Single instance** (`win/src/instance.rs`): the mutex `Local\Snapix.Instance`; a second start forwards its
  command with `WM_COPYDATA` and `AllowSetForegroundWindow`, then exits.
- **Tray** (`win/src/tray.rs`): `Shell_NotifyIconW` version 4 and a `TrackPopupMenuEx` menu.
- **Shortcuts** (`win/src/hotkey.rs`, `core/src/hotkey.rs`): `RegisterHotKey` with `MOD_NOREPEAT`, each
  shortcut on its own, every failure reported. A shortcut that would take a key away from typing everywhere
  (Shift+C) is refused. While a shortcut is being recorded the app unregisters its own.
- **Launch link** (`win/src/launch_link.rs`): `Snapix capture.lnk` in the user's Start menu with
  `--capture` and a Ctrl+Alt shortcut key, so Explorer starts Snapix and captures even when it isn't running.
  Checked at every start (a portable exe may have moved) and rewritten only when its key or target differ, so
  the key Explorer registered stays. Its key can't be Pause, PrintScreen or Delete (`valid_launch_hotkey`):
  Windows' own shortcut-key field refuses them. For `RegisterHotKey`, Ctrl+…+Pause is registered as Break
  (`hotkey::vk_of`: `VK_CANCEL`, the key Ctrl turns Pause into).
- **Start with Windows** (`win/src/autostart.rs`): unpackaged installs use a named Snapix shortcut in the user's Startup folder. The first-run welcome asks the user to opt in and Settings can toggle it later. Legacy Run entries are replaced when settings are saved. MSIX startup is managed by Windows: the package manifest's `windows.startupTask` extension (`dist\win\msix\AppxManifest.xml`, mirrored in the external MSIX Packaging Tool session) shows "Snapix" in Settings > Apps > Startup; the user opts in there or on first launch (`Enabled="false"`). Upgrades from 1.3.79 may still carry an old `HKCU\...\CurrentVersion\Run` "Snapix" value the package itself can't remove (registry writes are virtualised); it is removed with `reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Snapix /f`.
- **Data folder** (`win/src/paths.rs`): `SNAPIX_DATA_DIR`, else next to a portable exe when that folder is
  writable and not installed by the setup exe (its uninstaller sits next to the exe), else `%APPDATA%\Snapix`
  (also for the MSI, and for an MSIX package, where Windows redirects it). `settings.toml` is read tolerantly: an invalid key keeps only its own
  default and logs a warning.

## GPU and windows

- **Device** (`app/src/gpu.rs`): created once on a background thread at start-up, with
  `MemoryHints::MemoryUsage`; wgpu enumerates every adapter first (600–740 ms on a PC with two GPUs), so this
  is never on the capture path. A pool of egui painters, one per monitor, is made with it.
- **Device loss**: the app makes a new device in the background and every window recreates its surface,
  painter and textures (documents stay in CPU memory); an open overlay is discarded. `gpu::check()` before a
  capture detects a loss that happened while idle.
- **Redraws**: windows redraw only for input, egui animations and egui's timed repaints (tooltips, the text
  caret: `gpu::redraw_later`). A `RedrawRequested` is never itself a reason to redraw (egui-winit reports
  `repaint` for it). Frames are presented with vsync (`Fifo`).
- **Image work** runs on rayon's pool at below-normal priority, so a gesture that re-rasterises shapes every
  frame never starves other programs.

## Languages

- Every `assets/i18n/<code>.ftl` is embedded by `app/build.rs`; `en.ftl` is the source and the fallback.
  `i18n::negotiate` picks the closest file to the Windows languages (`zh-TW` → `zh-Hant`, `nb-NO` → `nb`).
  `settings.toml` keeps any well-formed language code; one without a file shows English.
- The tests check that every translation has every message of `en.ftl` with the same arguments.
- The interface's font is Windows' Segoe UI (egui's Ubuntu Light is thin at small sizes). Neither has CJK
  or Thai glyphs: `style::add_system_fonts` adds Windows' own fonts as fallbacks,
  memory-mapped, the current language's first so shared Han characters take its regional shapes.

## Errors

`snapix_win::Error` is typed: `Kind` (`AccessDenied`, `TargetUnavailable`, `MonitorChanged`, `DeviceLost`,
`ClipboardBusy`, `MissingPermission`, `HotkeyInUse`, `Unsupported`, `OcrLanguageMissing`, `Other`), the
HRESULT and the context. The HRESULT and the context go only to the log; the UI shows the translated message
of `message_id`. A panic goes to the log with its backtrace (a tray app has no console).

## Tests

- Unit and integration tests in every crate; golden images are stored as hashes (the tests have no binary
  files in the repository; the only binaries are the fonts, the logo and `preview/`). `SNAPIX_GOLDEN_DIR` writes them as PNG.
- **Windows APIs** (`win/tests`): capture compared between DDA and GDI (retried while the screen is
  changing), the window list on real test windows, the cursor drawing, the clipboard formats, shortcuts and the
  single instance, OCR on text drawn with GDI.
- **E2E** (`app/tests/instance.rs`): the real executable with an isolated instance and data folder: forwarded
  commands, clean exit, the first run, a shortcut already taken, and a destroyed GPU device made again
  (`--lose-gpu`, debug builds).

## Known limits

- **One monitor tested**: several monitors, mixed scaling and rotated monitors are covered by simulated
  layouts only. The direction of `DXGI_OUTDUPL_DESC.Rotation` is an assumption: a wrong direction keeps the
  same size, so no test would notice it.
- **HDR**: not supported; output is sRGB 8-bit.
- **Elevated windows and protected content** (DRM) can't be captured or show black.
- **Inserted images** are taken as sRGB: an embedded colour profile is not applied.
- **OCR** reads small English UI text at about 91 % of words; paths below 24 px and some numbers (a card of
  1s) are missed ([docs/capabilities.md](docs/capabilities.md)).
- **Clipboard history flags**: Windows' handling of them has not been verified on a machine with clipboard
  history turned on.
