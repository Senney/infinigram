//! Reads CREATE TABLE and ALTER TABLE statements into tables, columns and foreign keys.
//!
//! Written for the everyday parts of PostgreSQL, MySQL, SQLite and SQL Server. Anything it does not know is skipped.
//! The time taken grows in line with the length of the text, whatever is in it.

use std::borrow::Cow;
use std::collections::HashMap;
use std::iter;
use std::ops::Range;
use std::sync::Arc;

use unicode_properties::GeneralCategoryGroup;

use crate::ask;

/// One column of a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Its name, as written.
    pub name: String,
    /// Its type, in small letters. Empty when none was given.
    pub kind: String,
    /// Part of the primary key.
    pub pk: bool,
    /// Cannot be empty.
    pub required: bool,
    /// No two rows share a value.
    pub unique: bool,
    /// Allowed values, from an enum or a CHECK ... IN (...).
    pub values: Arc<[String]>,
}

/// One table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// Its name, without a schema in front.
    pub name: String,
    /// Its columns, in order.
    pub columns: Vec<Column>,
}

/// A column that points at a row of another table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignKey {
    /// The table that has the column.
    pub from: String,
    /// The column.
    pub column: String,
    /// The table it points at.
    pub to: String,
    /// The column it points at, or empty when that table has none to point at.
    pub target: String,
}

/// What was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Schema {
    /// The tables, in the order they were first made.
    pub tables: Vec<Table>,
    /// The foreign keys whose tables and column are there.
    pub keys: Vec<ForeignKey>,
}

/// Whether a character is a letter, `\p{L}`.
pub(crate) fn is_letter(c: char) -> bool {
    use unicode_properties::UnicodeGeneralCategory as _;

    if c.is_ascii() {
        c.is_ascii_alphabetic()
    } else {
        c.general_category_group() == GeneralCategoryGroup::Letter
    }
}

/// Whether a character is a number, `\p{N}`.
pub(crate) fn is_number(c: char) -> bool {
    use unicode_properties::UnicodeGeneralCategory as _;

    if c.is_ascii() {
        c.is_ascii_digit()
    } else {
        c.general_category_group() == GeneralCategoryGroup::Number
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Name,
    Text,
    Mark,
}

struct Token<'sql> {
    text: Cow<'sql, str>,
    kind: Kind,
}

/// Where the search for the end of a quoted part came to.
enum Closing {
    /// The place of the closing quote.
    At(usize),
    /// There is none. Holds how far was looked.
    NotBefore(usize),
}

/// What a backslash does in a quoted part.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Backslash {
    Escapes,
    Plain,
}

/// The end of a quoted part that opens at `start`, where a doubled quote stands for one.
fn closing(bytes: &[u8], start: usize, quote: u8, backslash: Backslash) -> Closing {
    let mut i = start + 1;
    // The last doubled quote, whose first half can close the text when nothing later does.
    let mut fallback = None;
    while i < bytes.len() {
        if bytes[i] == quote {
            if bytes.get(i + 1) != Some(&quote) {
                return Closing::At(i);
            }
            fallback = Some(i);
            i += 2;
        } else if backslash == Backslash::Escapes && bytes[i] == b'\\' {
            // A backslash takes the next character, unless that ends a line.
            let next = &bytes[i + 1..];
            let line_end = matches!(next.first(), None | Some(b'\n' | b'\r'))
                || next.starts_with("\u{2028}".as_bytes())
                || next.starts_with("\u{2029}".as_bytes());
            if line_end {
                break;
            }
            // Bytes of a longer character are passed one at a time, and none of them is a quote or a backslash.
            i += 2;
        } else {
            i += 1;
        }
    }
    fallback.map_or(Closing::NotBefore(i), Closing::At)
}

fn tokenize(sql: &str) -> Vec<Token<'_>> {
    let bytes = sql.as_bytes();
    let mut out: Vec<Token<'_>> = Vec::new();
    // Where each `$tag$` starts, so that looking for the end of one is quick.
    let mut tags: HashMap<&[u8], Vec<usize>> = HashMap::new();
    for (i, _) in sql.match_indices('$') {
        let mut j = i + 1;
        while bytes.get(j).is_some_and(|&b| is_word_byte(b)) {
            j += 1;
        }
        if bytes.get(j) == Some(&b'$') {
            tags.entry(&bytes[i + 1..j]).or_default().push(i);
        }
    }
    // Set once a search has failed, so that it is not made again and again.
    let mut no_text_before = 0;
    let mut no_name_before = 0;
    let mut no_bracket = false;
    let mut no_comment = false;
    let mut i = 0;
    while let Some(c) = sql[i..].chars().next() {
        let rest = &bytes[i..];
        if rest.starts_with(b"--") || c == '#' {
            i += rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with(b"/*") && !no_comment {
            match sql[i + 2..].find("*/") {
                Some(end) => {
                    i += end + 4;
                    continue;
                }
                None => no_comment = true,
            }
        }
        if c == '\'' && i >= no_text_before {
            match closing(bytes, i, b'\'', Backslash::Escapes) {
                Closing::At(end) => {
                    let inner = &sql[i + 1..end];
                    let s = if inner.contains("''") {
                        Cow::Owned(inner.replace("''", "'"))
                    } else {
                        Cow::Borrowed(inner)
                    };
                    out.push(Token {
                        text: s,
                        kind: Kind::Text,
                    });
                    i = end + 1;
                    continue;
                }
                Closing::NotBefore(looked) => no_text_before = looked,
            }
        }
        if c == '"' && i >= no_name_before {
            match closing(bytes, i, b'"', Backslash::Plain) {
                Closing::At(end) => {
                    let inner = &sql[i + 1..end];
                    let s = if inner.contains("\"\"") {
                        Cow::Owned(inner.replace("\"\"", "\""))
                    } else {
                        Cow::Borrowed(inner)
                    };
                    out.push(Token {
                        text: s,
                        kind: Kind::Name,
                    });
                    i = end + 1;
                    continue;
                }
                Closing::NotBefore(looked) => no_name_before = looked,
            }
        }
        if c == '`'
            && let Some(end) = sql[i + 1..].find('`')
        {
            out.push(Token {
                text: Cow::Borrowed(&sql[i + 1..i + 1 + end]),
                kind: Kind::Name,
            });
            i += end + 2;
            continue;
        }
        if c == '['
            && !no_bracket
            && rest
                .get(1)
                .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'_')
        {
            match sql[i + 1..].find(']') {
                Some(end) => {
                    out.push(Token {
                        text: Cow::Borrowed(&sql[i + 1..i + 1 + end]),
                        kind: Kind::Name,
                    });
                    i += end + 2;
                    continue;
                }
                None => no_bracket = true,
            }
        }
        if c == '$' {
            let mut j = i + 1;
            while bytes.get(j).is_some_and(|&b| is_word_byte(b)) {
                j += 1;
            }
            if bytes.get(j) == Some(&b'$') {
                let found = tags.get(&bytes[i + 1..j]).and_then(|all| {
                    let at = all.partition_point(|&p| p <= j);
                    all.get(at).copied()
                });
                if let Some(end) = found {
                    i = end + (j - i) + 1;
                    continue;
                }
            }
        }
        let start = i;
        if is_letter(c) || c == '_' {
            i += c.len_utf8();
            i += sql[i..]
                .find(|c: char| !(is_letter(c) || is_number(c) || c == '_' || c == '$'))
                .unwrap_or(sql.len() - i);
        } else if c.is_ascii_digit() {
            let digits = |i: &mut usize| {
                while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
                    *i += 1;
                }
            };
            digits(&mut i);
            if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                i += 1;
                digits(&mut i);
            }
        } else {
            i += c.len_utf8();
            if !ask::is_js_space(c) {
                out.push(Token {
                    text: Cow::Borrowed(&sql[start..i]),
                    kind: Kind::Mark,
                });
            }
            continue;
        }
        out.push(Token {
            text: Cow::Borrowed(&sql[start..i]),
            kind: Kind::Word,
        });
    }
    out
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

const AFTER_TYPE: &[&str] = &[
    "NOT",
    "NULL",
    "DEFAULT",
    "PRIMARY",
    "UNIQUE",
    "REFERENCES",
    "CHECK",
    "CONSTRAINT",
    "COLLATE",
    "GENERATED",
    "AUTO_INCREMENT",
    "AUTOINCREMENT",
    "IDENTITY",
    "COMMENT",
    "ON",
    "AS",
    "KEY",
    "CHARSET",
    "ENCODE",
    "STORED",
    "VIRTUAL",
    "INVISIBLE",
    "ROWGUIDCOL",
    "SPARSE",
];
/// Words that can stand between `CREATE` and what is made.
const BEFORE_KIND: &[&str] = &[
    "TEMP",
    "TEMPORARY",
    "UNLOGGED",
    "GLOBAL",
    "LOCAL",
    "EXTERNAL",
    "FOREIGN",
];
const CONSTRAINTS: &[&str] = &["CONSTRAINT", "PRIMARY", "FOREIGN", "UNIQUE", "CHECK"];

/// Every token, and where brackets and dotted names end, worked out once.
struct Tokens<'sql> {
    all: Vec<Token<'sql>>,
    /// The first `(` at or after each place.
    next_open: Vec<usize>,
    /// The `)` that closes the `(` at each place.
    close: Vec<usize>,
    /// The last part of a name such as `a.b.c` that starts at each place.
    chain: Vec<usize>,
}

const NOWHERE: usize = usize::MAX;

/// A run of tokens: a statement, or a part of one.
type Part = Range<usize>;

/// A pair of brackets.
struct Brackets {
    /// The tokens between them.
    inside: Part,
    /// The place just after them.
    after: usize,
}

impl<'sql> Tokens<'sql> {
    fn new(all: Vec<Token<'sql>>) -> Self {
        let n = all.len();
        let mut next_open = vec![NOWHERE; n + 1];
        let mut close = vec![NOWHERE; n];
        let mut chain: Vec<usize> = (0..n).collect();
        let mut closers = Vec::new();
        for i in (0..n).rev() {
            next_open[i] = next_open[i + 1];
            if all[i].kind == Kind::Mark {
                if all[i].text == "(" {
                    next_open[i] = i;
                    close[i] = closers.pop().unwrap_or(NOWHERE);
                } else if all[i].text == ")" {
                    closers.push(i);
                }
            }
            if i + 2 < n && all[i + 1].kind == Kind::Mark && all[i + 1].text == "." {
                chain[i] = chain[i + 2];
            }
        }
        Tokens {
            all,
            next_open,
            close,
            chain,
        }
    }

    /// Whether the token at `i`, if it is before `end`, is one of these words.
    fn is(&self, i: usize, end: usize, words: &[&str]) -> bool {
        i < end
            && self.all.get(i).is_some_and(|t| {
                t.kind == Kind::Word
                    && words
                        .iter()
                        .any(|w| t.text.chars().flat_map(char::to_uppercase).eq(w.chars()))
            })
    }

    fn mark(&self, i: usize, end: usize, s: &str) -> bool {
        i < end
            && self
                .all
                .get(i)
                .is_some_and(|t| t.kind == Kind::Mark && t.text == s)
    }

    /// Splits at a mark, ignoring any inside brackets. Empty parts are left out.
    fn split<'s>(&'s self, part: Part, at: &'s str) -> impl Iterator<Item = Part> + 's {
        let (mut from, end) = (part.start, part.end);
        let mut depth = 0i64;
        let mut i = from;
        iter::from_fn(move || {
            while i < end {
                if self.mark(i, end, "(") {
                    depth += 1;
                } else if self.mark(i, end, ")") {
                    depth -= 1;
                }
                i += 1;
                if depth <= 0 && self.mark(i - 1, end, at) {
                    let found = from..i - 1;
                    from = i;
                    if !found.is_empty() {
                        return Some(found);
                    }
                }
            }
            let found = from..end;
            from = end;
            (!found.is_empty()).then_some(found)
        })
    }

    /// The first brackets that open at or after `i`. Empty, at `end`, when there are none before it.
    fn brackets(&self, i: usize, end: usize) -> Brackets {
        let open = self.next_open.get(i).copied().unwrap_or(NOWHERE);
        if open >= end {
            return Brackets {
                inside: end..end,
                after: end,
            };
        }
        let close = self.close[open];
        if close < end {
            Brackets {
                inside: open + 1..close,
                after: close + 1,
            }
        } else {
            Brackets {
                inside: open + 1..end,
                after: end,
            }
        }
    }

    /// A name such as shop.orders. Returns the last part, which is the one people use.
    fn read_name(&self, i: usize, end: usize) -> (&str, usize) {
        if i >= end {
            return ("", i + 1);
        }
        let mut last = self.chain[i];
        if last >= end {
            // The name runs past this part: stop at the last piece that is in it.
            last = end - 1 - (end - 1 - i) % 2;
            if last + 1 < end {
                return (&self.all[last].text, last + 3);
            }
        }
        // A dot with nothing after it is passed over.
        let next = if self.mark(last + 1, end, ".") {
            last + 3
        } else {
            last + 1
        };
        (&self.all[last].text, next)
    }

    /// The first token of each part between commas.
    fn names(&self, part: Part) -> impl Iterator<Item = &str> {
        self.split(part, ",").map(|p| &*self.all[p.start].text)
    }

    fn strings(&self, part: Part) -> Vec<String> {
        self.all[part]
            .iter()
            .filter(|t| t.kind == Kind::Text)
            .map(|t| t.text.to_string())
            .collect()
    }
}

struct Draft {
    name: String,
    columns: Vec<Column>,
    /// Place of each column, by its name in small letters.
    at: HashMap<String, usize>,
}

impl Draft {
    fn column(&mut self, name: &str) -> Option<&mut Column> {
        let i = *self.at.get(&name.to_lowercase())?;
        self.columns.get_mut(i)
    }
}

struct Key<'sql> {
    from: &'sql str,
    column: &'sql str,
    to: &'sql str,
    target: &'sql str,
}

/// PRIMARY KEY (...), FOREIGN KEY (...) and the like. Returns false if this is a column instead.
fn constraint<'sql>(
    tokens: &'sql Tokens<'sql>,
    table: &mut Draft,
    name: &'sql str,
    part: Part,
    keys: &mut Vec<Key<'sql>>,
) -> bool {
    let (start, end) = (part.start, part.end);
    let mut i = start;
    if tokens.is(start, end, &["CONSTRAINT"]) {
        let bare = tokens.is(start + 1, end, &["PRIMARY", "FOREIGN", "UNIQUE", "CHECK"])
            && !tokens.mark(start + 2, end, ".");
        i += if bare { 1 } else { 2 };
    }
    if tokens.is(i, end, &["PRIMARY"]) && tokens.is(i + 1, end, &["KEY"]) {
        for c in tokens.names(tokens.brackets(i, end).inside) {
            if let Some(column) = table.column(c) {
                column.pk = true;
                column.required = true;
            }
        }
        return true;
    }
    if tokens.is(i, end, &["FOREIGN"]) && tokens.is(i + 1, end, &["KEY"]) {
        let Brackets {
            inside: cols,
            after: next,
        } = tokens.brackets(i, end);
        let r = (next..end).find(|&j| tokens.is(j, end, &["REFERENCES"]));
        if let Some(r) = r.filter(|&r| r > start) {
            reference(tokens, name, tokens.names(cols), r, end, keys);
        }
        return true;
    }
    if tokens.is(i, end, &["UNIQUE"]) {
        let mut cols = tokens.names(tokens.brackets(i, end).inside);
        if let (Some(c), None) = (cols.next(), cols.next())
            && let Some(column) = table.column(c)
        {
            column.unique = true;
        }
        return true;
    }
    if tokens.is(i, end, &["CHECK"]) {
        check(tokens, table, tokens.brackets(i, end).inside);
        return true;
    }
    if tokens.is(
        i,
        end,
        &["EXCLUDE", "LIKE", "FULLTEXT", "SPATIAL", "PERIOD"],
    ) && i + 1 < end
        && !tokens.is(start + 1, end, &["TEXT", "VARCHAR", "INT"])
    {
        return true;
    }
    if tokens.is(i, end, &["KEY", "INDEX"])
        && (tokens.mark(start + 1, end, "(") || tokens.mark(start + 2, end, "("))
    {
        // KEY name (col) is an index. A column called "key" is followed by a type, whose brackets hold only a number.
        let inner = tokens.brackets(start + 1, end).inside;
        let first = if inner.is_empty() {
            ""
        } else {
            &tokens.all[inner.start].text
        };
        return first.is_empty() || !first.bytes().all(|b| b.is_ascii_digit());
    }
    i > start
}

fn reference<'sql>(
    tokens: &'sql Tokens<'sql>,
    table: &'sql str,
    cols: impl Iterator<Item = &'sql str>,
    i: usize,
    end: usize,
    keys: &mut Vec<Key<'sql>>,
) {
    let (to, next) = tokens.read_name(i + 1, end);
    let mut targets = tokens
        .mark(next, end, "(")
        .then(|| tokens.names(tokens.brackets(next, end).inside));
    for column in cols {
        let target = targets.as_mut().and_then(Iterator::next).unwrap_or("");
        keys.push(Key {
            from: table,
            column,
            to,
            target,
        });
    }
}

/// `status IN ('a', 'b')`, or PostgreSQL's own spelling: `status = ANY (ARRAY['a', 'b'])`
fn check(tokens: &Tokens<'_>, table: &mut Draft, part: Part) {
    let Some(at) = part
        .clone()
        .find(|&i| tokens.is(i, part.end, &["IN", "ANY"]))
    else {
        return;
    };
    let found =
        (part.start..at).find_map(|i| table.at.get(&tokens.all[i].text.to_lowercase()).copied());
    let Some(column) = found else { return };
    let values = tokens.strings(tokens.brackets(at, part.end).inside);
    if !values.is_empty() {
        table.columns[column].values = values.into();
    }
}

fn add_column<'sql>(
    tokens: &'sql Tokens<'sql>,
    table: &mut Draft,
    table_name: &'sql str,
    part: Part,
    keys: &mut Vec<Key<'sql>>,
) {
    let (start, end) = (part.start, part.end);
    let name: &str = &tokens.all[start].text;
    let mut at = start + 1;
    while at < end && !(tokens.is(at, end, AFTER_TYPE) && at > start + 1) {
        if tokens.mark(at, end, "(") {
            at = tokens.brackets(at, end).after;
        } else {
            at += 1;
        }
    }
    let typed = start + 1..at.max(start + 1).min(end);
    let mut kind = String::new();
    for t in &tokens.all[typed.clone()] {
        let quoted;
        let word: &str = if t.kind == Kind::Text {
            quoted = format!("'{}'", t.text);
            &quoted
        } else {
            &t.text
        };
        let tight = matches!(word, "(" | ")" | "," | "." | "[" | "]")
            || kind.ends_with(['(', '.', ',', '[']);
        if !kind.is_empty() && !tight {
            kind.push(' ');
        }
        kind.push_str(word);
    }
    let mut column = Column {
        name: name.to_owned(),
        kind: kind.to_lowercase(),
        pk: false,
        required: false,
        unique: false,
        values: Arc::from([]),
    };
    if !typed.is_empty() && tokens.is(typed.start, end, &["ENUM", "SET"]) {
        column.values = tokens.strings(typed.clone()).into();
        column.kind = tokens.all[typed.start].text.to_lowercase();
    }
    let place = table.columns.len();
    table.at.entry(name.to_lowercase()).or_insert(place);
    table.columns.push(column);
    let mut i = at;
    // The brackets looked at last: many CHECKs before one pair would look at it over and over.
    let mut checked = None;
    while i < end {
        if tokens.is(i, end, &["PRIMARY"]) {
            table.columns[place].pk = true;
            table.columns[place].required = true;
        } else if tokens.is(i, end, &["UNIQUE"]) {
            table.columns[place].unique = true;
        } else if tokens.is(i, end, &["NOT"]) && tokens.is(i + 1, end, &["NULL"]) {
            table.columns[place].required = true;
        } else if tokens.is(i, end, &["REFERENCES"]) {
            reference(tokens, table_name, iter::once(name), i, end, keys);
        } else if tokens.is(i, end, &["CHECK"]) {
            let inner = tokens.brackets(i, end).inside;
            if checked != Some(inner.start) {
                checked = Some(inner.start);
                check(tokens, table, inner);
            }
        }
        if tokens.mark(i, end, "(") {
            i = tokens.brackets(i, end).after;
        } else {
            i += 1;
        }
    }
}

/// Reads the statements in a text.
pub fn parse_sql(sql: &str) -> Schema {
    let tokens = Tokens::new(tokenize(sql));
    let tokens = &tokens;

    // SQL Server scripts separate statements with GO, or not at all, so also break before each CREATE and ALTER.
    let mut statements: Vec<Part> = Vec::new();
    for line_of_sql in tokens.split(0..tokens.all.len(), ";") {
        let mut from = line_of_sql.start;
        for i in line_of_sql.start + 1..line_of_sql.end {
            let breaks = (tokens.is(i, line_of_sql.end, &["CREATE"])
                && tokens.is(
                    i + 1,
                    line_of_sql.end,
                    &["TABLE", "TYPE", "UNIQUE", "INDEX", "NONCLUSTERED"],
                ))
                || (tokens.is(i, line_of_sql.end, &["ALTER"])
                    && tokens.is(i + 1, line_of_sql.end, &["TABLE"]))
                || tokens.is(i, line_of_sql.end, &["GO"]);
            if breaks {
                statements.push(from..i);
                from = i;
            }
        }
        statements.push(from..line_of_sql.end);
    }

    // The names of the tables are needed while their keys are collected, so they are kept apart from the tables.
    let mut names: Vec<&str> = Vec::new();
    let mut tables: Vec<Draft> = Vec::new();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut keys: Vec<Key<'_>> = Vec::new();
    let mut enums: HashMap<String, Arc<[String]>> = HashMap::new();

    for statement in statements {
        let end = statement.end;
        let mut i = statement.start;
        if tokens.is(i, end, &["GO"]) {
            i += 1;
        }
        if tokens.is(i, end, &["CREATE"]) {
            i += 1;
            while tokens.is(i, end, BEFORE_KIND) {
                i += 1;
            }
            if tokens.is(i, end, &["TYPE"]) {
                let (name, next) = tokens.read_name(i + 1, end);
                if tokens.is(next, end, &["AS"]) && tokens.is(next + 1, end, &["ENUM"]) {
                    enums.insert(name.to_lowercase(), tokens.strings(next..end).into());
                }
            } else if tokens.is(i, end, &["TABLE"]) {
                i += 1;
                if tokens.is(i, end, &["IF"]) {
                    i += 3;
                }
                let (name, next) = tokens.read_name(i, end);
                if !tokens.mark(next, end, "(") {
                    continue; // CREATE TABLE ... AS SELECT, or a partition
                }
                let mut table = Draft {
                    name: name.to_owned(),
                    columns: Vec::new(),
                    at: HashMap::new(),
                };
                let mut later = Vec::new();
                for item in tokens.split(tokens.brackets(next, end).inside, ",") {
                    if tokens.is(item.start, item.end, CONSTRAINTS) {
                        later.push(item);
                    } else if !constraint(tokens, &mut table, name, item.clone(), &mut keys) {
                        add_column(tokens, &mut table, name, item, &mut keys);
                    }
                }
                for item in later {
                    constraint(tokens, &mut table, name, item, &mut keys);
                }
                if let Some(&at) = by_name.get(&name.to_lowercase()) {
                    tables[at] = table;
                    names[at] = name;
                } else {
                    by_name.insert(name.to_lowercase(), tables.len());
                    tables.push(table);
                    names.push(name);
                }
            }
        } else if tokens.is(i, end, &["ALTER"]) && tokens.is(i + 1, end, &["TABLE"]) {
            i += 2;
            while tokens.is(i, end, &["ONLY", "IF", "EXISTS"]) {
                i += 1;
            }
            let (name, next) = tokens.read_name(i, end);
            let Some(&at) = by_name.get(&name.to_lowercase()) else {
                continue;
            };
            let (table, name) = (&mut tables[at], names[at]);
            for part in tokens.split(next.min(end)..end, ",") {
                let Some(add) = part.clone().find(|&j| tokens.is(j, part.end, &["ADD"])) else {
                    continue;
                };
                let mut rest = add + 1..part.end;
                if tokens.is(rest.start, rest.end, CONSTRAINTS) {
                    constraint(tokens, table, name, rest, &mut keys);
                } else {
                    if tokens.is(rest.start, rest.end, &["COLUMN"]) {
                        rest.start += 1;
                    }
                    if tokens.is(rest.start, rest.end, &["IF"]) {
                        rest.start = (rest.start + 3).min(rest.end);
                    }
                    if rest.len() > 1 && !constraint(tokens, table, name, rest.clone(), &mut keys) {
                        add_column(tokens, table, name, rest, &mut keys);
                    }
                }
            }
        }
    }

    for t in &mut tables {
        for c in &mut t.columns {
            if c.values.is_empty() {
                // The type without a schema in front, and without quotes.
                let line = c.kind.find(ask::is_line_end).unwrap_or(c.kind.len());
                let from = c.kind[..line].rfind('.').map_or(0, |d| d + 1);
                if let Some(values) = enums.get(&c.kind[from..].replace('"', "")) {
                    c.values = Arc::clone(values);
                }
            }
        }
    }

    // Keep keys whose table is here, and point those with no column at the primary key.
    let primary: Vec<Option<usize>> = tables
        .iter()
        .map(|t| t.columns.iter().position(|c| c.pk))
        .collect();
    let mut kept = Vec::new();
    for k in keys {
        let (Some(&a), Some(&b)) = (
            by_name.get(&k.from.to_lowercase()),
            by_name.get(&k.to.to_lowercase()),
        ) else {
            continue;
        };
        let (from, to) = (&tables[a], &tables[b]);
        let target = (!k.target.is_empty())
            .then(|| to.at.get(&k.target.to_lowercase()).copied())
            .flatten()
            .or(primary[b]);
        if let Some(&column) = from.at.get(&k.column.to_lowercase()) {
            kept.push(ForeignKey {
                from: from.name.clone(),
                column: from.columns[column].name.clone(),
                to: to.name.clone(),
                target: target.map_or_else(String::new, |i| to.columns[i].name.clone()),
            });
        }
    }
    Schema {
        tables: tables
            .into_iter()
            .map(|t| Table {
                name: t.name,
                columns: t.columns,
            })
            .collect(),
        keys: kept,
    }
}
