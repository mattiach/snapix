# Preview

Promotional images of Snapix, rebuilt whenever the interface changes noticeably.

- `photos/`: the photos shown in the screens, the author's own, released under the MIT licence like the rest
  of the repository ([LICENSE.md](../LICENSE.md)). Metadata stripped, 1920 px on the short side.
- `ui/`: Snapix's interface redrawn in HTML and CSS, one page per screen, after the editor's code
  (`app/src/style.rs`, `app/src/editor/ui.rs`, `app/src/editor/beauty.rs`, `app/src/overlay.rs`; the icons
  of `app/src/ui/icons.rs` are redrawn by `ui.js`). It uses egui's default font, Ubuntu Light (`ui/fonts`,
  Ubuntu Font Licence in `UFL.txt`).
- `screenshots/`: those pages rendered at 150 %. Generated, never edited by hand.
- `src/`: one HTML page per feature, all styled by `preview.css`. The same page gives both layouts: wide
  (text and shortcuts left, screenshot in perspective right) and square (text on top, screenshot below).
  `00-thumbnail.html` is the exception: the Microsoft Store thumbnail, the name and tagline next to screen 5.
- `renders/wide/` (1920×1080) and `renders/square/` (1200×1200): the generated PNGs. Never edit them by hand.

| Screen  | Shows                                                               | Photo | Used by  |
| ------- | ------------------------------------------------------------------- | ----- | -------- |
| `1.png` | The capture overlay: a region being dragged and its size            | 1     | Capture  |
| `2.png` | Editor: text, an arrow, two counters, a loupe selected              | 2     | Editor   |
| `3.png` | Editor: the Adjust panel                                            | 3     | Adjust   |
| `4.png` | Editor: Crop with the preset list open                              | 4     | Crop     |
| `5.png` | Beautify: the region of screen 1 on a gradient, with a window frame | 1     | Beautify |

## Updating

1. Change the pages in `ui/` (and the photos, if you like) when the interface changes: labels and values
   must match `assets/i18n/en.ftl` and the code above.
2. From the repository root, run:

   ```powershell
   powershell -ExecutionPolicy Bypass -File preview\render.ps1
   ```

   It renders `ui/` into `screenshots/`, then `src/` into `renders/`, with headless Microsoft Edge; set
   `EDGE_PATH` if it is not in the default location.

3. Check the PNGs. A screenshot is shown whole unless its page crops it: on the `.shot` element, `crop` with
   `--ratio`, `--focus` and `--trim` sets the shape of the visible area, which part of the capture it shows
   and the fraction of the height cut off the top.

Text is in each page; headings and shortcuts must match the app (README's Shortcuts).

The promotional video in `video/` uses the same screenshots; see [video/README.md](video/README.md).
