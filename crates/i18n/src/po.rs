//! Reads a gettext `.po` file: contexts, plurals, multi-line strings and
//! the header. Fuzzy and obsolete entries are left out, as gettext does.

/// One translated line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    /// `msgctxt`, or "" for none.
    pub context: String,
    pub id: String,
    /// `msgid_plural`, or "" for a line with no plural.
    pub id_plural: String,
    /// `msgstr`, or `msgstr[0]`, `msgstr[1]`… for a plural. Empty strings
    /// mean not translated yet.
    pub strings: Vec<String>,
    /// Marked `#, fuzzy`: a guess a translator has not confirmed.
    pub fuzzy: bool,
    /// The line of its `msgid` in the file, from 1.
    pub line: usize,
}

impl Entry {
    /// Whether every form has a translation a build may use.
    pub fn translated(&self) -> bool {
        !self.fuzzy && !self.strings.is_empty() && self.strings.iter().all(|s| !s.is_empty())
    }
}

/// A parsed file: its header fields and its entries, in file order.
#[derive(Debug, Clone, Default)]
pub struct File {
    pub header: Vec<(String, String)>,
    pub entries: Vec<Entry>,
}

impl File {
    /// A header field ("Language", "Plural-Forms"), or "".
    pub fn header(&self, name: &str) -> &str {
        self.header
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map_or("", |(_, v)| v.as_str())
    }
}

/// What a line that could not be read was, with its line number from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub what: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.what)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    None,
    Context,
    Id,
    IdPlural,
    Str(usize),
}

pub fn parse(text: &str) -> Result<File, ParseError> {
    let mut file = File::default();
    let mut entry = Entry::default();
    let mut field = Field::None;
    let mut started = false;
    let finish = |entry: &mut Entry, started: &mut bool, file: &mut File| {
        if !*started {
            entry.fuzzy = false;
            return;
        }
        let done = std::mem::take(entry);
        *started = false;
        if done.id.is_empty() && done.context.is_empty() {
            let head = done.strings.first().cloned().unwrap_or_default();
            file.header = head
                .lines()
                .filter_map(|l| l.split_once(':'))
                .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
                .collect();
        } else {
            file.entries.push(done);
        }
    };
    for (n, raw) in text.lines().enumerate() {
        let n = n + 1;
        let line = raw.trim();
        let err = |what: &str| ParseError {
            line: n,
            what: what.to_string(),
        };
        if line.is_empty() {
            finish(&mut entry, &mut started, &mut file);
            field = Field::None;
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            if comment.starts_with('~') {
                continue;
            }
            // A comment after an entry's strings starts the next entry.
            if matches!(field, Field::Str(_)) {
                finish(&mut entry, &mut started, &mut file);
                field = Field::None;
            }
            if let Some(flags) = comment.strip_prefix(',') {
                if flags.split(',').any(|f| f.trim() == "fuzzy") {
                    entry.fuzzy = true;
                }
            }
            continue;
        }
        if line.starts_with('"') {
            let more = unquote(line).ok_or_else(|| err("a string with no closing quote"))?;
            match field {
                Field::Context => entry.context.push_str(&more),
                Field::Id => entry.id.push_str(&more),
                Field::IdPlural => entry.id_plural.push_str(&more),
                Field::Str(i) => entry.strings[i].push_str(&more),
                Field::None => return Err(err("a string before any msgid")),
            }
            continue;
        }
        let (keyword, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let value = unquote(rest.trim()).ok_or_else(|| err("expected a quoted string"))?;
        match keyword {
            "msgctxt" | "msgid" if matches!(field, Field::Str(_)) => {
                finish(&mut entry, &mut started, &mut file);
            }
            _ => {}
        }
        match keyword {
            "msgctxt" => {
                entry.context = value;
                field = Field::Context;
                started = true;
            }
            "msgid" => {
                entry.id = value;
                entry.line = n;
                field = Field::Id;
                started = true;
            }
            "msgid_plural" => {
                entry.id_plural = value;
                field = Field::IdPlural;
            }
            "msgstr" => {
                entry.strings = vec![value];
                field = Field::Str(0);
            }
            k if k.starts_with("msgstr[") => {
                let i: usize = k
                    .trim_start_matches("msgstr[")
                    .trim_end_matches(']')
                    .parse()
                    .map_err(|_| err("a msgstr[n] whose n is not a number"))?;
                if i != entry.strings.len() {
                    return Err(err("msgstr[n] out of order"));
                }
                entry.strings.push(value);
                field = Field::Str(i);
            }
            _ => return Err(err("not a msgctxt, msgid or msgstr line")),
        }
    }
    finish(&mut entry, &mut started, &mut file);
    Ok(file)
}

/// The text between a line's quotes, with its escapes read.
fn unquote(s: &str) -> Option<String> {
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            other => out.push(other),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# A comment
msgid ""
msgstr ""
"Language: es\n"
"Plural-Forms: nplurals=2; plural=(n != 1);\n"
"X-Language-Name: Español\n"

#: deck.slint
msgid "Load"
msgstr "Cargar"

msgctxt "menu"
msgid "Load"
msgstr ""

msgid "{n} track"
msgid_plural "{n} tracks"
msgstr[0] "{n} pista"
msgstr[1] "{n} pistas"

#, fuzzy
msgid "Save"
msgstr "Salvar"
#~ msgid "Gone"
#~ msgstr "Ido"

msgid ""
"Two "
"lines \"quoted\"\n"
msgstr ""
"Dos "
"líneas"
"#;

    #[test]
    fn reads_header_contexts_plurals_and_long_strings() {
        let file = parse(SAMPLE).unwrap();
        assert_eq!(file.header("language"), "es");
        assert_eq!(file.header("X-Language-Name"), "Español");
        assert_eq!(file.entries.len(), 5);
        assert_eq!(file.entries[0].id, "Load");
        assert_eq!(file.entries[0].strings, ["Cargar"]);
        assert!(file.entries[0].translated());
        assert_eq!(file.entries[1].context, "menu");
        assert!(!file.entries[1].translated());
        assert_eq!(file.entries[2].id_plural, "{n} tracks");
        assert_eq!(file.entries[2].strings, ["{n} pista", "{n} pistas"]);
        assert!(file.entries[3].fuzzy && !file.entries[3].translated());
        assert_eq!(file.entries[4].id, "Two lines \"quoted\"\n");
        assert_eq!(file.entries[4].strings, ["Dos líneas"]);
    }

    #[test]
    fn names_the_line_it_cannot_read() {
        let e = parse("msgid \"a\"\nmsgstr \"b\n").unwrap_err();
        assert_eq!(e.line, 2);
        assert!(parse("nonsense \"x\"\n").is_err());
    }
}
