# Contributing to Snapix

Issues and pull requests are welcome. How the code is organised: [ARCHITECTURE.md](ARCHITECTURE.md).

## Requirements

- Windows 11 x64 and a DirectX 12 adapter.
- Rust 1.97.1, pinned in `rust-toolchain.toml`: `rustup` installs it on the first build.
- Python 3 for `THIRD-PARTY-NOTICES.txt`.
- Optional: [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the setup exe, [WiX Toolset 3.14.1](https://github.com/wixtoolset/wix3/releases) for the MSI (`winget install --id WiXToolset.WiXToolset --exact`). No .NET SDK or global .NET tool is needed.

Snapix is Windows-only.

## Build and run

| Command | What it does |
| --- | --- |
| `cargo run -p snapix` | Debug build, started in the notification area |
| `cargo build --release -p snapix` | `target\release\snapix.exe` (portable) |
| `iscc dist\win\snapix.iss` | Setup exe in `target\installer`, after the release build |
| `powershell -ExecutionPolicy Bypass -File scripts\build_msi.ps1 -Version 1.3.76` | MSI in `target\installer`, using the existing release exe |
| `powershell -ExecutionPolicy Bypass -File scripts\release.ps1 <version>` | Setup exe and MSI in `target\installer` (see below) |

A second start forwards its command to the running instance:

| Command | Effect |
| --- | --- |
| `snapix.exe` | Start; if Snapix is already running, it shows where it is |
| `snapix.exe --capture` | Start a capture, as the global shortcut does |
| `snapix.exe --repeat` | Capture the last region again, without the overlay |
| `snapix.exe --quit` | End the running instance (does nothing if none is running) |
| `snapix.exe --lose-gpu` | Debug builds only: destroy the GPU device on purpose, to test recovery |

Any other argument is refused with exit code 2.

| Variable | Effect |
| --- | --- |
| `SNAPIX_LOG=debug\|info\|warn` | Log level (default `info`). The log is `snapix.log` in the data folder |
| `SNAPIX_DATA_DIR=<folder>` | Use that folder for settings and the log |
| `SNAPIX_INSTANCE=<suffix>` | Run an isolated instance next to the normal one (used by the tests) |

A data folder without `settings.toml` is a first start: the welcome window opens. Delete the file to see it
again.

The logo is `assets/icon/snapix.png`. The build turns it into a 16–256 px icon, embeds it in `snapix.exe` and
copies it next to the exe as `snapix.ico` for the MSI.

## Checks before a pull request

Nothing runs these automatically, so run them yourself:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -q
```

After changing dependencies, run `python scripts/third_party_notices.py` and commit
`THIRD-PARTY-NOTICES.txt`. `python scripts/third_party_notices.py --check` tells you whether it is out of date.

## Rules for changes

- Pure Rust only: no dependency that compiles C or C++. `cargo tree -i cc --workspace -e all` must stay empty.
- `snapix-core` must not depend on Windows, the GPU or the UI.
- Every `unsafe` block has a `// SAFETY:` comment.
- External input (inserted images, preset files, the clipboard, forwarded commands) returns errors, never
  panics.
- Every text the user reads is a message in `assets/i18n/en.ftl`.
- Tests write only to temporary folders and generate their data at run time. Don't add binary test files to
  the repository (the fonts, the logo and `preview/` are the only binaries).

## Tests

```
cargo test --workspace -q                                 # everything
cargo test -p snapix-core -q                              # core only, no windows
cargo test -p snapix-win -q                               # Windows APIs: capture, clipboard, shortcuts, OCR
cargo test -p snapix -q                                   # app: unit tests and E2E on the real executable
cargo test -p snapix-core --test edit -- curved_arrow     # tests whose name contains "curved_arrow"
```

- The app's E2E tests (`app/tests/instance.rs`) start `snapix.exe` with `SNAPIX_INSTANCE` and
  `SNAPIX_DATA_DIR`, so they never touch your running Snapix or `%APPDATA%\Snapix`.
- `snapix-win`'s capture tests need an interactive desktop; without one they print `SKIPPED`. The OCR tests
  print `SKIPPED` when Windows has no OCR language.
- `SNAPIX_TEST_CLIPBOARD=1` also runs the test that writes to the real clipboard (it replaces what you
  copied).
- `SNAPIX_GOLDEN_DIR=<folder>` writes the golden images as PNG so you can look at them.
- `cargo test --release` reports `a_lost_gpu_is_made_again` as ignored: `--lose-gpu` exists only in debug
  builds.
- `patch_timing` asserts its threshold in release builds; under a parallel run on a busy machine it can
  fail, so rerun it alone.

`scripts\overlay_check.ps1` is a manual check of the capture overlay: it starts an isolated Snapix, captures,
drags a region and reads the clipboard back. It **takes over the mouse and the screen for about 4 s**.

```
powershell -STA -ExecutionPolicy Bypass -File scripts\overlay_check.ps1
```

## New version

`powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Version 1.2.0` sets the version in
`Cargo.toml` and `dist\win\snapix.iss`, builds `snapix.exe`, regenerates `THIRD-PARTY-NOTICES.txt` and
writes available installers to `target\installer`. Install WiX Toolset 3.14.1 once with
`winget install --id WiXToolset.WiXToolset --exact` to generate the MSI. The portable build is
`target\release\snapix.exe` itself. Everything stays on your machine: the script publishes nothing.

To generate just the MSI from an already-built release exe, run
`powershell -ExecutionPolicy Bypass -File scripts\build_msi.ps1 -Version 1.3.76`. This only needs
`target\release\snapix.exe` and WiX 3.14.1 (`candle.exe`, `light.exe`, and the bundled UI extension);
it does not rebuild Snapix or regenerate the third-party notices.

Nothing is signed. To ship a signed exe inside the installers, sign `target\release\snapix.exe` before they are
built; signing the setup exe itself: see the comments at the top of `dist\win\snapix.iss`.

Check an MSI without installing it:

```
msiexec /a target\installer\snapix-1.2.0-x64.msi /qn TARGETDIR="%TEMP%\snapix-msi"
```

A clean validation has no errors; the ICE69 warning on the Start menu shortcut is expected. `msiexec /a` only
unpacks the files and changes nothing on the system. A newer MSI installs over an older one, and an
uninstall keeps the settings in `%APPDATA%\Snapix`. The Start menu link of the "when Snapix is closed"
shortcut (`Snapix capture.lnk`) belongs to the user, so an uninstall doesn't remove it.
