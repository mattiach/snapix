# Contributing to Snapix

Issues and pull requests are welcome. See [ARCHITECTURE.md](ARCHITECTURE.md) for an overview of the codebase.

## Requirements

- Windows 11 x64 with a DirectX 12-compatible adapter.
- Rust 1.97.1, pinned in `rust-toolchain.toml` and installed automatically by `rustup` on the first build.
- Python 3, required to generate `THIRD-PARTY-NOTICES.txt`.
- Optional installer tools:
  - [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the setup executable.
  - [WiX Toolset 3.14.1](https://github.com/wixtoolset/wix3/releases) for the MSI. Install with `winget install --id WiXToolset.WiXToolset --exact`.

No .NET SDK or global .NET tool is required.

## Build and run

| Command                                                                           | Description                                                                  |
| --------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| `cargo run -p snapix`                                                             | Build and run in debug mode, in the notification area.                       |
| `cargo build --release -p snapix`                                                 | Build the portable executable at `target\release\snapix.exe`.                |
| `iscc dist\win\snapix.iss`                                                        | Build the setup executable in `target\installer` (requires a release build). |
| `powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Version <version>` | Build the release executable and available installers.                       |

### Command-line arguments

Snapix allows only one running instance. Additional launches forward their commands to the existing instance.

| Command                 | Effect                                                                   |
| ----------------------- | ------------------------------------------------------------------------ |
| `snapix.exe`            | Start Snapix or show the existing instance.                              |
| `snapix.exe --capture`  | Start a capture, equivalent to the global shortcut.                      |
| `snapix.exe --repeat`   | Capture the last region again without showing the overlay.               |
| `snapix.exe --quit`     | Close the running instance; does nothing if none is running.             |
| `snapix.exe --lose-gpu` | Debug builds only: deliberately destroy the GPU device to test recovery. |

Any other argument is rejected with exit code 2.

### Environment variables

| Variable                       | Effect                                                                                    |
| ------------------------------ | ----------------------------------------------------------------------------------------- |
| `SNAPIX_LOG=debug\|info\|warn` | Set the log level (default: `info`). Logs are written to `snapix.log` in the data folder. |
| `SNAPIX_DATA_DIR=<folder>`     | Override the folder used for settings and logs.                                           |
| `SNAPIX_INSTANCE=<suffix>`     | Run an isolated instance alongside the normal one. Primarily used by tests.               |

A data folder without `settings.toml` is treated as a first launch and opens the welcome window. Delete `settings.toml` to show it again.

The application icon is sourced from `assets/icon/snapix.png`. The build generates 16–256 px variants, embeds the icon in `snapix.exe` and copies it alongside the executable as `snapix.ico` for the MSI.

## Checks before a pull request

Run the following checks manually before submitting a pull request. They are not executed automatically.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -q
```

When dependencies change, regenerate and commit `THIRD-PARTY-NOTICES.txt`:

```bash
python scripts/third_party_notices.py
```

Use `python scripts/third_party_notices.py --check` to verify that the file is up to date.

## Rules for changes

- Pure Rust only: do not add dependencies that compile C or C++. `cargo tree -i cc --workspace -e all` must remain empty.
- `snapix-core` must not depend on Windows APIs, the GPU or the UI.
- Every `unsafe` block must have a `// SAFETY:` comment.
- External input (inserted images, preset files, clipboard contents and forwarded commands) must return errors instead of panicking.
- All user-facing text must be defined in `assets/i18n/en.ftl`.
- Tests must use temporary folders and generate their data at runtime. Do not add binary test files to the repository. The fonts, logo and `preview/` are the only exceptions.

## Tests

Run tests for the entire workspace or individual packages:

```bash
cargo test --workspace -q                                 # everything
cargo test -p snapix-core -q                              # core only, no Windows dependencies
cargo test -p snapix-win -q                               # Windows APIs: capture, clipboard, shortcuts, OCR
cargo test -p snapix -q                                   # app: unit tests and E2E on the real executable
cargo test -p snapix-core --test edit -- curved_arrow     # tests whose name contains "curved_arrow"
```

### Test requirements and limitations

- The app's E2E tests (`app/tests/instance.rs`) launch `snapix.exe` with `SNAPIX_INSTANCE` and `SNAPIX_DATA_DIR`, keeping them isolated from your running instance and `%APPDATA%\Snapix`.
- `snapix-win` capture tests require an interactive desktop; otherwise, they print `SKIPPED`. OCR tests are skipped when Windows has no OCR language installed.
- `SNAPIX_TEST_CLIPBOARD=1` enables the test that writes to the real clipboard, replacing its current contents.
- `SNAPIX_GOLDEN_DIR=<folder>` saves golden images as PNG files for inspection.
- `cargo test --release` reports `a_lost_gpu_is_made_again` as ignored because `--lose-gpu` is available only in debug builds.
- `patch_timing` checks its timing threshold in release builds. It may fail under parallel execution on a busy machine; rerun it individually if needed.

### Manual overlay check

`scripts\overlay_check.ps1` provides a manual end-to-end check of the capture overlay. It starts an isolated Snapix instance, captures the screen, drags a region and reads the clipboard.

**Warning:** This test takes control of the mouse and screen for approximately 4 seconds.

```powershell
powershell -STA -ExecutionPolicy Bypass -File scripts\overlay_check.ps1
```

## New version

Use the release script to prepare a new version:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Version 1.2.0
```

The script:

- Updates the version in `Cargo.toml` and `dist\win\snapix.iss`.
- Builds `snapix.exe`.
- Regenerates `THIRD-PARTY-NOTICES.txt`.
- Generates the available installers in `target\installer`.

WiX Toolset 3.14.1 must be installed to generate the MSI. Inno Setup 6 is required for the setup executable. Missing installer tools do not prevent the portable build.

The portable executable is `target\release\snapix.exe`. The script performs all operations locally and does not publish anything.

### Build only the MSI

To generate an MSI from an existing release executable without rebuilding Snapix or regenerating third-party notices:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build_msi.ps1 -Version <version>
```

This requires:

- `target\release\snapix.exe`.
- WiX Toolset 3.14.1 (`candle.exe`, `light.exe` and the bundled UI extension).

### Signing and validation

Nothing is signed by default.

To include a signed executable in the installers, sign `target\release\snapix.exe` before building them. For signing the setup executable itself, see the comments at the top of `dist\win\snapix.iss`.

To validate an MSI without installing it:

```powershell
msiexec /a target\installer\snapix-1.2.0-x64.msi /qn TARGETDIR="%TEMP%\snapix-msi"
```

A clean validation produces no errors. The ICE69 warning on the Start menu shortcut is expected. Administrative installation (`msiexec /a`) only extracts the files and does not modify the system.

### Installation and uninstallation behavior

- Installing a newer MSI upgrades an existing older version.
- Uninstalling Snapix preserves settings in `%APPDATA%\Snapix`.
- The Start menu link for the "when Snapix is closed" shortcut (`Snapix capture.lnk`) belongs to the user and is not removed during uninstallation.
