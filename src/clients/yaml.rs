//! Editing one entry of a top-level mapping in a YAML config, as text.
//!
//! Hermes keeps its MCP servers under `mcp_servers:` in a long, commented `config.yaml`, and
//! Goose keeps its extensions under `extensions:`. Rewriting such a file through a YAML
//! library would drop every comment and reflow the rest, so this works on lines instead: it
//! finds the block under the top-level key, finds the one entry by name, and replaces,
//! inserts or removes only that entry's lines. Everything else stays byte for byte.
//!
//! Only block style is handled for the mapping that holds the entries (which is what these
//! clients write). A mapping written inline, like `mcp_servers: {a: 1}`, is refused rather
//! than guessed at.

/// A value zone writes, or reads back from its own entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Yaml {
    Str(String),
    Bool(bool),
    Int(i64),
    List(Vec<String>),
    Map(Vec<(String, String)>),
}

/// The line break the file uses.
fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// A double-quoted YAML string. JSON's escapes are a subset of YAML's.
pub fn quote(text: &str) -> String {
    serde_json::to_string(text).expect("a string always serializes")
}

fn render_field(out: &mut String, indent: &str, unit: &str, key: &str, value: &Yaml, nl: &str) {
    match value {
        Yaml::Str(s) => out.push_str(&format!("{indent}{key}: {}{nl}", quote(s))),
        Yaml::Bool(b) => out.push_str(&format!("{indent}{key}: {b}{nl}")),
        Yaml::Int(n) => out.push_str(&format!("{indent}{key}: {n}{nl}")),
        Yaml::List(items) => {
            let items: Vec<String> = items.iter().map(|i| quote(i)).collect();
            out.push_str(&format!("{indent}{key}: [{}]{nl}", items.join(", ")));
        }
        Yaml::Map(pairs) if pairs.is_empty() => out.push_str(&format!("{indent}{key}: {{}}{nl}")),
        Yaml::Map(pairs) => {
            out.push_str(&format!("{indent}{key}:{nl}"));
            for (k, v) in pairs {
                out.push_str(&format!("{indent}{unit}{k}: {}{nl}", quote(v)));
            }
        }
    }
}

/// The lines of one entry: `name:` at `indent`, then its fields one step further in.
pub fn render_entry(indent: &str, unit: &str, name: &str, fields: &[(&str, Yaml)], nl: &str) -> String {
    let mut out = format!("{indent}{name}:{nl}");
    let inner = format!("{indent}{unit}");
    for (key, value) in fields {
        render_field(&mut out, &inner, unit, key, value, nl);
    }
    out
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

fn is_blank_or_comment(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

/// The value after `key:` on a line, without a trailing comment, if the line is that key.
fn value_after_key<'a>(content: &'a str, key: &str) -> Option<&'a str> {
    let rest = [key.to_string(), format!("\"{key}\""), format!("'{key}'")].iter().find_map(|k| content.strip_prefix(k.as_str()))?;
    let rest = rest.trim_start_matches(' ').strip_prefix(':')?;
    if !(rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n'])) {
        return None;
    }
    Some(strip_comment(rest).trim())
}

/// Takes off a ` # comment`, leaving quoted strings alone.
fn strip_comment(text: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut previous = ' ';
    for (at, ch) in text.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '#' && (previous == ' ' || previous == '\t') => return &text[..at],
            None => {}
        }
        previous = ch;
    }
    text
}

/// Where things are: the top-level key's line, its block, and the entry in it.
struct Layout {
    /// Index of the `key:` line, if the key is there.
    key_line: Option<usize>,
    /// What follows `key:` on its line (empty for a block).
    inline: String,
    /// One past the block's last line that is not blank or a comment.
    content_end: usize,
    /// Indent of the entries in the block, if it has any.
    child_indent: Option<usize>,
    /// The entry's lines, if it is there.
    entry: Option<(usize, usize)>,
}

fn layout(lines: &[&str], key: &str, name: &str) -> Layout {
    let Some(key_line) = lines.iter().position(|line| !line.starts_with([' ', '\t']) && value_after_key(line, key).is_some()) else {
        return Layout { key_line: None, inline: String::new(), content_end: lines.len(), child_indent: None, entry: None };
    };
    let inline = value_after_key(lines[key_line], key).unwrap_or_default().to_string();
    // The block runs until the next line at the left margin that is not a comment.
    let mut block_end = key_line + 1;
    while block_end < lines.len() {
        let line = lines[block_end];
        if !line.trim().is_empty() && !line.starts_with([' ', '\t']) && !line.starts_with('#') {
            break;
        }
        block_end += 1;
    }
    // Blank lines and comments at the end belong to what comes next.
    let mut content_end = block_end;
    while content_end > key_line + 1 && is_blank_or_comment(lines[content_end - 1]) {
        content_end -= 1;
    }
    let child_indent = lines[key_line + 1..content_end].iter().find(|l| !is_blank_or_comment(l)).map(|l| indent_of(l));
    let entry = child_indent.and_then(|indent| {
        let start = (key_line + 1..content_end).find(|&i| {
            let line = lines[i];
            indent_of(line) == indent && value_after_key(&line[indent..], name).is_some()
        })?;
        let mut end = start + 1;
        while end < content_end && (is_blank_or_comment(lines[end]) || indent_of(lines[end]) > indent) {
            end += 1;
        }
        while end > start + 1 && is_blank_or_comment(lines[end - 1]) {
            end -= 1;
        }
        Some((start, end))
    });
    Layout { key_line: Some(key_line), inline, content_end, child_indent, entry }
}

fn is_empty_inline(value: &str) -> bool {
    matches!(value, "" | "{}" | "null" | "~")
}

/// Adds or replaces the entry `name` under the top-level `key`. Returns the new text, or
/// None when the entry is already exactly this.
pub fn set(text: &str, key: &str, name: &str, fields: &[(&str, Yaml)]) -> Result<Option<String>, String> {
    let nl = newline(text);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let found = layout(&lines, key, name);
    let Some(key_line) = found.key_line else {
        let mut out = text.to_string();
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(nl);
        }
        out.push_str(&format!("{key}:{nl}"));
        out.push_str(&render_entry("  ", "  ", name, fields, nl));
        return Ok(Some(out));
    };
    if !is_empty_inline(&found.inline) {
        return Err(format!("\"{key}\" is written on one line ({key}: {{...}}), so zone will not change it"));
    }
    let indent = found.child_indent.unwrap_or(2).max(1);
    let entry = render_entry(&" ".repeat(indent), &" ".repeat(indent.min(4)), name, fields, nl);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match found.entry {
        Some((start, end)) => {
            refuse_inline(&lines, start, key, name)?;
            if lines[start..end].concat().replace("\r\n", "\n") == entry.replace("\r\n", "\n") {
                return Ok(None);
            }
            out.splice(start..end, [entry]);
        }
        None => {
            if !found.inline.is_empty() {
                out[key_line] = format!("{key}:{nl}");
            }
            let at = found.content_end;
            if at > 0 && !out[at - 1].ends_with('\n') {
                out[at - 1].push_str(nl);
            }
            out.insert(at, entry);
        }
    }
    Ok(Some(out.concat()))
}

/// An entry written on one line, `zone: {command: ...}`, may hold limits this file does not
/// read, so it is left to the person.
fn refuse_inline(lines: &[&str], start: usize, key: &str, name: &str) -> Result<(), String> {
    let value = value_after_key(lines[start].trim_start_matches(' '), name).unwrap_or_default();
    if is_empty_inline(value) { Ok(()) } else { Err(format!("\"{name}\" under \"{key}\" is written on one line, so zone will not change it")) }
}

/// One field of an entry and the lines it is on.
struct Field {
    name: String,
    start: usize,
    end: usize,
}

/// A list's items may stand at the same indent as the key they belong to.
fn is_item(content: &str) -> bool {
    content.starts_with("- ") || content.trim_end() == "-"
}

/// The entry's fields with their lines, and their indent. Comments and blank lines after a
/// field belong to what comes next.
fn field_lines(lines: &[&str], start: usize, end: usize) -> Option<(usize, Vec<Field>)> {
    let indent = lines[start + 1..end].iter().find(|l| !is_blank_or_comment(l)).map(|l| indent_of(l))?;
    let mut fields: Vec<Field> = Vec::new();
    for (at, line) in lines.iter().enumerate().take(end).skip(start + 1) {
        if is_blank_or_comment(line) {
            continue;
        }
        let content = &line[indent_of(line)..];
        if indent_of(line) == indent
            && !is_item(content)
            && let Some((name, _)) = content.split_once(':')
        {
            fields.push(Field { name: scalar(name), start: at, end: at + 1 });
        } else if let Some(field) = fields.last_mut() {
            field.end = at + 1;
        }
    }
    Some((indent, fields))
}

/// Puts `new` in place of lines `start..end`.
fn splice(lines: &[&str], start: usize, end: usize, new: &str, nl: &str) -> String {
    let mut out = lines[..start].concat();
    if !new.is_empty() && !out.is_empty() && !out.ends_with('\n') {
        out.push_str(nl);
    }
    out.push_str(new);
    out.push_str(&lines[end..].concat());
    out
}

/// What an update changes in an entry that is there already.
pub struct Update<'a> {
    /// The fields the entry needs. One that is there keeps its value, unless it is in `own`.
    pub fields: &'a [(&'a str, Yaml)],
    /// The fields that are zone's to set.
    pub own: &'a [&'a str],
    /// The field with the variables, and the one variable in it that is zone's to set.
    pub env_key: &'a str,
    pub variable: &'a str,
}

/// Changes only what is zone's in the entry `name` under `key`. Every other line of it stays
/// byte for byte: the person's own fields, whatever is nested in them, and comments. Returns
/// None when nothing changes.
pub fn update(text: &str, key: &str, name: &str, update: &Update) -> Result<Option<String>, String> {
    let nl = newline(text);
    let mut now = text.to_string();
    for (field, value) in update.fields {
        let lines: Vec<&str> = now.split_inclusive('\n').collect();
        let (start, end) = layout(&lines, key, name).entry.ok_or("zone's entry could not be found")?;
        refuse_inline(&lines, start, key, name)?;
        let (indent, found) = field_lines(&lines, start, end).ok_or("zone's entry is empty")?;
        let pad = " ".repeat(indent);
        let unit = " ".repeat(indent.saturating_sub(indent_of(lines[start])).clamp(1, 4));
        let render = |value: &Yaml| {
            let mut out = String::new();
            render_field(&mut out, &pad, &unit, field, value, nl);
            out
        };
        let there = found.iter().find(|f| f.name == *field);
        let changed = if *field == update.env_key {
            change_variable(&lines, there, update.variable, value, end, nl, &render)?
        } else {
            let same = |f: &Field| get(&now, key, name).unwrap_or_default().iter().any(|(k, v)| *k == f.name && v == value);
            match there {
                Some(f) if !update.own.contains(field) || same(f) => None,
                Some(f) => Some(splice(&lines, f.start, f.end, &render(value), nl)),
                None => Some(splice(&lines, end, end, &render(value), nl)),
            }
        };
        if let Some(changed) = changed {
            now = changed;
        }
    }
    Ok((now != text).then_some(now))
}

/// Sets `variable` as it is in `wanted`, or takes it out when it is not there.
fn change_variable(lines: &[&str], there: Option<&Field>, variable: &str, wanted: &Yaml, end: usize, nl: &str, render: &dyn Fn(&Yaml) -> String) -> Result<Option<String>, String> {
    let Yaml::Map(wanted_pairs) = wanted else { return Err("variables are a mapping".to_string()) };
    let value = wanted_pairs.iter().find(|(k, _)| k == variable).map(|(_, v)| v.as_str());
    let Some(field) = there else {
        return Ok(Some(splice(lines, end, end, &render(wanted), nl)));
    };
    let first = lines[field.start].trim();
    let on_line = strip_comment(first.split_once(':').map_or("", |(_, v)| v)).trim();
    let children: Vec<usize> = (field.start + 1..field.end).filter(|&i| !is_blank_or_comment(lines[i])).collect();
    if on_line.is_empty() && !children.is_empty() {
        let indent = indent_of(lines[children[0]]);
        let mine = children.iter().copied().find(|&i| indent_of(lines[i]) == indent && value_after_key(&lines[i][indent..], variable).is_some());
        let line = value.map(|v| format!("{}{variable}: {}{nl}", " ".repeat(indent), quote(v)));
        return Ok(match (mine, line) {
            (Some(at), Some(_)) if value_after_key(&lines[at][indent..], variable).map(scalar).as_deref() == value => None,
            (Some(at), Some(line)) => Some(splice(lines, at, at + 1, &line, nl)),
            (None, Some(line)) => Some(splice(lines, field.end, field.end, &line, nl)),
            // The last one: an empty mapping is written as one, never as a bare key.
            (Some(_), None) if children.len() == 1 => Some(splice(lines, field.start, field.end, &render(&Yaml::Map(Vec::new())), nl)),
            (Some(at), None) => Some(splice(lines, at, at + 1, "", nl)),
            (None, None) => None,
        });
    }
    let mut pairs = match flow_value(&joined(lines, field)) {
        Some(Yaml::Map(pairs)) => pairs,
        None if is_empty_inline(on_line) => Vec::new(),
        // A reference to variables kept elsewhere, for one.
        _ if value.is_none() => return Ok(None),
        _ => return Err("the variables in zone's entry are written in a way zone does not read, so it will not change them".to_string()),
    };
    if pairs.iter().find(|(k, _)| k == variable).map(|(_, v)| v.as_str()) == value {
        return Ok(None);
    }
    pairs.retain(|(k, _)| k != variable);
    pairs.extend(value.map(|v| (variable.to_string(), v.to_string())));
    Ok(Some(splice(lines, field.start, field.end, &render(&Yaml::Map(pairs)), nl)))
}

/// A field's value as one line of text, for one written as `[a,` with the rest below.
fn joined(lines: &[&str], field: &Field) -> String {
    let mut out = String::new();
    for (at, line) in lines[field.start..field.end].iter().enumerate() {
        let part = if at == 0 { line.split_once(':').map_or("", |(_, v)| v) } else { line };
        out.push_str(strip_comment(part).trim());
        out.push(' ');
    }
    out.trim().to_string()
}

/// `[a, b]` or `{a: 1}`.
fn flow_value(text: &str) -> Option<Yaml> {
    if let Some(inner) = text.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
        return Some(Yaml::List(split_flow(inner).iter().map(|s| scalar(s)).collect()));
    }
    let inner = text.strip_prefix('{').and_then(|v| v.strip_suffix('}'))?;
    Some(Yaml::Map(split_flow(inner).iter().filter_map(|p| p.split_once(':').map(|(k, v)| (scalar(k), scalar(v)))).collect()))
}

/// Takes out the entry `name` under `key`. Returns the new text, or None when it is not there.
/// When it was the only entry, the key is left as `key: {}`, which every reader takes as an
/// empty mapping (a bare `key:` would read as null).
pub fn remove(text: &str, key: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let found = layout(&lines, key, name);
    let (start, end) = found.entry?;
    let key_line = found.key_line?;
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out.drain(start..end);
    let others = out[key_line + 1..found.content_end - (end - start)].iter().any(|l| !is_blank_or_comment(l));
    if !others {
        out[key_line] = format!("{key}: {{}}{}", newline(text));
    }
    Some(out.concat())
}

/// Reads a scalar: quoted or plain.
fn scalar(text: &str) -> String {
    let text = text.trim();
    if text.starts_with('"')
        && let Ok(s) = serde_json::from_str::<String>(text)
    {
        return s;
    }
    if let Some(inner) = text.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        return inner.replace("''", "'");
    }
    text.to_string()
}

/// Splits `a, "b, c", 'd'` at the commas outside quotes.
fn split_flow(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        match quote {
            Some('"') if escaped => escaped = false,
            Some('"') if ch == '\\' => escaped = true,
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == ',' => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            None => {}
        }
        current.push(ch);
    }
    parts.push(current);
    parts.into_iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

/// The fields of the entry `name` under `key`, read back. Lists and maps may be written in
/// either flow or block style.
pub fn get(text: &str, key: &str, name: &str) -> Option<Vec<(String, Yaml)>> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (start, end) = layout(&lines, key, name).entry?;
    let (_, fields) = field_lines(&lines, start, end)?;
    Some(fields.into_iter().map(|field| (field.name.clone(), read_field(&lines, &field))).collect())
}

fn read_field(lines: &[&str], field: &Field) -> Yaml {
    let value = strip_comment(lines[field.start].split_once(':').map_or("", |(_, v)| v)).trim();
    if value.starts_with(['[', '{'])
        && let Some(flow) = flow_value(&joined(lines, field))
    {
        return flow;
    }
    if value.is_empty() {
        // A block list or mapping on the lines below.
        let mut items = Vec::new();
        let mut pairs = Vec::new();
        for line in lines[field.start + 1..field.end].iter().filter(|l| !is_blank_or_comment(l)) {
            let inner = line.trim();
            if let Some(item) = inner.strip_prefix("- ") {
                items.push(scalar(strip_comment(item)));
            } else if let Some((k, v)) = inner.split_once(':') {
                pairs.push((scalar(k), scalar(strip_comment(v))));
            }
        }
        return if items.is_empty() { Yaml::Map(pairs) } else { Yaml::List(items) };
    }
    match value {
        "true" | "false" => Yaml::Bool(value == "true"),
        _ => value.parse().map_or_else(|_| Yaml::Str(scalar(value)), Yaml::Int),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> Vec<(&'static str, Yaml)> {
        vec![
            ("command", Yaml::Str("/opt/zone".into())),
            ("args", Yaml::List(vec!["mcp".into()])),
            ("env", Yaml::Map(vec![("ZONE_HOME".into(), "/tmp/z one".into())])),
        ]
    }

    const HERMES: &str = "\
model:
  default: some-model # the usual one
# Servers the agent can use.
mcp_servers:
  files:
    command: npx
    args:
      - -y
      - files
    env:
      TOKEN: secret-value
    enabled: true
  web:
    url: http://127.0.0.1:9000/mcp
    timeout: 30

# Voice settings.
voice:
  enabled: false
";

    #[test]
    fn an_entry_is_added_and_removed_leaving_every_other_byte() {
        let added = set(HERMES, "mcp_servers", "zone", &fields()).unwrap().unwrap();
        assert_eq!(
            added,
            HERMES.replace(
                "    timeout: 30\n",
                "    timeout: 30\n  zone:\n    command: \"/opt/zone\"\n    args: [\"mcp\"]\n    env:\n      ZONE_HOME: \"/tmp/z one\"\n"
            )
        );
        // Again: nothing to do.
        assert_eq!(set(&added, "mcp_servers", "zone", &fields()).unwrap(), None);
        let read = get(&added, "mcp_servers", "zone").unwrap();
        assert_eq!(read[0], ("command".to_string(), Yaml::Str("/opt/zone".into())));
        assert_eq!(read[1], ("args".to_string(), Yaml::List(vec!["mcp".into()])));
        assert_eq!(read[2], ("env".to_string(), Yaml::Map(vec![("ZONE_HOME".into(), "/tmp/z one".into())])));
        // Other entries read back too, in block style.
        let files = get(HERMES, "mcp_servers", "files").unwrap();
        assert_eq!(files[1], ("args".to_string(), Yaml::List(vec!["-y".into(), "files".into()])));
        assert_eq!(files[3], ("enabled".to_string(), Yaml::Bool(true)));

        assert_eq!(remove(&added, "mcp_servers", "zone").unwrap(), HERMES);
        assert_eq!(remove(HERMES, "mcp_servers", "zone"), None);
    }

    #[test]
    fn a_changed_entry_is_replaced_in_place() {
        let first = set(HERMES, "mcp_servers", "zone", &fields()).unwrap().unwrap();
        let moved = first.replace("mcp_servers:\n  files:", "mcp_servers:\n  zone:\n    command: /old/zone # an old copy\n    args: [mcp]\n\n  files:");
        let moved = moved.replacen("  zone:\n    command: \"/opt/zone\"\n    args: [\"mcp\"]\n    env:\n      ZONE_HOME: \"/tmp/z one\"\n", "", 1);
        assert_eq!(get(&moved, "mcp_servers", "zone").unwrap()[0].1, Yaml::Str("/old/zone".into()));
        let updated = set(&moved, "mcp_servers", "zone", &fields()).unwrap().unwrap();
        assert!(updated.starts_with("model:\n  default: some-model # the usual one\n# Servers the agent can use.\nmcp_servers:\n  zone:\n    command: \"/opt/zone\""), "{updated}");
        // The blank line after the old entry stays where it was.
        assert!(updated.contains("ZONE_HOME: \"/tmp/z one\"\n\n  files:"), "{updated}");
        assert_eq!(updated.matches("zone:").count(), 1);
    }

    #[test]
    fn missing_empty_and_inline_keys() {
        // No key at all: it is added at the end.
        let text = set("model: x", "mcp_servers", "zone", &fields()).unwrap().unwrap();
        assert!(text.starts_with("model: x\nmcp_servers:\n  zone:\n    command: \"/opt/zone\"\n"), "{text}");
        assert_eq!(remove(&text, "mcp_servers", "zone").unwrap(), "model: x\nmcp_servers: {}\n");
        assert!(set("", "extensions", "zone", &fields()).unwrap().unwrap().starts_with("extensions:\n  zone:\n"));
        // An empty mapping written inline becomes a block.
        for empty in ["mcp_servers: {}\nnext: 1\n", "mcp_servers:\nnext: 1\n", "mcp_servers: ~ # none\nnext: 1\n"] {
            let text = set(empty, "mcp_servers", "zone", &fields()).unwrap().unwrap();
            assert!(text.starts_with("mcp_servers:\n  zone:\n    command:"), "{text}");
            assert!(text.ends_with("next: 1\n"), "{text}");
        }
        // A mapping written inline with things in it is left alone.
        assert!(set("mcp_servers: {a: 1}\n", "mcp_servers", "zone", &fields()).is_err());
        // A key that only starts the same is another key.
        let text = set("mcp_servers_old:\n  zone: 1\n", "mcp_servers", "zone", &fields()).unwrap().unwrap();
        assert!(text.starts_with("mcp_servers_old:\n  zone: 1\nmcp_servers:\n  zone:\n"), "{text}");
    }

    #[test]
    fn four_space_files_and_windows_line_ends() {
        let text = "extensions:\r\n    developer:\r\n        enabled: true\r\n";
        let added = set(text, "extensions", "zone", &[("enabled", Yaml::Bool(true)), ("timeout", Yaml::Int(300)), ("envs", Yaml::Map(vec![]))]).unwrap().unwrap();
        assert_eq!(added, "extensions:\r\n    developer:\r\n        enabled: true\r\n    zone:\r\n        enabled: true\r\n        timeout: 300\r\n        envs: {}\r\n");
        let read = get(&added, "extensions", "zone").unwrap();
        assert_eq!(read, vec![("enabled".into(), Yaml::Bool(true)), ("timeout".into(), Yaml::Int(300)), ("envs".into(), Yaml::Map(vec![]))]);
        assert_eq!(remove(&added, "extensions", "zone").unwrap(), text);
    }

    #[test]
    fn quoting_survives_odd_paths() {
        let odd = vec![("command", Yaml::Str("C:\\Users\\Zed \"Z\"\\zone.exe".into())), ("args", Yaml::List(vec!["mcp".into(), "a, b".into()]))];
        let text = set("", "mcp_servers", "zone", &odd).unwrap().unwrap();
        let read = get(&text, "mcp_servers", "zone").unwrap();
        assert_eq!(read[0].1, Yaml::Str("C:\\Users\\Zed \"Z\"\\zone.exe".into()));
        assert_eq!(read[1].1, Yaml::List(vec!["mcp".into(), "a, b".into()]));
        assert_eq!(scalar("'it''s'"), "it's");
        assert_eq!(strip_comment("\"a # b\" # c"), "\"a # b\" ");
    }

    fn change(text: &str, home: Option<&str>) -> Result<Option<String>, String> {
        let env = home.map(|h| ("ZONE_HOME".to_string(), h.to_string())).into_iter().collect::<Vec<_>>();
        let mut fields = vec![("command", Yaml::Str("/new/zone".into())), ("args", Yaml::List(vec!["mcp".into(), "--read-only".into()]))];
        // As for Hermes: no variables, no field for them unless the entry has one.
        if !env.is_empty() || get(text, "mcp_servers", "zone").unwrap().iter().any(|(k, _)| k == "env") {
            fields.push(("env", Yaml::Map(env)));
        }
        update(text, "mcp_servers", "zone", &Update { fields: &fields, own: &["command", "args"], env_key: "env", variable: "ZONE_HOME" })
    }

    /// Lists at the key's own indent are how many YAML writers put them. A limit in one counts.
    #[test]
    fn a_list_at_the_keys_indent_is_read() {
        let text = "mcp_servers:\n  zone:\n    args:\n    - mcp\n    - --read-only\n    command: /old/zone\n";
        let read = get(text, "mcp_servers", "zone").unwrap();
        assert_eq!(read, vec![("args".into(), Yaml::List(vec!["mcp".into(), "--read-only".into()])), ("command".into(), Yaml::Str("/old/zone".into()))]);
        assert_eq!(change(text, None).unwrap().unwrap(), text.replace("/old/zone", "\"/new/zone\""));
        let wrapped = "mcp_servers:\n  zone:\n    command: /old/zone\n    args: [mcp, # the server\n      --read-only]\n";
        assert_eq!(get(wrapped, "mcp_servers", "zone").unwrap()[1].1, Yaml::List(vec!["mcp".into(), "--read-only".into()]));
    }

    #[test]
    fn an_update_leaves_every_other_line_of_the_entry() {
        let text = "mcp_servers:\n  zone:\n    # mine\n    command: /old/zone\n    args: [mcp]\n    tools:\n      include:\n        - list_items # only this\n      prompts: false\n    timeout: 1.5\n    <<: *shared\n    env:\n      PORT: 0080\n      ZONE_HOME: /old\n\n  files:\n    command: npx\n";
        let after = change(text, Some("/data")).unwrap().unwrap();
        assert_eq!(after, text.replace("/old/zone", "\"/new/zone\"").replace("[mcp]", "[\"mcp\", \"--read-only\"]").replace("ZONE_HOME: /old", "ZONE_HOME: \"/data\""));
        assert_eq!(change(&after, Some("/data")).unwrap(), None);
        // Without a data folder, only that variable goes.
        assert_eq!(change(&after, None).unwrap().unwrap(), after.replace("      ZONE_HOME: \"/data\"\n", ""));
        // The file's last line has no line break, and neither variables nor arguments are there.
        let bare = change("mcp_servers:\n  zone:\n    command: /old/zone", Some("/data")).unwrap().unwrap();
        assert_eq!(bare, "mcp_servers:\n  zone:\n    command: \"/new/zone\"\n    args: [\"mcp\", \"--read-only\"]\n    env:\n      ZONE_HOME: \"/data\"\n");
        assert!(change(&bare, None).unwrap().unwrap().ends_with("    env: {}\n"));
        let flow = "mcp_servers:\n  zone:\n    command: /old/zone\n    env: {A: b}\n";
        assert!(change(flow, Some("/data")).unwrap().unwrap().contains("    env:\n      A: \"b\"\n      ZONE_HOME: \"/data\"\n"));
        let windows = change(&text.replace('\n', "\r\n"), Some("/data")).unwrap().unwrap();
        assert_eq!(windows, change(text, Some("/data")).unwrap().unwrap().replace('\n', "\r\n"));
    }

    #[test]
    fn what_cannot_be_read_is_refused() {
        let inline = "mcp_servers:\n  zone: {command: /old/zone, args: [mcp, --read-only]}\n";
        assert!(set(inline, "mcp_servers", "zone", &fields()).unwrap_err().contains("one line"));
        let elsewhere = "mcp_servers:\n  zone:\n    command: /old/zone\n    env: *shared\n";
        assert!(change(elsewhere, Some("/data")).is_err());
        assert!(change(elsewhere, None).unwrap().unwrap().contains("env: *shared\n"));
    }
}
