# Security policy

## Reporting a vulnerability

Report it privately through GitHub: <https://github.com/mattiach/snapix/security/advisories/new>
(repository **Security** tab → **Report a vulnerability**). Please do not open a public issue for it.

Include the Snapix version, the Windows version, the steps to reproduce and, when a file triggers it, that
file or a way to produce it. You will get an answer in the advisory; a fix is released as a new version, and
the advisory is published once it is out.

## Supported versions

Only the latest release gets security fixes.

## Scope

In scope: anything a crafted input can do to Snapix — images inserted into a screenshot, Beautify background
images, preset files, `settings.toml` and `beautify.toml`, commands forwarded by a second instance — such as
crashes, hangs, excessive memory use, writes outside the chosen file, or running code; a saved or copied
image that still contains something under a Solid redaction; and the installer.

Not vulnerabilities, by design (documented in the README):

- Blur and Pixelate redactions are visual effects; only Solid hides data.
- Other programs of the same user can read the clipboard while a capture is on it, and the copies in
  `%TEMP%\Snapix\clip` until they are deleted after a day.
