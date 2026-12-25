//! openDJ's interface languages.
//!
//! Each language is one gettext file,
//! `crates/app/translations/<lang>/LC_MESSAGES/opendj-ui.po`. Slint bundles
//! those files for the words in the `.slint` files (`@tr("…")`, see
//! crates/ui/build.rs); this crate reads the same files for the text made
//! in Rust, through [`tr!`]. English is what the code says: a line with no
//! translation stays English.
//!
//! ```
//! use opendj_i18n::tr;
//! let found = tr!("{} tracks found", 12);
//! assert_eq!(found, "12 tracks found");
//! ```

pub mod plural;
pub mod po;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::{Arc, OnceLock, RwLock};

include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

/// The code of the language the code itself is written in.
pub const ENGLISH: &str = "en";
/// The setting's value for following the operating system.
pub const SYSTEM: &str = "system";
/// Overrides the setting, for trying a language out.
pub const ENV: &str = "OPENDJ_LANG";
/// The folder `scripts/translations.py pseudo` writes: every line
/// stretched and accented, for finding labels that clip.
pub const PSEUDO: &str = "xx";
/// A language under this share translated is listed as partial.
pub const PARTIAL_UNDER: f32 = 0.8;

/// A language the build carries.
#[derive(Debug, Clone, PartialEq)]
pub struct Language {
    /// Its folder name, which is also what Slint calls it: "es", "pt_BR".
    pub code: &'static str,
    /// Its name in itself ("Español"), from the file's `X-Language-Name`
    /// header, else the code.
    pub name: String,
    /// The share of its lines that are translated, 0 to 1.
    pub translated: f32,
    /// Whether native speakers are still checking it: the file's
    /// `X-Language-Status` header says `beta`.
    pub beta: bool,
}

impl Language {
    /// Whether Settings lists it as partial.
    pub fn partial(&self) -> bool {
        self.translated < PARTIAL_UNDER
    }
}

struct Catalog {
    code: &'static str,
    name: String,
    translated: f32,
    beta: bool,
    rule: plural::Rule,
    /// (context, English) to the translated forms.
    lines: HashMap<(String, String), Vec<String>>,
    /// A translated line back to its English, for [`english`].
    back: HashMap<String, String>,
}

impl Catalog {
    fn read(code: &'static str, text: &str) -> Self {
        // A file that does not parse is caught by the translation check
        // in CI; here it is a language with nothing translated.
        let file = po::parse(text).unwrap_or_default();
        let total = file.entries.len().max(1);
        let done = file.entries.iter().filter(|e| e.translated()).count();
        let name = file.header("X-Language-Name");
        let back = file
            .entries
            .iter()
            .filter(|e| e.translated())
            .filter_map(|e| Some((e.strings.first()?.clone(), e.id.clone())))
            .collect();
        Self {
            back,
            code,
            name: if name.is_empty() {
                code.to_string()
            } else {
                name.to_string()
            },
            translated: done as f32 / total as f32,
            beta: file
                .header("X-Language-Status")
                .eq_ignore_ascii_case("beta"),
            rule: plural::Rule::from_header(file.header("Plural-Forms")),
            lines: file
                .entries
                .into_iter()
                .filter(po::Entry::translated)
                .map(|e| ((e.context, e.id), e.strings))
                .collect(),
        }
    }
}

fn catalogs() -> &'static [Arc<Catalog>] {
    static ALL: OnceLock<Vec<Arc<Catalog>>> = OnceLock::new();
    ALL.get_or_init(|| {
        BUNDLED
            .iter()
            .map(|(code, text)| Arc::new(Catalog::read(code, text)))
            .collect()
    })
}

static CURRENT: RwLock<Option<Arc<Catalog>>> = RwLock::new(None);

/// The languages bundled besides English, by code.
pub fn languages() -> Vec<Language> {
    catalogs()
        .iter()
        .map(|c| Language {
            code: c.code,
            name: c.name.clone(),
            translated: c.translated,
            beta: c.beta,
        })
        .collect()
}

/// The bundled language a locale name means ("es-CL", "es_MX.UTF-8" and
/// "es" all mean "es"), or None: first the same language and region, then
/// the same language.
pub fn matching(locale: &str) -> Option<&'static str> {
    fn parts(l: &str) -> (String, String) {
        let l = l.split(['.', '@']).next().unwrap_or("");
        let mut it = l.split(['-', '_']);
        let lang = it.next().unwrap_or("").to_ascii_lowercase();
        let region = it.next().unwrap_or("").to_ascii_uppercase();
        (lang, region)
    }
    let want = parts(locale);
    if want.0.is_empty() || want.0 == ENGLISH {
        return None;
    }
    let all = catalogs();
    all.iter()
        .find(|c| parts(c.code) == want)
        .or_else(|| all.iter().find(|c| parts(c.code).0 == want.0))
        .map(|c| c.code)
}

/// The language to show for a saved setting: [`ENV`] first, then the
/// setting (a code, [`ENGLISH`], or [`SYSTEM`] or "" to follow the
/// operating system). [`ENGLISH`] when nothing bundled fits.
pub fn pick(setting: &str) -> &'static str {
    let env = std::env::var(ENV).unwrap_or_default();
    pick_from(&env, setting, sys_locale::get_locale().as_deref())
}

fn pick_from(env: &str, setting: &str, system: Option<&str>) -> &'static str {
    let asked = if env.is_empty() { setting } else { env };
    if asked.eq_ignore_ascii_case(ENGLISH) {
        return ENGLISH;
    }
    if !asked.is_empty() && asked != SYSTEM {
        if let Some(code) = matching(asked) {
            return code;
        }
    }
    // The pseudo-language is only ever asked for by name.
    system
        .and_then(matching)
        .filter(|code| *code != PSEUDO)
        .unwrap_or(ENGLISH)
}

/// Shows the text made in Rust in `code` from now on ([`ENGLISH`], or a
/// code [`pick`] returned). The screens' own words follow
/// `slint::select_bundled_translation` with the same code.
pub fn select(code: &str) {
    let next = catalogs().iter().find(|c| c.code == code).cloned();
    *CURRENT.write().unwrap_or_else(|e| e.into_inner()) = next;
}

/// The code of the language [`select`]ed, [`ENGLISH`] at first.
pub fn current() -> &'static str {
    current_catalog().map_or(ENGLISH, |c| c.code)
}

fn current_catalog() -> Option<Arc<Catalog>> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The English of a line shown in the language selected, when it is a
/// translated line as written (no values filled in): Settings search uses
/// it so the English name of a setting still finds it.
pub fn english(shown: &str) -> Option<String> {
    current_catalog()?.back.get(shown).cloned()
}

/// `english` in the language selected, or as it is.
pub fn translate(english: &str) -> String {
    translate_in("", english)
}

/// As [`translate`] for a literal, handing back a line that lives as long
/// as the program: the catalogs are never dropped. For code that hands out
/// `&'static str`; the line itself is not copied.
pub fn translate_str(english: &'static str) -> &'static str {
    let code = current();
    catalogs()
        .iter()
        .find(|c| c.code == code)
        .and_then(|c| c.lines.get(&(String::new(), english.to_string())))
        .map_or(english, |forms| forms[0].as_str())
}

/// For names from a table where only some carry a context: the
/// translation marked with `context` if there is one, else the plain one.
pub fn translate_here(context: &str, english: &str) -> String {
    current_catalog()
        .and_then(|c| {
            c.lines
                .get(&(context.to_string(), english.to_string()))
                .or_else(|| c.lines.get(&(String::new(), english.to_string())))
                .map(|forms| forms[0].clone())
        })
        .unwrap_or_else(|| english.to_string())
}

/// As [`translate`], for a line marked with a context because the same
/// English needs two translations.
pub fn translate_in(context: &str, english: &str) -> String {
    current_catalog()
        .and_then(|c| {
            c.lines
                .get(&(context.to_string(), english.to_string()))
                .map(|forms| forms[0].clone())
        })
        .unwrap_or_else(|| english.to_string())
}

/// `one` or `many` for a count, in the language selected.
pub fn translate_count(one: &str, many: &str, n: u64) -> String {
    current_catalog()
        .and_then(|c| {
            let forms = c.lines.get(&(String::new(), one.to_string()))?;
            forms.get(c.rule.form(n)).or(forms.last()).cloned()
        })
        .unwrap_or_else(|| if n == 1 { one } else { many }.to_string())
}

/// Fills a translated line's holes: `{}` takes the next value, `{0}`,
/// `{1}`… take one by place so a translation can reorder them, and `{{`
/// and `}}` are braces.
pub fn fill(line: &str, values: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    let mut next = 0;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '}' {
                        closed = true;
                        break;
                    }
                    name.push(c);
                }
                let place = if name.is_empty() {
                    next += 1;
                    Some(next - 1)
                } else {
                    name.parse::<usize>().ok()
                };
                match place.and_then(|i| values.get(i)) {
                    Some(v) if closed => out.push_str(&v.to_string()),
                    // A hole with no value is left as written.
                    _ => {
                        out.push('{');
                        out.push_str(&name);
                        if closed {
                            out.push('}');
                        }
                    }
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// Text for the screen, written in English and shown in the language
/// selected. The first argument is a string literal, which
/// `scripts/translations.py extract` collects into the template; `{}`
/// holes are filled from the rest in order.
///
/// ```
/// use opendj_i18n::tr;
/// assert_eq!(tr!("Done"), "Done");
/// assert_eq!(tr!("Deck {} is playing {}", 2, "Intro"), "Deck 2 is playing Intro");
/// ```
#[macro_export]
macro_rules! tr {
    ($english:literal) => {
        $crate::translate($english)
    };
    ($english:literal, $($value:expr),+ $(,)?) => {
        $crate::fill(&$crate::translate($english), &[$(&$value as &dyn ::std::fmt::Display),+])
    };
}

/// As [`tr!`] with no holes, giving a `&'static str`: for a function that
/// returns one.
///
/// ```
/// use opendj_i18n::tr_str;
/// let label: &'static str = tr_str!("Done");
/// assert_eq!(label, "Done");
/// ```
#[macro_export]
macro_rules! tr_str {
    ($english:literal) => {
        $crate::translate_str($english)
    };
}

/// Marks a line for translators where it can't be translated yet: in a
/// `const` or a `static` table. It is the English as written; hand it to
/// [`translate`] where it is shown.
#[macro_export]
macro_rules! tr_static {
    ($english:literal) => {
        $english
    };
}

/// As [`tr_static!`], for a line whose English needs its own translation
/// in this place: `tr_static_in!("tab", "Playing")`. Shown through
/// [`translate_here`] with the same context.
#[macro_export]
macro_rules! tr_static_in {
    ($context:literal, $english:literal) => {
        $english
    };
}

/// As [`tr!`], with a context first: `tr_in!("menu", "Load")`.
#[macro_export]
macro_rules! tr_in {
    ($context:literal, $english:literal) => {
        $crate::translate_in($context, $english)
    };
}

/// A counted line: `trn!("{} track", "{} tracks", n)`. The count picks
/// the form and fills the first hole; more values fill the holes after
/// it, and a line that shows the count later names its holes:
/// `trn!("In {1}: {0} track", "In {1}: {0} tracks", n, folder)`.
#[macro_export]
macro_rules! trn {
    ($one:literal, $many:literal, $n:expr $(, $arg:expr)* $(,)?) => {{
        let n = $n as u64;
        $crate::fill(
            &$crate::translate_count($one, $many, n),
            &[&n as &dyn ::std::fmt::Display $(, &$arg as &dyn ::std::fmt::Display)*],
        )
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_counted_line_takes_more_values() {
        let folder = "Inbox";
        assert_eq!(
            trn!("In {1}: {0} track", "In {1}: {0} tracks", 1, folder),
            "In Inbox: 1 track"
        );
        assert_eq!(
            trn!("{} track in {}", "{} tracks in {}", 3, folder),
            "3 tracks in Inbox"
        );
    }

    #[test]
    fn a_translated_line_gives_its_english_back() {
        let c = Catalog::read(
            "xx",
            "msgid \"\"\nmsgstr \"\"\n\nmsgid \"Audio\"\nmsgstr \"Sonido\"\n\nmsgid \"Later\"\nmsgstr \"\"\n",
        );
        assert_eq!(c.back.get("Sonido").map(String::as_str), Some("Audio"));
        assert_eq!(c.back.len(), 1);
    }

    #[test]
    fn a_file_says_it_is_beta_in_its_header() {
        let beta = Catalog::read(
            "xx",
            "msgid \"\"\nmsgstr \"\"\n\"X-Language-Status: beta\\n\"\n",
        );
        assert!(beta.beta);
        assert!(!Catalog::read("xx", "msgid \"\"\nmsgstr \"\"\n\"Language: xx\\n\"\n").beta);
    }

    #[test]
    fn every_bundled_file_reads() {
        for (code, text) in BUNDLED {
            let file = po::parse(text).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert!(
                !file.header("X-Language-Name").is_empty(),
                "{code} names itself"
            );
            assert!(plural::Rule::parse(
                file.header("Plural-Forms")
                    .split("plural=")
                    .nth(1)
                    .unwrap_or("n != 1")
                    .trim_end_matches(';')
            )
            .is_some());
        }
    }

    #[test]
    fn spanish_is_bundled_and_found_by_locale() {
        assert!(languages()
            .iter()
            .any(|l| l.code == "es" && l.name == "Español"));
        assert_eq!(matching("es"), Some("es"));
        assert_eq!(matching("es-CL"), Some("es"));
        assert_eq!(matching("es_MX.UTF-8"), Some("es"));
        assert_eq!(matching("en-US"), None);
        assert_eq!(matching("zz"), None);
    }

    #[test]
    fn the_setting_the_override_and_the_system() {
        assert_eq!(pick_from("", "", Some("es-AR")), "es");
        assert_eq!(pick_from("", SYSTEM, Some("de-DE")), ENGLISH);
        assert_eq!(pick_from("", ENGLISH, Some("es-AR")), ENGLISH);
        assert_eq!(pick_from("", "es", Some("en-US")), "es");
        assert_eq!(pick_from("en", "es", Some("es-ES")), ENGLISH);
        // A saved language this build no longer has follows the system.
        assert_eq!(pick_from("", "zz", Some("es")), "es");
        assert_eq!(pick_from("", "", None), ENGLISH);
    }

    #[test]
    fn holes_fill_in_order_or_by_place() {
        assert_eq!(
            fill("{} now does {}.", &[&"Pad 1", &"Cue"]),
            "Pad 1 now does Cue."
        );
        assert_eq!(fill("{1} en {0}", &[&"A", &2]), "2 en A");
        assert_eq!(fill("{{}} {}", &[&1]), "{} 1");
        assert_eq!(fill("{} {}", &[&1]), "1 {}");
        assert_eq!(fill("{name}", &[&1]), "{name}");
    }

    #[test]
    fn english_until_a_language_is_selected() {
        // One test owns the selection, as it is shared by the process.
        select(ENGLISH);
        assert_eq!(current(), ENGLISH);
        assert_eq!(tr!("Language"), "Language");
        assert_eq!(tr_str!("Language"), "Language");
        assert_eq!(trn!("{} track", "{} tracks", 1), "1 track");
        assert_eq!(trn!("{} track", "{} tracks", 3), "3 tracks");
        select("es");
        assert_eq!(current(), "es");
        assert_eq!(tr!("Language"), "Idioma");
        assert_eq!(tr_str!("Language"), "Idioma");
        assert_eq!(
            tr_str!("A line nobody translated"),
            "A line nobody translated"
        );
        assert_eq!(tr!("A line nobody translated"), "A line nobody translated");
        select(ENGLISH);
    }
}
