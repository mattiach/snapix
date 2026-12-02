# Snapix promotional video

A 46 second, 30 fps, 1920×1080 demo made with [Remotion](https://remotion.dev): `snapix.mp4` plus
`poster.png`. The MP4 is not committed.

It is not a slideshow of screenshots: Snapix's interface is rebuilt as animated components and used on
screen. PrintScreen freezes the desktop, the pointer drags a region and its size follows, the
editor opens on the capture, an arrow, text, counters and a spotlight are drawn live, Beautify styles it and
Auto-style changes the background, Ctrl+C copies it, then the end card.

From this folder:

```sh
pnpm install
pnpm dev         # Remotion Studio: preview and scrub
pnpm render      # writes snapix.mp4 and poster.png
```

`dev` and `render` first run `pnpm assets`: `scripts/make-music.mjs` writes the soundtrack, `music.wav` (not
committed). The fonts, the icon and the wallpaper photo are imported from where they live in the repository
(`assets/`, `../ui/fonts/`, `../photos/1.jpg`).

## Timing

Everything runs on the cue sheet, `src/cues.json`: sections in bars and cues in beats at 120 BPM (15 frames a
beat). The film reads it for what happens when; the soundtrack reads it for its arrangement and for the
interface sounds (the clicks, the keys, the shutter, the typing), so they land on the frames that show them.
Move a cue and both follow.

## Soundtrack

Synthesised by `scripts/make-music.mjs` in plain JavaScript, so it carries no third-party rights: minimal
electronic in F minor (short deep kick, clap, shuffled hats, a sub ducked by the kick, electric-piano chords,
a glassy pluck). Sparse during the capture, the groove for the editor, a filtered lift for Beautify, back for
Share, an outro on the last chord.

## Where to change things

| What                                                  | Where                |
| ----------------------------------------------------- | -------------------- |
| When things happen                                    | `src/cues.json`      |
| Where the annotations go, the pointer's path, clicks  | `src/script.ts`      |
| Window, toolbar, panels and capture layout (points)   | `src/geometry.ts`    |
| Desktop, capture overlay, editor, pointer             | `src/stage.tsx`      |
| Captions, keys, notification, end card, camera        | `src/film.tsx`       |
| Toolbar icons and egui widgets                        | `src/ui/`            |
| Colours, fonts, easing                                | `src/theme.ts`       |

The interface follows the app's code (`app/src/style.rs`, `app/src/editor/`, `app/src/overlay.rs`) and its
English strings (`assets/i18n/en.ftl`); keep them in step when the interface changes.

## Licensing

This folder's code is MIT-licensed, like the rest of Snapix. Lato is under the SIL Open Font License 1.1
(`assets/fonts/OFL.txt`); Ubuntu Light under the Ubuntu Font Licence
(`../ui/fonts/UFL.txt`).

Remotion is not open source. It is distributed under the [Remotion License](https://www.remotion.dev/license),
which is free for individuals, small companies and non-profits and requires a company licence for larger
for-profit organisations.
