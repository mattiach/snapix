## What and why

<!-- What the change does and the problem it solves. Link the issue: "Fixes #123". -->

## How it was tested

<!-- Tests added or changed; what you checked by hand (capture, editor, Beautify, installer...). -->

## Checklist

- [ ] `cargo fmt --all --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace -q`
- [ ] New user-visible text is a message in `assets/i18n/en.ftl`
- [ ] Every new `unsafe` block has a `// SAFETY:` comment
- [ ] Dependencies changed: `python scripts/third_party_notices.py` run and `THIRD-PARTY-NOTICES.txt` committed
- [ ] Docs (README, ARCHITECTURE, CONTRIBUTING) updated if behaviour changed

See [CONTRIBUTING.md](../CONTRIBUTING.md).
