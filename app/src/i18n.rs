//! UI strings. Every text the user reads goes through `t` / `tf` with a message id.
//! Languages are the Fluent files `assets/i18n/<code>.ftl` (embedded by build.rs: a new language
//! is a new file, see assets/i18n/README.md). English (`en.ftl`) is the source and the fallback:
//! a message missing in a translation is shown in English.

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use std::sync::{Arc, RwLock};
use unic_langid::LanguageIdentifier;

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

pub const SOURCE: &str = "en";

struct Strings {
    /// The chosen language, then English.
    bundles: Vec<FluentBundle<FluentResource>>,
}

static STRINGS: RwLock<Option<Arc<Strings>>> = RwLock::new(None);

fn bundle(code: &str) -> Option<FluentBundle<FluentResource>> {
    let src = LANGUAGES.iter().find(|(c, _)| *c == code)?.1;
    Some(bundle_from(code, src))
}

/// A bundle from Fluent source; syntax errors skip only the broken entries.
fn bundle_from(code: &str, src: &str) -> FluentBundle<FluentResource> {
    let res = FluentResource::try_new(src.to_string()).unwrap_or_else(|(res, errors)| {
        log::warn!("i18n/{code}.ftl: {errors:?}");
        res
    });
    let lang: LanguageIdentifier = code.parse().unwrap_or_default();
    let mut b = FluentBundle::new_concurrent(vec![lang]);
    // no Unicode isolation marks around arguments: egui and Win32 menus would show them
    b.set_use_isolating(false);
    if let Err(e) = b.add_resource(res) {
        log::warn!("i18n/{code}.ftl: {e:?}");
    }
    b
}

/// Codes of the embedded languages, English first.
pub fn available() -> Vec<&'static str> {
    let mut v: Vec<&str> = LANGUAGES.iter().map(|(c, _)| *c).collect();
    v.sort_by_key(|c| (*c != SOURCE, *c));
    v
}

/// Every embedded language as (code, its own name from its `language-name`), by name; read once.
pub fn names() -> &'static [(&'static str, String)] {
    static NAMES: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut v: Vec<_> = LANGUAGES
            .iter()
            .map(|(code, src)| {
                let name = src
                    .lines()
                    .find_map(|l| l.strip_prefix("language-name = "))
                    .map(|n| n.trim().to_string())
                    .unwrap_or_else(|| code.to_string());
                (*code, name)
            })
            .collect();
        v.sort_by_key(|(_, n)| n.to_lowercase());
        v
    })
}

/// Best available language for the user's preferences ("it-IT", "en-US", …): exact, then the
/// same language with another region, then English.
pub fn negotiate(requested: &[String], available: &[&str]) -> String {
    // with the likely script added ("zh-TW" → "zh-Hant-TW"), so script-coded files match
    let req: Vec<LanguageIdentifier> = requested
        .iter()
        .filter_map(|r| r.parse::<LanguageIdentifier>().ok())
        .map(|mut l| {
            l.maximize();
            l
        })
        .collect();
    let avail: Vec<LanguageIdentifier> = available.iter().filter_map(|a| a.parse().ok()).collect();
    let default: LanguageIdentifier = SOURCE.parse().unwrap();
    fluent_langneg::negotiate_languages(
        &req,
        &avail,
        Some(&default),
        fluent_langneg::NegotiationStrategy::Filtering,
    )
    .first()
    .map(|l| l.to_string())
    .unwrap_or_else(|| SOURCE.into())
}

/// Use `setting` ("system" or a language code). Returns the code in use.
pub fn set_language(setting: &str) -> String {
    let requested = if setting.eq_ignore_ascii_case("system") {
        snapix_win::lang::preferred_ui_languages()
    } else {
        vec![setting.to_string()]
    };
    let code = negotiate(&requested, &available());
    let mut bundles: Vec<_> = bundle(&code).into_iter().collect();
    if code != SOURCE {
        bundles.extend(bundle(SOURCE));
    }
    *STRINGS.write().unwrap() = Some(Arc::new(Strings { bundles }));
    code
}

/// The code of the language in use ("en", "zh-Hans", …).
pub fn current() -> String {
    strings()
        .bundles
        .first()
        .and_then(|b| b.locales.first())
        .map(|l| l.to_string())
        .unwrap_or_else(|| SOURCE.into())
}

fn strings() -> Arc<Strings> {
    if let Some(s) = STRINGS.read().unwrap().as_ref() {
        return s.clone();
    }
    set_language(SOURCE);
    STRINGS.read().unwrap().clone().expect("strings set")
}

fn format(id: &str, args: Option<&FluentArgs>) -> String {
    format_in(&strings().bundles, id, args)
}

/// First bundle that has the message (the chosen language, then English).
fn format_in(bundles: &[FluentBundle<FluentResource>], id: &str, args: Option<&FluentArgs>) -> String {
    for b in bundles {
        if let Some(pattern) = b.get_message(id).and_then(|m| m.value()) {
            let mut errors = vec![];
            let text = b.format_pattern(pattern, args, &mut errors);
            if !errors.is_empty() {
                log::warn!("i18n {id}: {errors:?}");
            }
            return text.into_owned();
        }
    }
    log::warn!("i18n: no message {id}");
    id.to_string()
}

/// The text of message `id`.
pub fn t(id: &str) -> String {
    format(id, None)
}

/// The text of message `id` with named arguments (`{ $name }` in the .ftl file).
pub fn tf(id: &str, args: &[(&str, &str)]) -> String {
    let mut a = FluentArgs::new();
    for (k, v) in args {
        a.set(*k, FluentValue::from(*v));
    }
    format(id, Some(&a))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiation() {
        let avail = ["en", "it", "pt-BR"];
        let n = |r: &[&str]| negotiate(&r.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &avail);
        assert_eq!(n(&["it-IT", "en-US"]), "it", "same language, other region");
        assert_eq!(n(&["pt-BR"]), "pt-BR");
        assert_eq!(n(&["pt-PT"]), "pt-BR", "closest region");
        assert_eq!(n(&["de-DE", "fr"]), "en", "nothing matches: English");
        assert_eq!(n(&[]), "en");
        assert_eq!(n(&["not a tag!!"]), "en");
        // with only English embedded, every preference ends in English
        assert_eq!(negotiate(&["it-IT".into()], &["en"]), "en");
        // what Windows reports for the languages whose file code differs from it
        let avail = ["en", "nb", "pt", "sr", "zh-Hans", "zh-Hant"];
        let n = |r: &str| negotiate(&[r.to_string()], &avail);
        assert_eq!(n("zh-CN"), "zh-Hans");
        assert_eq!(n("zh-TW"), "zh-Hant");
        assert_eq!(n("zh-HK"), "zh-Hant");
        assert_eq!(n("nb-NO"), "nb");
        assert_eq!(n("pt-PT"), "pt");
        assert_eq!(n("sr-Latn-RS"), "sr");
    }

    #[test]
    fn the_languages_are_embedded() {
        assert_eq!(
            available(),
            vec![
                "en", "bg", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hr", "hu", "it", "ja", "ko", "lt", "lv",
                "nb", "nl", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv", "th", "tr", "uk", "zh-Hans", "zh-Hant",
            ]
        );
    }

    /// Every translation has every message of the source, with the same arguments (a missing one
    /// would silently show English; a renamed `{ $x }` would print nothing).
    #[test]
    fn translations_are_complete() {
        use fluent_syntax::ast;
        fn vars(p: &ast::Pattern<&str>) -> Vec<String> {
            let mut v: Vec<String> = p
                .elements
                .iter()
                .filter_map(|e| match e {
                    ast::PatternElement::Placeable {
                        expression: ast::Expression::Inline(ast::InlineExpression::VariableReference { id }),
                    } => Some(id.name.to_string()),
                    _ => None,
                })
                .collect();
            v.sort();
            v
        }
        fn messages(src: &str) -> std::collections::BTreeMap<String, Vec<String>> {
            let res = fluent_syntax::parser::parse(src).unwrap_or_else(|(r, _)| r);
            res.body
                .iter()
                .filter_map(|e| match e {
                    ast::Entry::Message(m) => {
                        Some((m.id.name.to_string(), m.value.as_ref().map(vars).unwrap_or_default()))
                    }
                    _ => None,
                })
                .collect()
        }
        let (_, en) = LANGUAGES.iter().find(|(c, _)| *c == SOURCE).unwrap();
        let source = messages(en);
        for (code, src) in LANGUAGES.iter().filter(|(c, _)| *c != SOURCE) {
            let own = messages(src);
            let missing: Vec<_> = source.keys().filter(|k| !own.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{code}.ftl lacks {missing:?}");
            let wrong: Vec<_> = source.iter().filter(|(k, v)| own[*k] != **v).map(|(k, _)| k).collect();
            assert!(wrong.is_empty(), "{code}.ftl: other arguments in {wrong:?}");
        }
    }

    /// Every translation parses cleanly, names itself, and has no id the source lacks (a typo'd
    /// or removed id would never be shown).
    #[test]
    fn translations_are_valid() {
        let ids = |code: &str, src: &str| -> Vec<String> {
            let res = FluentResource::try_new(src.to_string())
                .unwrap_or_else(|(_, e)| panic!("{code}.ftl does not parse: {e:?}"));
            res.entries()
                .filter_map(|e| match e {
                    fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_string()),
                    _ => None,
                })
                .collect()
        };
        let (_, en) = LANGUAGES.iter().find(|(c, _)| *c == SOURCE).unwrap();
        let source: std::collections::HashSet<String> = ids(SOURCE, en).into_iter().collect();
        for (code, src) in LANGUAGES.iter().filter(|(c, _)| *c != SOURCE) {
            let own = ids(code, src);
            let extra: Vec<_> = own.iter().filter(|id| !source.contains(*id)).collect();
            assert!(extra.is_empty(), "{code}.ftl: ids not in en.ftl: {extra:?}");
            assert!(
                own.iter().any(|id| id == "language-name"),
                "{code}.ftl: no language-name"
            );
        }
    }

    /// What a translator's file does: its messages win, the missing ones fall back to English,
    /// arguments work, broken entries don't break the rest.
    #[test]
    fn a_translation_with_fallback() {
        let it = "language-name = Italiano
tray-quit = Esci
error-hotkey-in-use = Usata: { $shortcut }
broken = { 
";
        let bundles = vec![bundle_from("it", it), bundle(SOURCE).unwrap()];
        assert_eq!(format_in(&bundles, "tray-quit", None), "Esci");
        assert_eq!(
            format_in(&bundles, "error-other", None),
            "Something went wrong.",
            "missing → English"
        );
        let mut args = FluentArgs::new();
        args.set("shortcut", FluentValue::from("Ctrl+S"));
        assert_eq!(format_in(&bundles, "error-hotkey-in-use", Some(&args)), "Usata: Ctrl+S");
        assert_eq!(format_in(&bundles, "no-such-id", None), "no-such-id");
    }

    #[test]
    fn source_file_is_complete_and_valid() {
        let (_, src) = LANGUAGES.iter().find(|(c, _)| *c == SOURCE).expect("en.ftl embedded");
        let res = match FluentResource::try_new(src.to_string()) {
            Ok(r) => r,
            Err((_, e)) => panic!("en.ftl does not parse: {e:?}"),
        };
        let ids: std::collections::HashSet<String> = res
            .entries()
            .filter_map(|e| match e {
                fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_string()),
                _ => None,
            })
            .collect();
        // every id the code asks for: t("…"), tf("…", …) and the per-action ids
        // ids that snapix-win hands to the UI
        let mut used: Vec<String> = snapix_win::error::ALL_KINDS
            .iter()
            .map(|k| {
                snapix_win::Error {
                    kind: *k,
                    hresult: 0,
                    context: String::new(),
                }
                .message_id()
                .to_string()
            })
            .chain(snapix_win::atomic::MESSAGE_IDS.iter().map(|s| s.to_string()))
            .collect();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        // `t("id"` / `tf("id"` as a whole word (not `expect("…")`, `set("…")`)
        let re_like = |text: &str, prefix: &str, out: &mut Vec<String>| {
            for (i, _) in text.match_indices(prefix) {
                let before = text[..i].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = &text[i + prefix.len()..];
                if let Some(end) = rest.find('"') {
                    let id = &rest[..end];
                    if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                        out.push(id.to_string());
                    }
                }
            }
        };
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("i18n.rs") {
                    let text = std::fs::read_to_string(&p).unwrap();
                    for prefix in ["t(\"", "tf(\""] {
                        re_like(&text, prefix, &mut used);
                    }
                    // ids passed around as literals: menu titles, message box titles, Info labels
                    for family in [
                        "tray-",
                        "error-",
                        "settings-",
                        "overlay-",
                        "markup-",
                        "editor-",
                        "beauty-",
                        "ocr-",
                        "gpu-",
                    ] {
                        let mut found = vec![];
                        re_like(&text, &format!("\"{family}"), &mut found);
                        used.extend(found.into_iter().map(|rest| format!("{family}{rest}")));
                    }
                }
            }
        }
        let missing: Vec<&String> = used.iter().filter(|id| !ids.contains(*id)).collect();
        assert!(
            missing.is_empty(),
            "ids used in the code but missing in en.ftl: {missing:?}"
        );
        // and a translation never needs more than the source has
        assert_eq!(set_language(SOURCE), SOURCE);
        assert_eq!(set_language("it"), "it");
    }
}
