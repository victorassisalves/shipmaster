//! Item 152: the one edit Shipmaster makes to a queue file, moving one entry to the end of
//! `now` by byte position so every other byte stays, and the write of its result.
use shipmaster_core::QueueList;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::ops::Range;
use std::path::Path;
use toml_edit::{ImDocument, Item};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueMove {
    /// The new text; the old one when the entry was in `now`.
    pub text: String,
    /// Where the entry was; `None` when it was in no list.
    pub from: Option<QueueList>,
    /// Its place in `now` afterwards, from 1.
    pub position: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveError {
    NoNow,
    Unchecked(String),
}

#[derive(Debug)]
pub enum ReplaceError {
    Changed,
    Failed(String),
}

const LISTS: [(QueueList, &str); 3] = [
    (QueueList::Now, "now"),
    (QueueList::Next, "next"),
    (QueueList::Later, "later"),
];

/// One list of `[queue]`: the span of its array and of each value, with the value's text
/// when it is a string.
struct List {
    span: Range<usize>,
    items: Vec<(Range<usize>, Option<String>)>,
}

impl List {
    fn texts(&self) -> Vec<Option<String>> {
        self.items.iter().map(|(_, s)| s.clone()).collect()
    }
}

fn unchecked(why: impl Into<String>) -> MoveError {
    MoveError::Unchecked(why.into())
}

/// The three lists of `text`, `None` for a list it does not have.
fn lists(text: &str) -> Result<[Option<List>; 3], MoveError> {
    // Item 154: one line, the parser's message with no excerpt of the text.
    let doc = ImDocument::parse(text).map_err(|e| {
        let words: Vec<&str> = e.message().split_whitespace().collect();
        unchecked(format!("not TOML: {}", words.join(" ")))
    })?;
    let mut out = [None, None, None];
    let Some(queue) = doc.get("queue").and_then(Item::as_table_like) else {
        return Ok(out);
    };
    for (slot, (_, key)) in out.iter_mut().zip(LISTS) {
        let Some(item) = queue.get(key) else {
            continue;
        };
        let not_array = || unchecked(format!("queue.{key} is not an array"));
        let array = item.as_array().ok_or_else(not_array)?;
        let mut items = Vec::new();
        for value in array.iter() {
            let span = value.span().ok_or_else(not_array)?;
            items.push((span, value.as_str().map(String::from)));
        }
        let span = array.span().ok_or_else(not_array)?;
        *slot = Some(List { span, items });
    }
    Ok(out)
}

fn is_blank(c: u8) -> bool {
    c == b' ' || c == b'\t'
}

fn line_start(b: &[u8], at: usize) -> usize {
    b[..at]
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(0, |i| i + 1)
}

fn skip_blanks(b: &[u8], mut at: usize) -> usize {
    while at < b.len() && is_blank(b[at]) {
        at += 1;
    }
    at
}

/// Whether a `,` follows the value ending at `end`, past blanks, line ends and comments.
fn comma_follows(b: &[u8], mut at: usize) -> bool {
    while at < b.len() {
        match b[at] {
            b' ' | b'\t' | b'\r' | b'\n' => at += 1,
            b'#' => {
                at = b[at..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |i| at + i);
            }
            c => return c == b',',
        }
    }
    false
}

/// What the cut takes out, and what goes into `now`.
struct Cut {
    range: Range<usize>,
    /// The whole line, with a `,` after its value, and whether it has a comment.
    line: Option<(String, bool)>,
    value: String,
}

fn cut(text: &str, v: Range<usize>) -> Cut {
    let b = text.as_bytes();
    let value = text[v.clone()].to_string();
    let start = line_start(b, v.start);
    let alone_before = b[start..v.start].iter().all(|&c| is_blank(c));
    let mut at = skip_blanks(b, v.end);
    let comma = b.get(at) == Some(&b',');
    if comma {
        at = skip_blanks(b, at + 1);
    }
    let comment = b.get(at) == Some(&b'#');
    if comment {
        at = b[at..]
            .iter()
            .position(|&c| c == b'\n')
            .map_or(b.len(), |i| at + i);
    } else if b.get(at) == Some(&b'\r') {
        at += 1;
    }
    if alone_before && b.get(at) == Some(&b'\n') {
        let comma_text = if comma { "" } else { "," };
        let line = format!("{}{comma_text}{}", &text[start..v.end], &text[v.end..=at]);
        return Cut {
            range: start..at + 1,
            line: Some((line, comment)),
            value,
        };
    }
    let after = skip_blanks(b, v.end);
    if b.get(after) == Some(&b',') {
        return Cut {
            range: v.start..skip_blanks(b, after + 1),
            line: None,
            value,
        };
    }
    let mut before = v.start;
    while before > start && is_blank(b[before - 1]) {
        before -= 1;
    }
    let from = if before > start && b[before - 1] == b',' {
        before - 1
    } else {
        v.start
    };
    Cut {
        range: from..v.end,
        line: None,
        value,
    }
}

/// The edits that put `cut` at the end of `now`, in the order they are made.
fn put(text: &str, now: &List, cut: &Cut, edits: &mut Vec<(Range<usize>, String)>) {
    let b = text.as_bytes();
    let close = now.span.end - 1;
    let start = line_start(b, close);
    let alone = b[start..close].iter().all(|&c| is_blank(c));
    let last = now.items.last().map(|(span, _)| span.clone());
    let comma_of_last = |edits: &mut Vec<_>| {
        if let Some(last) = &last
            && !comma_follows(b, last.end)
        {
            edits.push((last.end..last.end, ",".to_string()));
        }
    };
    if alone {
        comma_of_last(edits);
        let entry = match &cut.line {
            Some((line, _)) => line.clone(),
            None => {
                let indent = match &last {
                    Some(l)
                        if b[line_start(b, l.start)..l.start]
                            .iter()
                            .all(|&c| is_blank(c)) =>
                    {
                        text[line_start(b, l.start)..l.start].to_string()
                    }
                    _ => format!("{}  ", &text[start..close]),
                };
                let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
                format!("{indent}{},{eol}", cut.value)
            }
        };
        edits.push((start..start, entry));
    } else if let Some((line, true)) = &cut.line {
        comma_of_last(edits);
        let line = line.trim_start_matches([' ', '\t']);
        edits.push((close..close, format!(" {line}")));
    } else if let Some(last) = last {
        edits.push((last.end..last.end, format!(", {}", cut.value)));
    } else {
        edits.push((close..close, cut.value.clone()));
    }
}

/// The text with the spans removed, to compare the bytes outside them.
fn outside(text: &str, mut spans: Vec<Range<usize>>) -> Vec<u8> {
    spans.sort_by_key(|s| s.start);
    let mut out = Vec::new();
    let mut at = 0;
    for span in spans {
        out.extend_from_slice(&text.as_bytes()[at..span.start]);
        at = span.end;
    }
    out.extend_from_slice(&text.as_bytes()[at..]);
    out
}

/// A TOML basic string of `text`.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Moves the entry `"<project> <item>"` to the end of `now`, from `next` or `later`, or adds
/// it there when it is in no list; an entry in `now` stays. Checks the result in memory.
pub fn move_to_now(text: &str, project: &str, item: &str) -> Result<QueueMove, MoveError> {
    let before = lists(text)?;
    let Some(now) = &before[0] else {
        return Err(MoveError::NoNow);
    };
    let found = before.iter().enumerate().find_map(|(list, l)| {
        let l = l.as_ref()?;
        let index = l.items.iter().position(|(_, s)| {
            s.as_deref()
                .is_some_and(|s| s.split_ascii_whitespace().eq([project, item]))
        })?;
        Some((list, index))
    });
    let position = now.items.len() + 1;
    let mut edits = Vec::new();
    let mut expected: Vec<_> = before.iter().map(|l| l.as_ref().map(List::texts)).collect();
    let from = match found {
        Some((0, index)) => {
            return Ok(QueueMove {
                text: text.to_string(),
                from: Some(QueueList::Now),
                position: index + 1,
            });
        }
        Some((list, index)) => {
            let span = before[list].as_ref().map(|l| l.items[index].0.clone());
            let taken = cut(text, span.unwrap_or_default());
            edits.push((taken.range.clone(), String::new()));
            put(text, now, &taken, &mut edits);
            let moved = expected[list].as_mut().map(|l| l.remove(index));
            if let Some(l) = expected[0].as_mut() {
                l.push(moved.flatten());
            }
            Some(list)
        }
        None => {
            let value = quoted(&format!("{project} {item}"));
            let added = Cut {
                range: 0..0,
                line: None,
                value,
            };
            put(text, now, &added, &mut edits);
            if let Some(l) = expected[0].as_mut() {
                l.push(Some(format!("{project} {item}")));
            }
            None
        }
    };
    edits.sort_by_key(|(range, _)| range.start);
    let mut new = String::with_capacity(text.len());
    let mut at = 0;
    for (range, insert) in edits {
        new.push_str(&text[at..range.start]);
        new.push_str(&insert);
        at = range.end;
    }
    new.push_str(&text[at..]);
    let after = lists(&new)?;
    let got: Vec<_> = after.iter().map(|l| l.as_ref().map(List::texts)).collect();
    if got != expected {
        return Err(unchecked(
            "its lists are not the old ones with the one entry moved",
        ));
    }
    let touched: Vec<usize> = std::iter::once(0).chain(from).collect();
    let spans = |l: &[Option<List>; 3]| -> Vec<Range<usize>> {
        touched
            .iter()
            .filter_map(|&i| l[i].as_ref().map(|l| l.span.clone()))
            .collect()
    };
    if outside(text, spans(&before)) != outside(&new, spans(&after)) {
        return Err(unchecked(
            "a byte outside the lists it moves the entry between changed",
        ));
    }
    Ok(QueueMove {
        text: new,
        from: from.map(|i| LISTS[i].0),
        position,
    })
}

/// Writes `new` over `file` by one rename, keeping its mode, unless the file no longer holds
/// `read` once `before_rename` has run. `file`: the canonical path.
pub fn replace_file(
    file: &Path,
    read: &[u8],
    new: &[u8],
    before_rename: &mut dyn FnMut(),
) -> Result<(), ReplaceError> {
    let failed = |what: String, e: std::io::Error| ReplaceError::Failed(format!("{what}: {e}"));
    let folder = file.parent().unwrap_or(Path::new("."));
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let tmp = folder.join(format!(".{name}.shipmaster-{}.tmp", std::process::id()));
    let shown = tmp.display();
    let mode = fs::metadata(file)
        .map_err(|e| failed("reading the mode failed".into(), e))?
        .permissions();
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| failed(format!("creating {shown} failed"), e))?;
    let mut steps = || {
        out.write_all(new)
            .and_then(|()| out.sync_all())
            .and_then(|()| out.set_permissions(mode.clone()))
            .map_err(|e| failed(format!("writing {shown} failed"), e))?;
        before_rename();
        let again = fs::read(file).map_err(|e| failed("reading it again failed".into(), e))?;
        if again != read {
            return Err(ReplaceError::Changed);
        }
        fs::rename(&tmp, file).map_err(|e| failed(format!("renaming {shown} failed"), e))
    };
    let result = steps();
    drop(out);
    match &result {
        Ok(()) => {
            if let Ok(dir) = File::open(folder) {
                let _ = dir.sync_all();
            }
        }
        Err(_) => {
            let _ = fs::remove_file(&tmp);
        }
    }
    result
}
