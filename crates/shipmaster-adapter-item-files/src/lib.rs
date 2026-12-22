//! Adapter: items as Markdown files under `docs/items` (ADR-010), behind the
//! core's `ItemSource` port, and the TOML queue file behind its `QueueSource` port
//! (item 024).
#![forbid(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    reason = "product code returns an error and never panics; tests may (item 075)"
)]

use shipmaster_core::{
    Areas, CardSource, DiscoveryCard, ItemError, ItemSource, ItemSpec, Lane, ReadyFacts,
    ReleaseTag, ReportedAt, ShippedFix,
};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const ITEMS_DIR: &str = "docs/items";

pub struct ItemFiles {
    project: PathBuf,
}
impl ItemFiles {
    pub fn new(project: &Path) -> ItemFiles {
        Self {
            project: project.to_owned(),
        }
    }

    /// The one file `docs/items/item-<id>-*.md`, as a path relative to the project.
    fn find(&self, id: &str) -> Result<String, ItemError> {
        let not_found = || ItemError::NotFound { item: id.into() };
        let entries = match std::fs::read_dir(self.project.join(ITEMS_DIR)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Err(not_found()),
            Err(e) => {
                return Err(ItemError::Unreadable {
                    path: ITEMS_DIR.into(),
                    detail: e.to_string(),
                });
            }
        };
        let prefix = format!("item-{id}-");
        let mut paths: Vec<String> = entries
            .filter_map(Result::ok)
            // Item 135: the name first; only a file whose name fits is asked about.
            .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry)))
            .filter(|(name, _)| name.starts_with(&prefix) && name.ends_with(".md"))
            .filter(|(_, entry)| entry.path().is_file())
            .map(|(name, _)| format!("{ITEMS_DIR}/{name}"))
            .collect();
        paths.sort();
        match paths.len() {
            0 => Err(not_found()),
            1 => Ok(paths.remove(0)),
            _ => Err(ItemError::Ambiguous {
                item: id.into(),
                paths,
            }),
        }
    }
}

fn is_path(item: &str) -> bool {
    item.contains('/') || item.ends_with(".md")
}

/// The part of the file name between `item-` and the next `-`, or the file name without `.md`.
fn id_of(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem = name.strip_suffix(".md").unwrap_or(&name);
    stem.strip_prefix("item-")
        .and_then(|rest| rest.split_once('-'))
        .map(|(id, _)| id)
        .filter(|id| !id.is_empty())
        .unwrap_or(stem)
        .to_owned()
}

/// A fence's character and length: up to three spaces of indent, then a run of three or
/// more backticks or tildes (CommonMark). Returns the run and what follows it.
fn fence_run(line: &str) -> Option<(char, usize, &str)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let ch = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let len = rest.len() - rest.trim_start_matches(ch).len();
    (len >= 3).then(|| (ch, len, &rest[len..]))
}

/// Tracks whether a line is inside a code fence. A fence closes only with a line of the
/// same character, at least as long, with nothing after it but spaces.
#[derive(Default)]
struct Fences {
    open: Option<(char, usize)>,
}
impl Fences {
    /// Feeds one line; true when the line is part of a fence (an opener, its content or
    /// its closer), so it is never a heading or a `Lane:` line.
    fn fenced(&mut self, line: &str) -> bool {
        match self.open {
            Some((ch, len)) => {
                if let Some((c, l, after)) = fence_run(line)
                    && c == ch
                    && l >= len
                    && after.trim_matches(' ').is_empty()
                {
                    self.open = None;
                }
                true
            }
            None => match fence_run(line) {
                Some(('`', _, info)) if info.contains('`') => false,
                Some((ch, len, _)) => {
                    self.open = Some((ch, len));
                    true
                }
                None => false,
            },
        }
    }
}

fn parse(id: &str, text: &str) -> Result<ItemSpec, String> {
    let title = text
        .lines()
        .find_map(|line| line.strip_prefix("# "))
        .ok_or("no `# ` title line")?
        .trim();
    let prefixed = title
        .strip_prefix(&format!("Item {id}: "))
        .filter(|rest| !rest.trim().is_empty());
    let title_prefix = prefixed.is_some();
    let title = prefixed.unwrap_or(title);

    let mut lane = Lane::Behavior;
    let mut lane_line = false;
    let mut fences = Fences::default();
    for line in text.lines() {
        if fences.fenced(line) {
            continue;
        }
        if line.starts_with("## ") {
            break;
        }
        if let Some(value) = line.strip_prefix("Lane:") {
            lane = match value.trim().to_ascii_lowercase().as_str() {
                "behavior" => Lane::Behavior,
                "mechanical" => Lane::Mechanical,
                other => {
                    return Err(format!("lane `{other}` is neither behavior nor mechanical"));
                }
            };
            lane_line = true;
            break;
        }
    }

    let mut interface: Option<Vec<&str>> = None;
    let mut fences = Fences::default();
    for line in text.lines() {
        if !fences.fenced(line) && line.starts_with("## ") {
            if interface.is_some() {
                break;
            }
            if line.starts_with("## Frozen interface") {
                interface = Some(Vec::new());
                continue;
            }
        }
        if let Some(section) = interface.as_mut() {
            section.push(line);
        }
    }
    let interface = interface.map(|lines| lines.join("\n").trim().to_owned());
    let (areas, area_names) = areas(text)?;
    let shipped_fix = shipped_fix(text, lane)?;
    let (card, parts) = card(text);
    let (choices, fill_markers, gate_section, gate) = ready::facts(text);
    let facts = ReadyFacts {
        title_prefix,
        lane_line,
        area_names,
        process: parts.process,
        criteria_numbers: parts.criteria_numbers,
        choices,
        fill_markers,
        gate_section,
        gate,
        source: parts.source,
    };
    let spec = ItemSpec::new(id, title, lane, interface.as_deref())
        .with_areas(areas)
        .with_card(card)
        .with_ready_facts(facts);
    Ok(match shipped_fix {
        Some(fix) => spec.with_shipped_fix(fix),
        None => spec,
    })
}

/// Where the card reader is: before, inside or after a section.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    NotSeen,
    Inside,
    Ended,
}

/// Item 052: the line is the heading `heading`, alone or followed by a space, trailing
/// spaces and tabs removed.
fn is_heading(line: &str, heading: &str) -> bool {
    let line = line.trim_end_matches([' ', '\t']);
    line.strip_prefix(heading)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

/// Item 052: the line starts with `label` and the next character is not an ASCII letter or
/// digit; returns its text on the line (after the first `:` when there is one).
fn bullet_text<'a>(line: &'a str, label: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(label)?;
    if rest
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(rest.split_once(':').map_or(rest, |(_, after)| after))
}

/// Item 102: the number at the start of `line`, 1 to 3 ASCII digits and at most one ASCII
/// lowercase letter, and what follows it. The form of a criterion's and a choice's number.
fn number_of(line: &str) -> Option<(&str, &str)> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if !(1..=3).contains(&digits) {
        return None;
    }
    let letter = line[digits..]
        .chars()
        .next()
        .filter(char::is_ascii_lowercase)
        .map_or(0, char::len_utf8);
    Some(line.split_at(digits + letter))
}

/// Item 052: a number (`number_of`), `. `, then a character that is not a space. Returns the
/// number.
fn criterion_number(line: &str) -> Option<&str> {
    let (number, rest) = number_of(line)?;
    rest.strip_prefix(". ")
        .and_then(|after| after.chars().next())
        .is_some_and(|c| c != ' ')
        .then_some(number)
}

fn has_text(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

/// Item 102: what the card's reader finds beside item 052's card.
struct CardParts {
    process: bool,
    source: Option<CardSource>,
    criteria_numbers: Vec<String>,
}

/// A bullet of the discovery card whose text may go on over indented lines.
#[derive(Clone, Copy)]
enum Bullet {
    Problem,
    Signal,
    Process,
}

/// Item 102: a `- Source:` line's url and label; `None` when it has no url.
fn source(value: &str) -> Option<CardSource> {
    let (label, url) = value.rsplit_once(" | ").unwrap_or(("", value));
    let (label, url) = (label.trim(), url.trim());
    (!url.is_empty()).then(|| CardSource {
        url: url.to_owned(),
        label: (!label.is_empty()).then(|| label.to_owned()),
    })
}

/// Item 052: the discovery card, by the rule of the item's Behavior, and item 102's parts
/// read with it. Never refuses.
fn card(text: &str) -> (DiscoveryCard, CardParts) {
    const PROBLEM: &str = "- Problem";
    const SIGNAL: &str = "- Success signal";
    const PROCESS: &str = "- Process";
    let mut card_section = Section::NotSeen;
    let mut criteria_section = Section::NotSeen;
    let (mut problem, mut signal, mut criteria) = (false, false, 0u32);
    let mut parts = CardParts {
        process: false,
        source: None,
        criteria_numbers: Vec::new(),
    };
    // The bullet whose text continues on the following indented lines.
    let mut bullet: Option<Bullet> = None;
    let mut fences = Fences::default();
    for line in text.lines() {
        if fences.fenced(line) {
            bullet = None;
            continue;
        }
        if line.starts_with("## ") {
            bullet = None;
            for (section, heading) in [
                (&mut card_section, "## Discovery card"),
                (&mut criteria_section, "## Acceptance criteria"),
            ] {
                *section = match *section {
                    Section::Inside => Section::Ended,
                    Section::NotSeen if is_heading(line, heading) => Section::Inside,
                    other => other,
                };
            }
            continue;
        }
        if card_section == Section::Inside {
            let continues =
                (line.starts_with(' ') || line.starts_with('\t')) && !line.trim().is_empty();
            let mut mark = |kind: Bullet, rest: &str| {
                if has_text(rest) {
                    match kind {
                        Bullet::Problem => problem = true,
                        Bullet::Signal => signal = true,
                        Bullet::Process => parts.process = true,
                    }
                }
            };
            match bullet {
                Some(kind) if continues => mark(kind, line),
                _ => {
                    bullet = None;
                    for (label, kind) in [
                        (PROBLEM, Bullet::Problem),
                        (SIGNAL, Bullet::Signal),
                        (PROCESS, Bullet::Process),
                    ] {
                        if let Some(rest) = bullet_text(line, label) {
                            mark(kind, rest);
                            bullet = Some(kind);
                            break;
                        }
                    }
                    if parts.source.is_none()
                        && let Some(value) = line.strip_prefix("- Source:")
                    {
                        parts.source = source(value);
                    }
                }
            }
        }
        if criteria_section == Section::Inside
            && let Some(number) = criterion_number(line)
        {
            criteria = criteria.saturating_add(1);
            parts.criteria_numbers.push(number.to_owned());
        }
    }
    (
        DiscoveryCard::new(card_section != Section::NotSeen, problem, signal, criteria),
        parts,
    )
}

/// Item 040: the header's `Fixes release:` and `Reported at:` lines, by the `Area:` rules
/// for position, fences and the byte order mark. A `Fixes release:` line makes the item a
/// fix of a shipped release (`unknown`, in any ASCII case, for a release not known).
fn shipped_fix(text: &str, lane: Lane) -> Result<Option<ShippedFix>, String> {
    const RELEASE: &str = "Fixes release:";
    const REPORTED: &str = "Reported at:";
    // Each: the line, and the value (`None` for `unknown`).
    let mut release: Option<(usize, Option<ReleaseTag>)> = None;
    let mut reported: Option<(usize, ReportedAt)> = None;
    let mut fences = Fences::default();
    for (index, line) in text.lines().enumerate() {
        let n = index + 1;
        let line = if index == 0 {
            line.strip_prefix('\u{FEFF}').unwrap_or(line)
        } else {
            line
        };
        if fences.fenced(line) {
            continue;
        }
        if line.starts_with("## ") {
            break;
        }
        if let Some(value) = line.strip_prefix(RELEASE) {
            if let Some((m, _)) = release {
                return Err(format!(
                    "line {n}: a second `{RELEASE}` line (the first is line {m})"
                ));
            }
            let value = value.trim();
            let tag = if value.eq_ignore_ascii_case("unknown") {
                None
            } else {
                Some(ReleaseTag::parse(value).ok_or_else(|| {
                    format!(
                        "line {n}: release `{}` is not `unknown` or 1 to 100 ASCII letters, digits, `.`, `-`, `_` and `+` starting with a letter or digit, with no `..`, not ending in `.` or `.lock`",
                        value.escape_debug()
                    )
                })?)
            };
            release = Some((n, tag));
        } else if let Some(value) = line.strip_prefix(REPORTED) {
            if let Some((m, _)) = reported {
                return Err(format!(
                    "line {n}: a second `{REPORTED}` line (the first is line {m})"
                ));
            }
            let value = value.trim();
            let time = ReportedAt::parse(value).ok_or_else(|| {
                format!(
                    "line {n}: time `{}` is not a time like 2026-10-31T00:36-03:00: a real date, `T`, hours and minutes, optional seconds, then `Z` or an offset like `-03:00`; remove the line when the time is not known",
                    value.escape_debug()
                )
            })?;
            reported = Some((n, time));
        }
    }
    let Some((n, tag)) = release else {
        return match reported {
            Some((m, _)) => Err(format!(
                "line {m}: a `{REPORTED}` line needs a `{RELEASE}` line (its value may be `unknown`)"
            )),
            None => Ok(None),
        };
    };
    if lane == Lane::Mechanical {
        return Err(format!(
            "line {n}: a `{RELEASE}` line needs the behavior lane: a fix of a shipped release changes behavior"
        ));
    }
    Ok(Some(ShippedFix::new(tag, reported.map(|(_, time)| time))))
}

/// Item 023: the header's one `Area:` line, by the `Lane:` rules for position and fences
/// (one leading byte order mark skipped). No line, or one with no names, holds the whole
/// project; a second header line, or an invalid name, refuses the file.
fn areas(text: &str) -> Result<(Areas, bool), String> {
    let mut first: Option<(usize, Areas, bool)> = None;
    let mut fences = Fences::default();
    for (index, line) in text.lines().enumerate() {
        let n = index + 1;
        let line = if index == 0 {
            line.strip_prefix('\u{FEFF}').unwrap_or(line)
        } else {
            line
        };
        if fences.fenced(line) {
            continue;
        }
        if line.starts_with("## ") {
            break;
        }
        let Some(value) = line.strip_prefix("Area:") else {
            continue;
        };
        if let Some((m, _, _)) = first {
            return Err(format!(
                "line {n}: a second `Area:` line (the first is line {m})"
            ));
        }
        let mut names = Vec::new();
        for part in value.split(',') {
            let name = part.trim();
            if name.is_empty() {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if lower != "*" && !valid_area(&lower) {
                return Err(format!(
                    "line {n}: area `{}` is not `*` or 1 to 40 ASCII letters, digits, `-` and `_` starting with a letter or digit",
                    name.escape_debug()
                ));
            }
            names.push(lower);
        }
        let named = !names.is_empty();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        first = Some((n, Areas::named(&names), named));
    }
    Ok(first
        .map(|(_, areas, named)| (areas, named))
        .unwrap_or_else(|| (Areas::whole(), false)))
}

/// 1 to 40 of `a`-`z`, `0`-`9`, `-` and `_`, starting with a letter or a digit.
fn valid_area(name: &str) -> bool {
    let bytes = name.as_bytes();
    (1..=40).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

impl ItemSource for ItemFiles {
    fn load(&self, item: &str) -> Result<ItemSpec, ItemError> {
        let (shown, file) = if is_path(item) {
            (item.to_owned(), self.project.join(item))
        } else {
            let relative = self.find(item)?;
            let file = self.project.join(&relative);
            (relative, file)
        };
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(ItemError::NotFound { item: item.into() });
            }
            Err(e) => {
                return Err(ItemError::Unreadable {
                    path: shown,
                    detail: e.to_string(),
                });
            }
        };
        let path = self
            .relative(&file)
            .or_else(|| self.outside(&file))
            .unwrap_or_else(|| shown.clone());
        parse(&id_of(&file), &text)
            .map(|spec| spec.with_path(&path))
            .map_err(|detail| ItemError::Unreadable {
                path: shown,
                detail,
            })
    }
}

impl ItemFiles {
    /// The file's path relative to the project, both canonical, with `/` separators;
    /// `None` when the file is outside the project (or a path is not UTF-8).
    fn relative(&self, file: &Path) -> Option<String> {
        let project = self.project.canonicalize().ok()?;
        let file = file.canonicalize().ok()?;
        let parts = file
            .strip_prefix(&project)
            .ok()?
            .components()
            .map(|part| match part {
                std::path::Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        (!parts.is_empty()).then(|| parts.join("/"))
    }

    /// The canonical file, absolute, when it is not inside the canonical project (a
    /// symlink under `docs/items` may point outside it); `None` otherwise.
    fn outside(&self, file: &Path) -> Option<String> {
        let project = self.project.canonicalize().ok()?;
        let file = file.canonicalize().ok()?;
        if file.starts_with(&project) {
            return None;
        }
        file.to_str().map(str::to_owned)
    }
}

/// Item 018: a pack failure of this adapter.
fn pack_error(detail: String) -> shipmaster_core::ToolError {
    shipmaster_core::ToolError::Failed {
        what: "pack".into(),
        detail,
    }
}

impl ItemFiles {
    /// The file at `path` in the checkout, once it is known to be a regular file inside it;
    /// `Ok(None)` when there is none. Nothing is read (item 018 choice 7).
    fn regular(&self, path: &str) -> Result<Option<PathBuf>, shipmaster_core::ToolError> {
        if path.is_empty() {
            return Err(pack_error(
                "the empty path is not a path inside the checkout".into(),
            ));
        }
        if path.starts_with('/') || path.split('/').any(|part| part == "..") {
            return Err(pack_error(format!(
                "{path} is not a path inside the checkout"
            )));
        }
        let file = self.project.join(path);
        let meta = match std::fs::symlink_metadata(&file) {
            Ok(meta) => meta,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(pack_error(format!("cannot read {path}: {e}"))),
        };
        let refused = || pack_error(format!("{path} is not a regular file inside the checkout"));
        if !meta.file_type().is_file() {
            return Err(refused());
        }
        let inside = match (file.canonicalize(), self.project.canonicalize()) {
            (Ok(file), Ok(project)) => file.starts_with(&project),
            _ => false,
        };
        if !inside {
            return Err(refused());
        }
        Ok(Some(file))
    }
}

/// The names a `.env` file's bytes set, in file order, by the rule under item 018's
/// Behavior: dotenv's quotes, and the reading stops at the first line that is neither a
/// comment nor an assignment. No value leaves this function.
fn env_names_of(bytes: &[u8]) -> Vec<String> {
    let mut names = vec![];
    // The quote of a value still open on an earlier line.
    let mut open: Option<u8> = None;
    for line in bytes.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(quote) = open {
            if closes(line, quote) {
                open = None;
            }
            continue;
        }
        let line = blanks_off(line);
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let line = match line.strip_prefix(b"export") {
            Some(rest) if matches!(rest.first(), Some(b' ' | b'\t')) => blanks_off(rest),
            _ => line,
        };
        let Some(eq) = line.iter().position(|b| *b == b'=') else {
            break;
        };
        let name = trim_blanks(&line[..eq]);
        let valid = match name.split_first() {
            Some((first, rest)) => {
                (first.is_ascii_alphabetic() || *first == b'_')
                    && rest.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
            }
            None => false,
        };
        if !valid {
            break;
        }
        names.push(String::from_utf8_lossy(name).into_owned());
        let value = blanks_off(&line[eq + 1..]);
        if let Some((&quote @ (b'"' | b'\'' | b'`'), rest)) = value.split_first()
            && !closes(rest, quote)
        {
            open = Some(quote);
        }
    }
    names
}

/// Whether `text` holds the closing `quote`: in a `"` value a `\` escapes the byte after it.
fn closes(text: &[u8], quote: u8) -> bool {
    let mut i = 0;
    while i < text.len() {
        if quote == b'"' && text[i] == b'\\' {
            i += 2;
            continue;
        }
        if text[i] == quote {
            return true;
        }
        i += 1;
    }
    false
}

fn blanks_off(text: &[u8]) -> &[u8] {
    let n = text
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    &text[n..]
}

fn trim_blanks(text: &[u8]) -> &[u8] {
    let text = blanks_off(text);
    let n = text
        .iter()
        .rev()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    &text[..text.len() - n]
}

impl shipmaster_core::PackFiles for ItemFiles {
    fn text(&self, path: &str) -> Result<Option<String>, shipmaster_core::ToolError> {
        let Some(file) = self.regular(path)? else {
            return Ok(None);
        };
        std::fs::read_to_string(&file)
            .map(Some)
            .map_err(|e| pack_error(format!("cannot read {path}: {e}")))
    }

    fn env_names(&self) -> Result<Vec<String>, shipmaster_core::ToolError> {
        let Some(file) = self.regular(".env")? else {
            return Ok(vec![]);
        };
        let bytes =
            std::fs::read(&file).map_err(|e| pack_error(format!("cannot read .env: {e}")))?;
        Ok(env_names_of(&bytes))
    }
}

mod queue_file;
pub use queue_file::{QueueFile, is_project_name};
mod queue_edit;
pub use queue_edit::{MoveError, QueueMove, ReplaceError, move_to_now, replace_file};
mod ready;

/// Item 035: an item file's text read by `load`'s rules, with no file of the project.
impl shipmaster_core::ItemTexts for ItemFiles {
    fn load_text(&self, path: &str, text: &str) -> Result<ItemSpec, ItemError> {
        parse(&id_of(Path::new(path)), text)
            .map(|spec| spec.with_path(path))
            .map_err(|detail| ItemError::Unreadable {
                path: path.into(),
                detail,
            })
    }
}

/// The most bytes `orq-wrong-test.json` may hold (item 037).
const REPORT_BYTES: u64 = 65_536;

impl shipmaster_core::WrongTestFiles for ItemFiles {
    /// Item 037: `<root>/orq-wrong-test.json`, a regular file of at most 65,536 bytes holding
    /// a JSON object with the strings `test` and `reason`; `Ok(None)` when it does not exist.
    fn read(
        &self,
        root: &std::path::Path,
    ) -> Result<Option<shipmaster_core::WrongTestReport>, shipmaster_core::ToolError> {
        read_report(&root.join(shipmaster_core::WRONG_TEST_FILE))
    }

    /// Item 039: the report kept at `path`, with `read`'s checks and errors (choice 10).
    fn read_kept(
        &self,
        path: &std::path::Path,
    ) -> Result<Option<shipmaster_core::WrongTestReport>, shipmaster_core::ToolError> {
        read_report(path)
    }

    /// Item 043: the first component of `path` and `<root>/orq-wrong-test.json` are the same
    /// file (device and inode, links not followed); `Ok(false)` when either is missing.
    fn is_report_file(
        &self,
        root: &std::path::Path,
        path: &str,
    ) -> Result<bool, shipmaster_core::ToolError> {
        use shipmaster_core::WRONG_TEST_FILE;
        let first = path.split('/').next().unwrap_or(path);
        let failed = |e: std::io::Error| shipmaster_core::ToolError::Failed {
            what: WRONG_TEST_FILE.into(),
            detail: format!("{WRONG_TEST_FILE} cannot be compared with {first}: {e}"),
        };
        let lstat = |at: &std::path::Path| match std::fs::symlink_metadata(at) {
            Ok(meta) => Ok(Some(meta)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(failed(e)),
        };
        let Some(report) = lstat(&root.join(WRONG_TEST_FILE))? else {
            return Ok(false);
        };
        let Some(other) = lstat(&root.join(first))? else {
            return Ok(false);
        };
        shipmaster_platform::same_file(&report, &other).map_err(failed)
    }
}

/// A report at `path`: a regular file of at most 65,536 bytes holding a JSON object with the
/// strings `test` and `reason`; `Ok(None)` when it does not exist. Errors name
/// `orq-wrong-test.json` wherever the file is.
fn read_report(
    path: &std::path::Path,
) -> Result<Option<shipmaster_core::WrongTestReport>, shipmaster_core::ToolError> {
    use shipmaster_core::WRONG_TEST_FILE;
    let failed = |detail: &str| shipmaster_core::ToolError::Failed {
        what: WRONG_TEST_FILE.into(),
        detail: format!("{WRONG_TEST_FILE} {detail}"),
    };
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(&format!("cannot be read: {e}"))),
    };
    if !meta.file_type().is_file() {
        return Err(failed("is not a regular file"));
    }
    if meta.len() > REPORT_BYTES {
        return Err(failed(&format!("is over {REPORT_BYTES} bytes")));
    }
    let bytes = std::fs::read(path).map_err(|e| failed(&format!("cannot be read: {e}")))?;
    if bytes.len() as u64 > REPORT_BYTES {
        return Err(failed(&format!("is over {REPORT_BYTES} bytes")));
    }
    let shape = || failed("is not a JSON object with the strings test and reason");
    let value: serde_json::Value = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| serde_json::from_str(text).ok())
        .ok_or_else(shape)?;
    let object = value.as_object().ok_or_else(shape)?;
    let field = |key: &str| object.get(key).and_then(serde_json::Value::as_str);
    let (Some(test), Some(reason)) = (field("test"), field("reason")) else {
        return Err(shape());
    };
    shipmaster_core::WrongTestReport::new(test, reason)
        .map(Some)
        .ok_or_else(|| failed("has an empty test or reason, or a test over 1024 bytes"))
}

mod queue_paths;
pub use queue_paths::QueuePaths;
mod new_file;
pub use new_file::NewFileError;
