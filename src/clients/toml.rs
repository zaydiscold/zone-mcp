//! Codex's `config.toml`: zone's server is the table `[mcp_servers.zone]`.
//!
//! The file is read only to find where things are, and the edit is made to the text, like
//! `jsonc.rs` does for JSON. An entry that is there already is updated value by value, however
//! it is written (a table, dotted keys, an inline table): only `command`, `args` and
//! `ZONE_HOME` change, and the person's own keys and comments stay. A new entry goes at the
//! end as a table. A file that is not TOML is refused, never guessed at.

use super::{Launch, SERVER_NAME};
use crate::paths::ENV_HOME;

/// Deeper nesting than this is refused rather than risk the stack.
const MAX_DEPTH: usize = 128;

/// A TOML basic string.
pub fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn array(items: &[String]) -> String {
    format!("[{}]", items.iter().map(|a| string(a)).collect::<Vec<_>>().join(", "))
}

/// `ZONE_HOME = "/data"`, and the like, as the members of an inline table.
fn env_table(launch: &Launch) -> String {
    let pairs: Vec<String> = launch.env.iter().map(|(k, v)| format!("{k} = {}", string(v))).collect();
    format!("{{ {} }}", pairs.join(", "))
}

/// Zone's table.
pub fn block(launch: &Launch) -> String {
    let mut block = format!("[mcp_servers.{SERVER_NAME}]\ncommand = {}\nargs = {}\n", string(&launch.command), array(&launch.args));
    if !launch.env.is_empty() {
        block.push_str(&format!("env = {}\n", env_table(launch)));
    }
    block
}

// -------------------------------------------------------------------- finding where things are

#[derive(Debug)]
enum Kind {
    Str(String),
    Array(Vec<Node>),
    Table(Vec<Member>),
    /// A number, true, false or a date.
    Other,
}

/// A value and its byte range.
#[derive(Debug)]
struct Node {
    start: usize,
    end: usize,
    kind: Kind,
}

/// A key as written: its parts, where it begins, and where its last part begins.
#[derive(Debug)]
struct Key {
    parts: Vec<String>,
    start: usize,
    last: usize,
}

#[derive(Debug)]
struct Member {
    key: Key,
    value: Node,
}

#[derive(Debug)]
enum What {
    Header,
    Pair(Member),
}

/// A header or a `key = value`, with the lines it is on: from the start of its first line to
/// after the line break of its last.
#[derive(Debug)]
struct Statement {
    start: usize,
    end: usize,
    /// The full path: a pair's key comes after its table's name.
    path: Vec<String>,
    what: What,
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn error(&self, what: &str) -> String {
        let line = self.bytes[..self.at.min(self.bytes.len())].iter().filter(|b| **b == b'\n').count() + 1;
        format!("is not valid TOML ({what} on line {line})")
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn starts(&self, with: &str) -> bool {
        self.bytes[self.at..].starts_with(with.as_bytes())
    }

    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    fn comment(&mut self) {
        if self.peek() == Some(b'#') {
            while self.peek().is_some_and(|b| b != b'\n') {
                self.at += 1;
            }
        }
    }

    /// Whitespace, line breaks and comments, as they may stand inside an array.
    fn trivia(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.at += 1,
                Some(b'#') => self.comment(),
                _ => return,
            }
        }
    }

    /// The rest of a line after a statement: spaces, a comment, the line break.
    fn line_end(&mut self) -> Result<(), String> {
        self.spaces();
        self.comment();
        if self.peek() == Some(b'\r') {
            self.at += 1;
        }
        match self.peek() {
            None => Ok(()),
            Some(b'\n') => {
                self.at += 1;
                Ok(())
            }
            Some(_) => Err(self.error("something after the end of a value")),
        }
    }

    fn key(&mut self) -> Result<Key, String> {
        self.spaces();
        let start = self.at;
        let mut parts = Vec::new();
        loop {
            self.spaces();
            let last = self.at;
            let part = match self.peek() {
                Some(b'"' | b'\'') => self.string()?,
                _ => {
                    while self.peek().is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b >= 0x80) {
                        self.at += 1;
                    }
                    if self.at == last {
                        return Err(self.error("expected a key"));
                    }
                    self.text[last..self.at].to_string()
                }
            };
            parts.push(part);
            self.spaces();
            if self.peek() != Some(b'.') {
                return Ok(Key { parts, start, last });
            }
            self.at += 1;
        }
    }

    fn member(&mut self, depth: usize) -> Result<Member, String> {
        let key = self.key()?;
        if self.peek() != Some(b'=') {
            return Err(self.error("expected ="));
        }
        self.at += 1;
        self.spaces();
        let value = self.value(depth)?;
        Ok(Member { key, value })
    }

    fn value(&mut self, depth: usize) -> Result<Node, String> {
        if depth > MAX_DEPTH {
            return Err(self.error("nesting too deep"));
        }
        let start = self.at;
        let kind = match self.peek() {
            Some(b'"' | b'\'') => Kind::Str(self.string()?),
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.trivia();
                    if self.peek() == Some(b']') {
                        break;
                    }
                    items.push(self.value(depth + 1)?);
                    self.trivia();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b']') => {}
                        _ => return Err(self.error("expected , or ]")),
                    }
                }
                self.at += 1;
                Kind::Array(items)
            }
            Some(b'{') => {
                self.at += 1;
                let mut members = Vec::new();
                loop {
                    self.trivia();
                    if self.peek() == Some(b'}') {
                        break;
                    }
                    members.push(self.member(depth + 1)?);
                    self.trivia();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {}
                        _ => return Err(self.error("expected , or }")),
                    }
                }
                self.at += 1;
                Kind::Table(members)
            }
            _ => {
                while self.peek().is_some_and(|b| !matches!(b, b',' | b']' | b'}' | b'#' | b'\r' | b'\n')) {
                    self.at += 1;
                }
                // A date may have a space in it; the ones before a comment are not the value's.
                self.at = start + self.text[start..self.at].trim_end().len();
                if self.at == start {
                    return Err(self.error("expected a value"));
                }
                Kind::Other
            }
        };
        Ok(Node { start, end: self.at, kind })
    }

    /// Any of the four kinds of string, read back.
    fn string(&mut self) -> Result<String, String> {
        let quote = self.bytes[self.at];
        let literal = quote == b'\'';
        let triple = if literal { "'''" } else { "\"\"\"" };
        let long = self.starts(triple);
        self.at += if long { 3 } else { 1 };
        if long {
            // A line break right after the opening quotes is not part of the string.
            if self.starts("\r\n") {
                self.at += 2;
            } else if self.starts("\n") {
                self.at += 1;
            }
        }
        let mut out = String::new();
        loop {
            let Some(ch) = self.text[self.at..].chars().next() else { return Err(self.error("a string that never ends")) };
            if ch as u32 == quote as u32 {
                if !long {
                    self.at += 1;
                    return Ok(out);
                }
                let run = self.bytes[self.at..].iter().take_while(|b| **b == quote).count();
                if run >= 3 {
                    // Up to two quotes may stand right before the closing three.
                    let inside = (run - 3).min(2);
                    out.extend(std::iter::repeat_n(ch, inside));
                    self.at += inside + 3;
                    return Ok(out);
                }
                out.extend(std::iter::repeat_n(ch, run));
                self.at += run;
                continue;
            }
            if ch == '\n' && !long {
                return Err(self.error("a string that never ends"));
            }
            self.at += ch.len_utf8();
            if ch != '\\' || literal {
                out.push(ch);
                continue;
            }
            let Some(escape) = self.text[self.at..].chars().next() else { return Err(self.error("a string that never ends")) };
            self.at += escape.len_utf8();
            match escape {
                'b' => out.push('\u{8}'),
                't' => out.push('\t'),
                'n' => out.push('\n'),
                'f' => out.push('\u{c}'),
                'r' => out.push('\r'),
                'e' => out.push('\u{1b}'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'x' | 'u' | 'U' => {
                    let width = match escape {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let code = self.text.get(self.at..self.at + width).and_then(|hex| u32::from_str_radix(hex, 16).ok()).and_then(char::from_u32);
                    out.push(code.ok_or_else(|| self.error("a string with a bad escape"))?);
                    self.at += width;
                }
                // A backslash at the end of a line joins it to the next text.
                ' ' | '\t' | '\r' | '\n' if long => {
                    while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                        self.at += 1;
                    }
                }
                _ => return Err(self.error("a string with a bad escape")),
            }
        }
    }
}

fn parse(text: &str) -> Result<Vec<Statement>, String> {
    let mut parser = Parser { text, bytes: text.as_bytes(), at: if text.starts_with('\u{feff}') { 3 } else { 0 } };
    let mut statements = Vec::new();
    let mut table: Vec<String> = Vec::new();
    while parser.at < text.len() {
        let start = parser.at;
        parser.spaces();
        match parser.peek() {
            None => break,
            Some(b'#' | b'\r' | b'\n') => parser.line_end()?,
            Some(b'[') => {
                let brackets = if parser.starts("[[") { 2 } else { 1 };
                parser.at += brackets;
                let key = parser.key()?;
                if !parser.starts(&"]".repeat(brackets)) {
                    return Err(parser.error("a table name that never ends"));
                }
                parser.at += brackets;
                parser.line_end()?;
                table = key.parts;
                statements.push(Statement { start, end: parser.at, path: table.clone(), what: What::Header });
            }
            Some(_) => {
                let member = parser.member(0)?;
                parser.line_end()?;
                let path = table.iter().chain(&member.key.parts).cloned().collect();
                statements.push(Statement { start, end: parser.at, path, what: What::Pair(member) });
            }
        }
    }
    Ok(statements)
}

/// Where a value stands: on lines of its own, or inside an inline table.
#[derive(Clone, Copy)]
enum Place<'a> {
    Lines(&'a Statement),
    Inline { table: &'a Node, members: &'a [Member], index: usize },
}

/// One value in the file, with its full path. An inline table is one, and so is each value in it.
struct Leaf<'a> {
    path: Vec<String>,
    key: &'a Key,
    value: &'a Node,
    place: Place<'a>,
}

fn leaves(statements: &[Statement]) -> Vec<Leaf<'_>> {
    fn add<'a>(out: &mut Vec<Leaf<'a>>, path: Vec<String>, member: &'a Member, place: Place<'a>) {
        out.push(Leaf { path: path.clone(), key: &member.key, value: &member.value, place });
        if let Kind::Table(members) = &member.value.kind {
            for (index, inner) in members.iter().enumerate() {
                let path = path.iter().chain(&inner.key.parts).cloned().collect();
                add(out, path, inner, Place::Inline { table: &member.value, members, index });
            }
        }
    }
    let mut out = Vec::new();
    for statement in statements {
        if let What::Pair(member) = &statement.what {
            add(&mut out, statement.path.clone(), member, Place::Lines(statement));
        }
    }
    out
}

/// The path of zone's table, and of what is in it.
fn zone_path(rest: &[&str]) -> Vec<String> {
    ["mcp_servers", SERVER_NAME].iter().chain(rest).map(|s| s.to_string()).collect()
}

fn text_of(node: &Node) -> Option<&str> {
    match &node.kind {
        Kind::Str(text) => Some(text),
        _ => None,
    }
}

fn strings_of(node: &Node) -> Option<Vec<String>> {
    match &node.kind {
        Kind::Array(items) => items.iter().map(|i| text_of(i).map(str::to_string)).collect(),
        _ => None,
    }
}

// -------------------------------------------------------------------- edits, one at a time

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn splice(text: &str, start: usize, end: usize, with: &str) -> String {
    format!("{}{with}{}", &text[..start], &text[end..])
}

/// Adds `key = value` right after `leaf`, in the same table and written the same way: after
/// `mcp_servers.zone.command = ...` comes `mcp_servers.zone.args = ...`.
fn insert_beside(text: &str, leaf: &Leaf, key: &str, value: &str) -> String {
    let member = format!("{}{key} = {value}", &text[leaf.key.start..leaf.key.last]);
    match leaf.place {
        Place::Inline { .. } => splice(text, leaf.value.end, leaf.value.end, &format!(", {member}")),
        Place::Lines(statement) => {
            let indent = text[statement.start..leaf.key.start].trim_start_matches('\u{feff}');
            let nl = newline(text);
            let before = if text[..statement.end].ends_with('\n') { "" } else { nl };
            splice(text, statement.end, statement.end, &format!("{before}{indent}{member}{nl}"))
        }
    }
}

/// Adds `key = value` to an inline table.
fn insert_inside(text: &str, table: &Node, key: &str, value: &str) -> String {
    match &table.kind {
        Kind::Table(members) if !members.is_empty() => {
            let at = members[members.len() - 1].value.end;
            splice(text, at, at, &format!(", {key} = {value}"))
        }
        _ => splice(text, table.start, table.end, &format!("{{ {key} = {value} }}")),
    }
}

fn delete(text: &str, leaf: &Leaf) -> String {
    match leaf.place {
        Place::Lines(statement) => splice(text, statement.start, statement.end, ""),
        Place::Inline { members, index, .. } if index + 1 < members.len() => splice(text, leaf.key.start, members[index + 1].key.start, ""),
        Place::Inline { members, index, .. } if index > 0 => splice(text, members[index - 1].value.end, leaf.value.end, ""),
        Place::Inline { table, .. } => splice(text, table.start, table.end, "{}"),
    }
}

/// Sets `command` or `args` in the entry that is there, unless it already says so.
fn set_value(text: &str, key: &str, same: impl Fn(&Node) -> bool, value: &str) -> Result<String, String> {
    let statements = parse(text)?;
    let leaves = leaves(&statements);
    let find = |rest: &[&str]| leaves.iter().find(|leaf| leaf.path == zone_path(rest));
    Ok(match find(&[key]) {
        Some(leaf) if same(leaf.value) => text.to_string(),
        Some(leaf) => splice(text, leaf.value.start, leaf.value.end, value),
        None => insert_beside(text, find(&["command"]).ok_or("has a zone entry with no command")?, key, value),
    })
}

/// Sets one variable in the entry's `env`, or takes it out. The person's own variables stay.
fn set_env(text: &str, key: &str, value: Option<&str>) -> Result<String, String> {
    let statements = parse(text)?;
    let leaves = leaves(&statements);
    let find = |rest: &[&str]| leaves.iter().find(|leaf| leaf.path == zone_path(rest));
    let Some(value) = value else {
        return Ok(find(&["env", key]).map_or_else(|| text.to_string(), |leaf| delete(text, leaf)));
    };
    let written = string(value);
    if let Some(leaf) = find(&["env", key]) {
        return Ok(if text_of(leaf.value) == Some(value) { text.to_string() } else { splice(text, leaf.value.start, leaf.value.end, &written) });
    }
    if let Some(table) = find(&["env"]) {
        return Ok(insert_inside(text, table.value, key, &written));
    }
    let env = zone_path(&["env"]);
    if let Some(other) = leaves.iter().rev().find(|leaf| leaf.path.len() == env.len() + 1 && leaf.path.starts_with(&env)) {
        return Ok(insert_beside(text, other, key, &written));
    }
    if let Some(header) = statements.iter().find(|s| matches!(s.what, What::Header) && s.path == env) {
        let nl = newline(text);
        let before = if text[..header.end].ends_with('\n') { "" } else { nl };
        return Ok(splice(text, header.end, header.end, &format!("{before}{key} = {written}{nl}")));
    }
    let command = find(&["command"]).ok_or("has a zone entry with no command")?;
    Ok(insert_beside(text, command, "env", &format!("{{ {key} = {written} }}")))
}

/// The config without zone's entry, however it was written, and whether there was one.
pub fn without_zone(text: &str) -> Result<(String, bool), String> {
    let zone = zone_path(&[]);
    let mut text = text.to_string();
    let mut found = false;
    loop {
        let statements = parse(&text)?;
        // A table goes with everything in it, up to the last line that says something: a
        // comment after that belongs to what follows.
        if let Some(first) = statements.iter().position(|s| matches!(s.what, What::Header) && s.path.starts_with(&zone)) {
            let after = statements[first + 1..].iter().position(|s| matches!(s.what, What::Header)).map_or(statements.len(), |n| first + 1 + n);
            let mut end = statements[after - 1].end;
            while let Some(line) = text[end..].split_inclusive('\n').next().filter(|line| line.trim().is_empty()) {
                end += line.len();
            }
            text.replace_range(statements[first].start..end, "");
        } else if let Some(leaf) = leaves(&statements).iter().find(|leaf| leaf.path.starts_with(&zone)) {
            text = delete(&text, leaf);
        } else {
            break;
        }
        found = true;
    }
    if found {
        let kept = text.trim_end().len();
        // The line break of the last line stays.
        let end = text[kept..].find('\n').map_or(text.len(), |n| kept + n + 1);
        text.truncate(if kept == 0 { 0 } else { end });
    }
    Ok((text, found))
}

/// The file with zone's entry set to `launch`, or None when it already is.
pub fn with_zone(existing: &str, launch: &Launch) -> Result<Option<String>, String> {
    let statements = parse(existing)?;
    let commands = leaves(&statements).iter().filter(|leaf| leaf.path == zone_path(&["command"]) && text_of(leaf.value).is_some()).count();
    let text = if commands == 1 {
        let text = set_value(existing, "command", |node| text_of(node) == Some(&launch.command), &string(&launch.command))?;
        let mut text = set_value(&text, "args", |node| strings_of(node).as_ref() == Some(&launch.args), &array(&launch.args))?;
        if !launch.env.iter().any(|(key, _)| key == ENV_HOME) {
            text = set_env(&text, ENV_HOME, None)?;
        }
        for (key, value) in &launch.env {
            text = set_env(&text, key, Some(value))?;
        }
        text
    } else {
        // No entry, one that starts no program (a server at an address, say), or one that is
        // there twice, which Codex cannot read at all: write it fresh.
        append(&without_zone(existing)?.0, launch)?
    };
    // Whatever the shape of the file, what is written must read back as what was meant.
    match registration(&text)? {
        Some(written) if written.starts_like(launch) => Ok((text != existing).then_some(text)),
        _ => Err("has a zone entry in a form zone cannot update".to_string()),
    }
}

fn append(text: &str, launch: &Launch) -> Result<String, String> {
    let statements = parse(text)?;
    // `mcp_servers = { ... }` on one line cannot be added to from outside its braces.
    if let Some(servers) = leaves(&statements).iter().find(|leaf| leaf.path == ["mcp_servers"]) {
        let env = if launch.env.is_empty() { String::new() } else { format!(", env = {}", env_table(launch)) };
        let entry = format!("{{ command = {}, args = {}{env} }}", string(&launch.command), array(&launch.args));
        return Ok(insert_inside(text, servers.value, SERVER_NAME, &entry));
    }
    let nl = newline(text);
    let mut out = text.to_string();
    if !out.is_empty() {
        if !out.ends_with('\n') {
            out.push_str(nl);
        }
        if !out.ends_with(&format!("{nl}{nl}")) {
            out.push_str(nl);
        }
    }
    out.push_str(&block(launch).replace('\n', nl));
    Ok(out)
}

/// Zone's server as the file has it, if it is there. An entry that starts no program (one with
/// a `url`, say) has an empty command.
pub fn registration(text: &str) -> Result<Option<Launch>, String> {
    let statements = parse(text)?;
    let zone = zone_path(&[]);
    if !statements.iter().any(|s| s.path.starts_with(&zone)) && !leaves(&statements).iter().any(|leaf| leaf.path.starts_with(&zone)) {
        return Ok(None);
    }
    let leaves = leaves(&statements);
    let find = |key: &str| leaves.iter().find(|leaf| leaf.path == zone_path(&[key])).map(|leaf| leaf.value);
    let env = zone_path(&["env"]);
    Ok(Some(Launch {
        command: find("command").and_then(text_of).unwrap_or_default().to_string(),
        args: find("args").and_then(strings_of).unwrap_or_default(),
        env: leaves
            .iter()
            .filter(|leaf| leaf.path.len() == env.len() + 1 && leaf.path.starts_with(&env))
            .map(|leaf| {
                let raw = || text[leaf.value.start..leaf.value.end].to_string();
                (leaf.path[env.len()].clone(), text_of(leaf.value).map_or_else(raw, str::to_string))
            })
            .collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch() -> Launch {
        Launch { command: "/opt/zone/bin/zone".to_string(), args: vec!["mcp".to_string()], env: Vec::new() }
    }

    fn read_only() -> Launch {
        Launch { args: vec!["mcp".into(), "--read-only".into()], ..launch() }
    }

    fn at_home(launch: Launch) -> Launch {
        Launch { env: vec![("ZONE_HOME".into(), "/data".into())], ..launch }
    }

    fn set(text: &str, launch: &Launch) -> String {
        with_zone(text, launch).unwrap().unwrap_or_else(|| panic!("no change to:\n{text}"))
    }

    #[test]
    fn the_table_is_written_replaced_and_taken_out() {
        let first = set("", &launch());
        assert_eq!(first, "[mcp_servers.zone]\ncommand = \"/opt/zone/bin/zone\"\nargs = [\"mcp\"]\n");
        assert_eq!(with_zone(&first, &launch()), Ok(None));
        assert_eq!(registration(&first), Ok(Some(launch())));

        let existing = "model = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"other\"\n\n[mcp_servers.zone]\ncommand = \"/old/zone\"\nargs = [\"mcp\"]\n\n[mcp_servers.zone.env]\nZONE_HOME = \"/old\"\n\n[profiles.fast]\nmodel = \"small\"\n";
        assert_eq!(registration(existing).unwrap().unwrap().env, vec![("ZONE_HOME".to_string(), "/old".to_string())]);
        let windows = Launch {
            command: r"C:\Users\Zed\zone.exe".to_string(),
            args: vec!["mcp".into(), "--read-only".into()],
            env: vec![("ZONE_HOME".into(), r"D:\z".into())],
        };
        // Updated where it stands. Backslashes are escaped so the path survives TOML.
        let text = set(existing, &windows);
        assert_eq!(
            text,
            "model = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"other\"\n\n[mcp_servers.zone]\ncommand = \"C:\\\\Users\\\\Zed\\\\zone.exe\"\nargs = [\"mcp\", \"--read-only\"]\n\n[mcp_servers.zone.env]\nZONE_HOME = \"D:\\\\z\"\n\n[profiles.fast]\nmodel = \"small\"\n"
        );
        assert_eq!(registration(&text), Ok(Some(windows)));

        let (text, found) = without_zone(&text).unwrap();
        assert!(found);
        assert_eq!(text, "model = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"other\"\n\n[profiles.fast]\nmodel = \"small\"\n");
        assert_eq!(without_zone(&text), Ok((text.clone(), false)));
        assert_eq!(registration(&text), Ok(None));
    }

    #[test]
    fn quoted_table_names_and_literal_strings() {
        let text = "[mcp_servers.\"zone\"]\ncommand = 'C:\\zone.exe'\nargs = ['mcp']\n[mcp_servers.zoned]\ncommand = \"x\"\n";
        assert_eq!(registration(text).unwrap().unwrap().command, "C:\\zone.exe");
        let (rest, found) = without_zone(text).unwrap();
        assert!(found);
        assert_eq!(rest, "[mcp_servers.zoned]\ncommand = \"x\"\n");
        assert_eq!(string("a\u{1}b"), "\"a\\u0001b\"");
    }

    #[test]
    fn args_over_several_lines_are_read_and_kept() {
        let text = "[mcp_servers.zone]\ncommand = \"/old/zone\"\nargs = [\n  \"mcp\", # the server\n  \"--read-only\", # keep ] this\n]\n";
        assert_eq!(registration(text).unwrap().unwrap().args, ["mcp", "--read-only"]);
        // Only the command changes: the array stays as it was laid out, comments too.
        assert_eq!(set(text, &read_only()), text.replace("/old/zone", "/opt/zone/bin/zone"));
        // Different args replace the whole array, with nothing left behind.
        assert_eq!(set(text, &launch()), "[mcp_servers.zone]\ncommand = \"/opt/zone/bin/zone\"\nargs = [\"mcp\"]\n");
        assert_eq!(without_zone(text), Ok((String::new(), true)));
    }

    #[test]
    fn dotted_keys_are_updated_where_they_are() {
        let text = "mcp_servers.zone.command = \"/old/zone\"\nmcp_servers.zone.startup_timeout_sec = 20\nmodel = \"gpt\"\n";
        let now = set(text, &at_home(read_only()));
        assert_eq!(
            now,
            "mcp_servers.zone.command = \"/opt/zone/bin/zone\"\nmcp_servers.zone.env = { ZONE_HOME = \"/data\" }\nmcp_servers.zone.args = [\"mcp\", \"--read-only\"]\nmcp_servers.zone.startup_timeout_sec = 20\nmodel = \"gpt\"\n"
        );
        assert!(!now.contains("[mcp_servers"), "no second definition: {now}");
        assert_eq!(registration(&now), Ok(Some(at_home(read_only()))));
        assert_eq!(without_zone(&now), Ok(("model = \"gpt\"\n".to_string(), true)));

        // The same under the parent table, beside another server.
        let text = "[mcp_servers]\nother.command = \"x\"\nzone.command = \"/old/zone\"\nzone.args = [\"mcp\"]\n";
        assert_eq!(set(text, &launch()), text.replace("/old/zone", "/opt/zone/bin/zone"));
        assert_eq!(without_zone(text), Ok(("[mcp_servers]\nother.command = \"x\"\n".to_string(), true)));
    }

    #[test]
    fn the_persons_own_keys_and_comments_stay() {
        let text = "# servers\n[mcp_servers.zone] # mine\n# slow disk\nstartup_timeout_sec = 30\ncommand = \"/old/zone\" # by hand\nargs = [\"mcp\"]\nenabled = false\nenv = { RUST_LOG = \"debug\" }\n\n# the fast one\n[profiles.fast]\nmodel = \"small\"\n";
        let now = set(text, &at_home(launch()));
        assert_eq!(now, text.replace("/old/zone", "/opt/zone/bin/zone").replace("\"debug\" }", "\"debug\", ZONE_HOME = \"/data\" }"));
        assert_eq!(with_zone(&now, &at_home(launch())), Ok(None));
        // A data folder that is no longer set is taken out, and nothing else.
        assert_eq!(set(&now, &launch()), text.replace("/old/zone", "/opt/zone/bin/zone"));
        // Taking zone out leaves the comments around it.
        assert_eq!(without_zone(text), Ok(("# servers\n# the fast one\n[profiles.fast]\nmodel = \"small\"\n".to_string(), true)));

        // The same with the variables in a table of their own, empty or not.
        for own in ["RUST_LOG = \"debug\"\n", ""] {
            let text = format!("[mcp_servers.zone]\ncommand = \"/opt/zone/bin/zone\"\nargs = [\"mcp\"]\n[mcp_servers.zone.env]\n{own}");
            assert_eq!(set(&text, &at_home(launch())), format!("{text}ZONE_HOME = \"/data\"\n"));
        }
    }

    #[test]
    fn inline_tables_are_edited_inside_their_braces() {
        let text = "mcp_servers = { other = { command = \"x\" } }\n";
        let now = set(text, &at_home(launch()));
        assert_eq!(now, "mcp_servers = { other = { command = \"x\" }, zone = { command = \"/opt/zone/bin/zone\", args = [\"mcp\"], env = { ZONE_HOME = \"/data\" } } }\n");
        assert_eq!(without_zone(&now), Ok((text.to_string(), true)));
        assert_eq!(set("mcp_servers = {}\n", &launch()), "mcp_servers = { zone = { command = \"/opt/zone/bin/zone\", args = [\"mcp\"] } }\n");

        let text = "[mcp_servers]\nzone = { command = \"/old/zone\", tool_timeout_sec = 9 }\n";
        let now = set(text, &launch());
        assert_eq!(now, "[mcp_servers]\nzone = { command = \"/opt/zone/bin/zone\", args = [\"mcp\"], tool_timeout_sec = 9 }\n");
        assert_eq!(without_zone(&now), Ok(("[mcp_servers]\n".to_string(), true)));
    }

    #[test]
    fn entries_that_cannot_be_kept_are_written_fresh() {
        // What zone 0.1.5 made of dotted keys: two definitions. The first one's limit is the
        // one that counts, and one definition is left.
        let twice = "mcp_servers.zone.command = \"/old/zone\"\nmcp_servers.zone.args = [\"mcp\", \"--read-only\"]\n\n[mcp_servers.zone]\ncommand = \"/new/zone\"\nargs = [\"mcp\"]\n";
        assert_eq!(registration(twice).unwrap().unwrap().args, ["mcp", "--read-only"]);
        assert_eq!(set(twice, &read_only()), block(&read_only()));
        // A server at an address starts no program, and Codex refuses both in one entry.
        let remote = "[mcp_servers.zone]\nurl = \"https://example.com\"\n";
        assert_eq!(registration(remote).unwrap().unwrap().command, "");
        assert_eq!(set(remote, &launch()), block(&launch()));
    }

    #[test]
    fn what_is_not_toml_is_refused() {
        for text in ["model = \"gpt\n", "[mcp_servers.zone\n", "args = [\"mcp\"\n", "just words\n", "a = \"\\q\"\n", "a = 1 b = 2\n = 3\n x\n", "a = \n"] {
            assert!(with_zone(text, &launch()).is_err() && registration(text).is_err() && without_zone(text).is_err(), "{text}");
        }
        assert!(parse("a = 1\nb = \"x\n").unwrap_err().contains("line 2"));
        // And what is, however it is written, is not.
        let odd = "\u{feff}a = '''\n[mcp_servers.zone]\n'''\nb = \"\"\"x \\\n   y\"\"\"\"\nc = [ [1, 2], { d = 'e' }, ]\nd = 1979-05-27 07:32:00 # when\n[[list]]\n\"k.k\" . 'l' = \"\\u00e9\"\n";
        assert_eq!(registration(odd), Ok(None));
        assert_eq!(text_of(leaves(&parse(odd).unwrap())[1].value), Some("x y\""));
        assert_eq!(set(odd, &launch()), format!("{odd}\n{}", block(&launch())));
        // Windows line breaks stay Windows line breaks.
        let crlf = set("[mcp_servers.zone]\r\ncommand = \"/old\"\r\n", &launch());
        assert_eq!(crlf, "[mcp_servers.zone]\r\ncommand = \"/opt/zone/bin/zone\"\r\nargs = [\"mcp\"]\r\n");
        // A last line with no line break.
        assert_eq!(set("[mcp_servers.zone]\ncommand = \"/old\"", &launch()), block(&launch()));
    }
}
