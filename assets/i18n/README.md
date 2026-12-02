# Translations

One [Fluent](https://projectfluent.org) file per language, embedded at build time (`app/build.rs`):
adding a language means adding `<code>.ftl`. `en.ftl` is the source and the fallback: a message missing in a
translation is shown in English. The tests check that every id the code uses exists in `en.ftl`, that every
translation has every message of `en.ftl` with the same arguments, and no id `en.ftl` lacks. Counts go
in the text ("Presets imported: { $count }") so no plural forms are needed.

The UI font has no CJK or Thai glyphs: those come from Windows' own fonts (`app/src/style.rs`,
`add_system_fonts`).
