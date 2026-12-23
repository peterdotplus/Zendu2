mod edit;
pub use edit::{apply_edit, deletion_count, Edit, EditError, SectionMove};

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::ops::Range;

#[derive(Debug, Serialize)]
pub struct Document {
    #[serde(skip)]
    pub source: Vec<u8>,
    pub revision: String,
    pub title: String,
    #[serde(skip)]
    pub heading: Option<Range<usize>>,
    pub sections: Vec<Section>,
    #[serde(skip)]
    pub read_only: Vec<Range<usize>>,
}

#[derive(Debug, Serialize)]
pub struct Section {
    pub title: Option<String>,
    #[serde(skip)]
    pub heading: Option<Range<usize>>,
    pub span: Range<usize>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Row {
    Task {
        id: String,
        done: bool,
        depth: usize,
        label: String,
        #[serde(skip)]
        line: Range<usize>,
        #[serde(skip)]
        marker: Range<usize>,
        #[serde(skip)]
        label_span: Range<usize>,
    },
    Note {
        id: String,
        text: String,
    },
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    InvalidUtf8,
    Conflict,
}

enum Block {
    FrontMatter,
    Comment,
    Fence(char, usize),
}

impl Block {
    fn closes(&self, line: &str) -> bool {
        match self {
            Self::FrontMatter => matches!(line, "---" | "..."),
            Self::Comment => line.contains("-->"),
            Self::Fence(ch, size) => line.len() >= *size && line.trim_matches(*ch).is_empty(),
        }
    }
}

// Offsets always refer to the original bytes, including any BOM and CRLF pairs.
pub fn parse(source: Vec<u8>, fallback_title: &str) -> Result<Document, ParseError> {
    let text = std::str::from_utf8(&source).map_err(|_| ParseError::InvalidUtf8)?;
    use std::fmt::Write;
    let mut revision = String::with_capacity(64);
    for byte in Sha256::digest(&source) {
        write!(revision, "{byte:02x}").unwrap();
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut offset = text.len() - body.len();
    let mut title = fallback_title.to_owned();
    let mut heading = None;
    let mut sections = Vec::new();
    let mut section = Section {
        title: None,
        heading: None,
        span: offset..text.len(),
        rows: vec![],
    };
    let mut read_only = Vec::new();
    let mut block: Option<Block> = None;
    let mut max_depth = 0;

    for (index, raw) in body.split_inclusive('\n').enumerate() {
        let start = offset;
        offset += raw.len();
        let line = raw.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim();
        let span = start..start + line.len();
        if ["<<<<<<<", "|||||||", "=======", ">>>>>>>"]
            .iter()
            .any(|m| trimmed.starts_with(m))
        {
            return Err(ParseError::Conflict);
        }
        if let Some(active) = &block {
            if active.closes(trimmed) {
                block = None;
            }
            read_only.push(start..offset);
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        let fence = trimmed
            .chars()
            .next()
            .filter(|_| trimmed.starts_with("```") || trimmed.starts_with("~~~"));
        if index == 0 && line.trim_end() == "---" {
            block = Some(Block::FrontMatter);
        } else if let Some(ch) = fence {
            block = Some(Block::Fence(
                ch,
                trimmed.len() - trimmed.trim_start_matches(ch).len(),
            ));
        } else if let Some((_, rest)) = line.rsplit_once("<!--") {
            if !rest.contains("-->") {
                block = Some(Block::Comment);
            }
            read_only.push(start..offset);
            max_depth = 0;
            continue;
        }
        if block.is_some() {
            read_only.push(start..offset);
            max_depth = 0;
            continue;
        }
        if let Some(name) = line
            .strip_prefix("# ")
            .filter(|s| heading.is_none() && !s.trim().is_empty())
        {
            title = name.trim().to_owned();
            heading = Some(span);
            max_depth = 0;
            continue;
        }
        // A bare level-two heading separates ungrouped rows following a named section.
        let name = match line {
            "##" => Some(""),
            _ => line.strip_prefix("## ").filter(|s| !s.trim().is_empty()),
        };
        if let Some(name) = name {
            section.span.end = start;
            if section.title.is_some() || !section.rows.is_empty() {
                sections.push(section);
            }
            section = Section {
                title: Some(name.trim().to_owned()),
                heading: Some(span),
                span: start..text.len(),
                rows: vec![],
            };
            max_depth = 0;
            continue;
        }
        let id = format!("{revision}:{start}");
        let task = line.trim_start_matches(' ');
        let indent = line.len() - task.len();
        let depth = indent / 2;
        if let [b'-', b' ', b'[', mark @ (b' ' | b'x' | b'X'), b']', b' ', ..] = task.as_bytes() {
            let label = task[6..].trim_end();
            if indent % 2 == 0 && depth <= max_depth && !label.is_empty() {
                let base = start + indent;
                section.rows.push(Row::Task {
                    id,
                    done: *mark != b' ',
                    depth,
                    label: label.to_owned(),
                    line: start..offset,
                    marker: base + 3..base + 4,
                    label_span: base + 6..base + 6 + label.len(),
                });
                max_depth = depth + 1;
                continue;
            }
        }
        max_depth = 0;
        read_only.push(start..offset);
        section.rows.push(Row::Note {
            id,
            text: line.to_owned(),
        });
    }
    if section.title.is_some() || !section.rows.is_empty() {
        sections.push(section);
    }
    Ok(Document {
        source,
        revision,
        title,
        heading,
        sections,
        read_only,
    })
}
