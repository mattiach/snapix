<p align="center">
  <img src="assets/icon/snapix.png" width="128" height="128" alt="Snapix logo">
</p>

<h1 align="center">Snapix</h1>

<p align="center">
  A screenshot tool for Windows, written in Rust, with an editor for annotations, redactions and backgrounds.
</p>

Snapix sits in the notification area. Press PrintScreen, select a region, a window or a screen over a frozen
image of the desktop, and the capture is on the clipboard and open in the editor. Annotate it, redact what
should not be seen, put it on a background with a shadow, then copy or save it. Everything stays on your PC:
no account, no cloud, no telemetry.

![A region being selected over a frozen screen, with its size](preview/renders/wide/01-capture.png)

## Install

Download from [Releases](https://github.com/mattiach/snapix/releases). Requires Windows 10 1809 or later,
x64.

- **Installer** (`snapix-<version>-setup-x64.exe`): installs for the current user, no administrator rights
  needed (all users is an option), with a Start menu shortcut and an uninstaller.
- **MSI** (`snapix-<version>-x64.msi`): the same install for all users (administrator rights needed), for
  deployment tools such as Intune or Group Policy.
- **Portable**: copy `snapix.exe` anywhere and run it.

Either way, settings are stored in `%APPDATA%\Snapix`; the portable build keeps them next to the exe when its folder is
writable. Snapix runs in the notification area: look under **^** if you don't see its icon.

The files are not code-signed, so on the first start Windows SmartScreen may warn about an unknown
publisher: **More info** → **Run anyway**.

Built and tested on Windows 11 x64 with one monitor.

## Capture

- **Region, window or screen**, over a frozen image of the screen, so menus and tooltips stay visible. A
  click on a window takes that window, without its shadow.
- Arrow keys move the pointer by 1 px (10 with Shift), Enter takes what is highlighted, Esc or a right click
  cancels.
- Delayed capture (3, 5 or 10 s) from the tray menu; the mouse pointer can be included.
- **Repeat the last region** from the tray menu, an optional shortcut or `snapix.exe --repeat`. If the
  monitors changed since, the overlay opens instead.

After a capture Snapix copies it to the clipboard and opens the editor by default; Settings can make it only
copy, only edit, or save to a folder.

## Editor

![Editor with text, an arrow, numbered counters and a loupe on a photo](preview/renders/wide/02-markup.png)

- **Draw**: rectangle, ellipse, line, arrow (straight or curved), pen, highlighter, text, numbered counter
  (each click places the next number), spotlight (dims everything but an area), loupe, image or
  watermark.
- **Crop, rotate and flip**, and adjustments (exposure, brightness, contrast, saturation, temperature, hue,
  sharpness).
- **Redact**: Solid (the default), Blur or Pixelate.
- **Copy text**: offline text recognition (Windows' own) of the whole image.
- Every object can be selected and changed later. Undo and redo cover every step.
- A menu bar (File, Edit, View, Settings) has every command with its shortcut, and opens Settings.

![Adjust panel open on a photo](preview/renders/wide/03-adjust.png)

![Crop tool with the social media preset list open](preview/renders/wide/04-crop.png)

> [!IMPORTANT]
> Only **Solid** redaction hides data. Blur and Pixelate are visual effects and may be reversible.

## Beautify

The **Beautify** view of the editor puts the screenshot on a background: a colour, a gradient, the desktop
wallpaper or an image, with padding, rounded corners, a shadow, a border, a window frame and a proportion
(16:9, 4:3, 1:1, 4:5, 2:1). Auto-style picks a background from the screenshot's colours. The tools keep
working on the styled image. Styles can be saved as presets, and presets exported to a JSON file and imported
on another PC.

![Beautify panel, the capture on a violet to cyan gradient with a dark window frame](preview/renders/wide/05-beautify.png)

## Copy and save

- **Copy** (Ctrl+C) puts the image on the clipboard as PNG and DIB, and as a file for pasting into Explorer,
  chats or mail.
- **Save** (Ctrl+S) writes PNG, JPEG, WebP, BMP or TIFF. Files contain only the final pixels: no metadata, no
  layers, nothing of what was redacted.

The capture copied right after the selection, before any redaction, is marked so that Windows keeps it out of
clipboard history (Win+V) and cloud clipboard sync. Other programs can still read the clipboard while it is
there. Each copy also writes the image to `%TEMP%\Snapix\clip` for pasting as a file; those files are deleted
after a day.

## Shortcuts

| Action | Keys |
| --- | --- |
| Capture | **PrintScreen**, or the shortcut chosen at the first start; also a left click on the tray icon |
| Capture with Snapix closed | Optional: a Ctrl+Alt shortcut in Settings creates a Start menu link that starts Snapix and captures |
| Editor | Copy **Ctrl+C**, Save **Ctrl+S**, Copy text **Ctrl+Shift+C**, Undo **Ctrl+Z**, Redo **Ctrl+Y**, fit **Ctrl+0**, 100 % **Ctrl+1**; wheel to zoom, middle button to pan |
| Tools | V select, C crop, R rectangle, E ellipse, L line, A arrow, P pen, T text, N counter, B redaction |
| Command line | `snapix.exe --capture`, `snapix.exe --repeat`, `snapix.exe --quit` |

Windows uses PrintScreen for its own capture tool when "Use the Print screen key to open screen capture" is
on. Settings has a link to that option: turn it off, or choose another shortcut.

The first start asks for the capture shortcut (PrintScreen by default, or none) and whether to start with
Windows. Settings (the editor's menu bar, or the tray menu) also has the after-capture action, the save folder and format, JPEG quality,
language and notifications.

The interface is in 32 languages: Bulgarian, Chinese (Simplified and Traditional), Croatian, Czech, Danish,
Dutch, English, Estonian, Finnish, French, German, Greek, Hungarian, Italian, Japanese, Korean, Latvian,
Lithuanian, Norwegian (Bokmål), Polish, Portuguese, Romanian, Russian, Serbian, Slovak, Slovenian, Spanish,
Swedish, Thai, Turkish and Ukrainian. It follows the Windows language unless Settings chooses one.
Translations are Fluent files in [`assets/i18n`](assets/i18n): adding a `<language>.ftl` file is enough, no
code change needed.

## Performance

Release build on a Radeon RX 7900 XT (plus the processor's integrated GPU), 2560×1440 at 150 %:

| Measure | Time |
| --- | --- |
| Capture request → frame in memory | 10–16 ms |
| Capture request → overlay on screen | 31–47 ms |
| Selection → clipboard (601×401) | 8 ms |
| Memory at rest, in the notification area | ~130 MB private |

Method and more measurements: [docs/performance.md](docs/performance.md).

## Known limits

- Tested on one monitor. Several monitors, mixed scaling and rotated monitors are handled by the code but not
  verified.
- HDR displays are not supported.
- Elevated windows (run as administrator) and protected content (DRM) can't be captured or show black.
- Images inserted into a screenshot are taken as sRGB (an embedded colour profile is not applied).

## Documentation

- [CONTRIBUTING.md](CONTRIBUTING.md): building, tests, releases, rules for changes.
- [ARCHITECTURE.md](ARCHITECTURE.md): how capture, the editor and Beautify work inside.
- [docs/capabilities.md](docs/capabilities.md): library and Windows behaviours that Snapix relies on.
- [SECURITY.md](SECURITY.md): how to report a vulnerability.

## Licence

Snapix is released under the MIT licence ([LICENSE.md](LICENSE.md)). The embedded Lato font is under the SIL
Open Font License 1.1 ([assets/fonts/OFL.txt](assets/fonts/OFL.txt)). The licences of every crate and font
compiled into `snapix.exe` are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt), which ships with the
installer.
