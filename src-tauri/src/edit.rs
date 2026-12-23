use crate::{parse, Document, ParseError, Row, Section};
use std::ops::Range;

#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionMove {
    Up,
    Down,
}

#[derive(Debug)]
pub enum Edit<'a> {
    Toggle {
        id: &'a str,
    },
    Rename {
        id: &'a str,
        label: &'a str,
    },
    AddSection {
        title: &'a str,
    },
    MoveSection {
        start: usize,
        direction: SectionMove,
    },
    // None selects the ungrouped rows before the first level-two heading.
    AddTask {
        section_start: Option<usize>,
        label: &'a str,
    },
    AddSubtask {
        parent: &'a str,
        label: &'a str,
    },
    DeleteSubtree {
        id: &'a str,
    },
}

#[derive(Debug, PartialEq)]
pub enum EditError {
    Parse(ParseError),
    StaleRevision,
    InvalidTarget,
    InvalidLabel,
    Ambiguous,
}

fn validate(label: &str) -> Result<(), EditError> {
    if label.trim().is_empty() || label.contains(['\r', '\n']) {
        return Err(EditError::InvalidLabel);
    }
    if label.contains("<!--") {
        return Err(EditError::Ambiguous);
    }
    Ok(())
}

fn insert_line(bytes: &mut Vec<u8>, at: usize, line: &str) {
    let before = &bytes[..at];
    let empty = before.is_empty() || before == b"\xef\xbb\xbf";
    let nearest = before
        .iter()
        .rposition(|b| *b == b'\n')
        .or_else(|| bytes.iter().position(|b| *b == b'\n'));
    let eol = match nearest {
        Some(i) if i > 0 && bytes[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    };
    let mut insertion = String::new();
    if !empty && !before.ends_with(b"\n") {
        insertion.push_str(eol);
    }
    insertion.push_str(line);
    if at < bytes.len() || empty || before.ends_with(b"\n") {
        insertion.push_str(eol);
    }
    bytes.splice(at..at, insertion.bytes());
}

fn task_insertion(doc: &Document, section_start: Option<usize>) -> Result<usize, EditError> {
    let section = match section_start {
        Some(start) => doc
            .sections
            .iter()
            .find(|s| s.heading.is_some() && s.span.start == start)
            .ok_or(EditError::InvalidTarget)?,
        None => match doc.sections.first() {
            Some(s) if s.heading.is_none() => s,
            Some(s) => return Ok(s.span.start),
            None => return Ok(doc.source.len()),
        },
    };
    if let Some(end) = section.rows.iter().rev().find_map(|row| match row {
        Row::Task { line, .. } => Some(line.end),
        _ => None,
    }) {
        return Ok(end);
    }
    // An empty section can still contain notes. Keep those below the new task.
    if let Some(heading) = &section.heading {
        let rest = &doc.source[heading.end..];
        return Ok(rest
            .iter()
            .position(|b| *b == b'\n')
            .map_or(doc.source.len(), |n| heading.end + n + 1));
    }
    Ok(section.span.end)
}

fn subtree(section: &Section, index: usize, depth: usize) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    for (i, row) in section.rows.iter().enumerate().skip(index) {
        match row {
            Row::Task {
                depth: child, line, ..
            } if i == index || *child > depth => lines.push(line.clone()),
            _ => break,
        }
    }
    lines
}

fn deletion_lines(
    bytes: &[u8],
    section: &Section,
    index: usize,
    depth: usize,
) -> Result<Vec<Range<usize>>, EditError> {
    let lines = subtree(section, index, depth);
    let end = lines.last().unwrap().end;
    // A note may interrupt a subtree and make later indented tasks unparseable.
    let next_task = section.rows[index + lines.len()..]
        .iter()
        .find_map(|r| match r {
            Row::Task { line, .. } => Some(line.start),
            _ => None,
        })
        .unwrap_or(section.span.end);
    if bytes[end..next_task]
        .split(|b| *b == b'\n')
        .any(|line| matches!(line.first(), Some(b' ' | b'\t')) && !line.trim_ascii().is_empty())
    {
        return Err(EditError::Ambiguous);
    }
    Ok(lines)
}

pub fn deletion_count(doc: &Document, id: &str) -> Result<usize, EditError> {
    for section in &doc.sections {
        for (index, row) in section.rows.iter().enumerate() {
            if let Row::Task { id: key, depth, .. } = row {
                if key == id {
                    return deletion_lines(&doc.source, section, index, *depth)
                        .map(|lines| lines.len() - 1);
                }
            }
        }
    }
    Err(EditError::InvalidTarget)
}

fn delete_subtree(
    bytes: &mut Vec<u8>,
    section: &Section,
    index: usize,
    depth: usize,
) -> Result<usize, EditError> {
    let lines = deletion_lines(bytes, section, index, depth)?;
    let end = lines.last().unwrap().end;
    let unterminated = end == bytes.len() && !bytes.ends_with(b"\n");
    let count = lines.len();
    // Drain only task lines, leaving blank lines and unrelated text intact.
    for line in lines.into_iter().rev() {
        bytes.drain(line);
    }
    if unterminated && bytes.ends_with(b"\n") {
        let separator = if bytes.ends_with(b"\r\n") { 2 } else { 1 };
        bytes.truncate(bytes.len() - separator);
    }
    Ok(count)
}

fn move_section(
    doc: &Document,
    bytes: &mut Vec<u8>,
    start: usize,
    direction: SectionMove,
) -> Result<usize, EditError> {
    let index = doc
        .sections
        .iter()
        .position(|s| s.heading.is_some() && s.span.start == start)
        .ok_or(EditError::InvalidTarget)?;
    let section = &doc.sections[index];
    let previous = index.checked_sub(1).map(|i| &doc.sections[i]);
    let first = previous.is_none_or(|s| s.heading.is_none());
    let mut headings = doc.sections.iter().filter(|s| s.heading.is_some()).count();
    let mut remove_boundary = false;
    let (left, middle, right) = match direction {
        SectionMove::Up if !first => (doc.sections[index - 1].span.start, start, section.span.end),
        SectionMove::Down => {
            let next = doc
                .sections
                .get(index + 1)
                .ok_or(EditError::InvalidTarget)?;
            remove_boundary = first
                && next.title.as_deref() == Some("")
                && next.rows.iter().any(|r| matches!(r, Row::Task { .. }));
            (start, next.span.start, next.span.end)
        }
        SectionMove::Up => {
            let task = previous
                .and_then(|s| {
                    s.rows.iter().find_map(|r| match r {
                        Row::Task { line, .. } => Some(line.start),
                        _ => None,
                    })
                })
                .ok_or(EditError::InvalidTarget)?;
            (task, start, section.span.end)
        }
    };
    if doc
        .heading
        .as_ref()
        .is_some_and(|h| (left..right).contains(&h.start))
    {
        return Err(EditError::Ambiguous);
    }
    // Leave the separator and final line ending in place, even at an unterminated EOF.
    let content_end = |end: usize| {
        let last = bytes[..end]
            .iter()
            .rposition(|b| !b.is_ascii_whitespace())
            .unwrap();
        last + bytes[last..end]
            .iter()
            .position(|b| matches!(b, b'\r' | b'\n'))
            .unwrap_or(end - last)
    };
    let left_end = content_end(middle);
    let right_end = content_end(right);
    bytes[left..right_end].copy_from_slice(
        &[
            &doc.source[middle..right_end],
            &doc.source[left_end..middle],
            &doc.source[left..left_end],
        ]
        .concat(),
    );
    if first && matches!(direction, SectionMove::Up) {
        // Otherwise the loose tasks would become children of the moved heading.
        let loose_start = left + (right_end - middle) + (middle - left_end);
        insert_line(bytes, loose_start, "##");
        headings += 1;
    } else if remove_boundary {
        let newline = bytes[left..]
            .iter()
            .position(|b| *b == b'\n')
            .ok_or(EditError::Ambiguous)?;
        bytes.drain(left..=left + newline);
        headings -= 1;
    }
    Ok(headings)
}

fn task_count(doc: &Document) -> usize {
    doc.sections
        .iter()
        .flat_map(|s| &s.rows)
        .filter(|r| matches!(r, Row::Task { .. }))
        .count()
}

/// Resolve all ranges from the supplied bytes, never from caller-provided offsets alone.
pub fn apply_edit(
    source: &[u8],
    fallback_title: &str,
    revision: &str,
    edit: Edit<'_>,
) -> Result<Document, EditError> {
    let doc = parse(source.to_vec(), fallback_title).map_err(EditError::Parse)?;
    if revision != doc.revision {
        return Err(EditError::StaleRevision);
    }
    let mut bytes = source.to_vec();
    let mut expected = task_count(&doc);
    let mut expected_headings = None;
    match edit {
        Edit::MoveSection { start, direction } => {
            expected_headings = Some(move_section(&doc, &mut bytes, start, direction)?)
        }
        Edit::AddSection { title } => {
            validate(title)?;
            insert_line(&mut bytes, source.len(), &format!("## {title}"));
        }
        Edit::AddTask {
            section_start,
            label,
        } => {
            validate(label)?;
            let at = task_insertion(&doc, section_start)?;
            insert_line(&mut bytes, at, &format!("- [ ] {label}"));
            expected += 1;
        }
        Edit::Toggle { id }
        | Edit::Rename { id, .. }
        | Edit::DeleteSubtree { id }
        | Edit::AddSubtask { parent: id, .. } => {
            let (section, index) = doc
                .sections
                .iter()
                .find_map(|s| {
                    s.rows
                        .iter()
                        .position(|r| matches!(r, Row::Task { id: key, .. } if key == id))
                        .map(|i| (s, i))
                })
                .ok_or(EditError::InvalidTarget)?;
            let Row::Task {
                done,
                depth,
                marker,
                label_span,
                ..
            } = &section.rows[index]
            else {
                unreachable!()
            };
            match edit {
                Edit::Toggle { .. } => bytes[marker.start] = if *done { b' ' } else { b'x' },
                Edit::Rename { label, .. } => {
                    validate(label)?;
                    bytes.splice(label_span.clone(), label.bytes());
                }
                Edit::AddSubtask { label, .. } => {
                    validate(label)?;
                    let lines = subtree(section, index, *depth);
                    let indent = "  ".repeat(depth + 1);
                    insert_line(
                        &mut bytes,
                        lines.last().unwrap().end,
                        &format!("{indent}- [ ] {label}"),
                    );
                    expected += 1;
                }
                Edit::DeleteSubtree { .. } => {
                    expected -= delete_subtree(&mut bytes, section, index, *depth)?;
                }
                _ => unreachable!(),
            }
        }
    }
    let updated = parse(bytes, fallback_title).map_err(EditError::Parse)?;
    // Inserting into an unclosed block or adopting an orphan would change other rows.
    if task_count(&updated) != expected
        || expected_headings.is_some_and(|count| {
            updated
                .sections
                .iter()
                .filter(|s| s.heading.is_some())
                .count()
                != count
        })
        || (matches!(edit, Edit::AddSection { .. })
            && updated.sections.len() != doc.sections.len() + 1)
    {
        return Err(EditError::Ambiguous);
    }
    Ok(updated)
}
