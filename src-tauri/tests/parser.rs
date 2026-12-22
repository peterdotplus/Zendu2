use zendu2::{parse, ParseError, Row};

const SAMPLE: &str = include_str!("../Marketing.md");

#[test]
fn sample_and_crlf_reopen_byte_for_byte() {
    assert!(SAMPLE.ends_with('\n') && !SAMPLE.contains('\r'));
    let crlf = SAMPLE.trim_end_matches('\n').replace('\n', "\r\n");
    for input in [SAMPLE, &crlf] {
        let bytes = input.as_bytes();
        let doc = parse(bytes.to_vec(), "Fallback").unwrap();
        assert_eq!(doc.source, bytes);
        let reopened = parse(doc.source.clone(), "Fallback").unwrap();
        assert_eq!(reopened.source, bytes);
        assert_eq!(reopened.revision, doc.revision);
        assert_eq!(doc.title, "Marketing");
        assert_eq!(&input[doc.heading.unwrap()], "# Marketing");
        assert_eq!(doc.sections.len(), 2);
        let today = &doc.sections[0];
        let week = &doc.sections[1];
        assert_eq!(today.title.as_deref(), Some("Today"));
        assert_eq!(week.title.as_deref(), Some("This week"));
        assert_eq!(today.span.end, week.span.start);
        assert_eq!(week.span.end, bytes.len());
        assert_eq!(&input[week.heading.clone().unwrap()], "## This week");
        let mut tasks = vec![];
        let mut ids = vec![];
        for row in doc.sections.iter().flat_map(|s| &s.rows) {
            match row {
                Row::Task {
                    id,
                    label,
                    done,
                    depth,
                    marker,
                    label_span,
                    ..
                } => {
                    assert_eq!(&input[marker.clone()], if *done { "x" } else { " " });
                    assert_eq!(&input[label_span.clone()], label);
                    tasks.push((label.as_str(), *done, *depth));
                    ids.push(id);
                }
                Row::Note { text, .. } => {
                    assert_eq!(text, "Keep client names out of the screenshots.")
                }
            }
        }
        assert_eq!(week.rows.len(), 4);
        assert_eq!(
            tasks,
            [
                ("Follow up", false, 0),
                ("Publish LinkedIn post", true, 0),
                ("Follow up", false, 0),
                ("Prepare case study", false, 0),
                ("Collect screenshots", true, 1),
                ("Write café introduction ☕", false, 1),
            ]
        );
        assert_ne!(ids[0], ids[2]);
        assert!(ids[0].starts_with(&doc.revision));
    }
}

#[test]
fn empty_and_ungrouped_use_filename() {
    let empty = parse(vec![], "Inbox").unwrap();
    assert_eq!(empty.title, "Inbox");
    assert!(empty.sections.is_empty());
    let input = "\u{feff}- [X] café ☕  \r\n## Later\r\n- [ ] last";
    let doc = parse(input.as_bytes().to_vec(), "Inbox").unwrap();
    assert_eq!(doc.title, "Inbox");
    assert_eq!(doc.sections[0].title, None);
    assert!(
        matches!(&doc.sections[0].rows[0], Row::Task { done: true, marker, label_span, .. }
        if &input[marker.clone()] == "X" && &input[label_span.clone()] == "café ☕")
    );
    assert!(
        matches!(&doc.sections[1].rows[0], Row::Task { label_span, .. } if label_span.end == input.len())
    );
    assert_eq!(doc.source, input.as_bytes());
}

#[test]
fn revision_covers_invisible_bytes() {
    let a = parse(b"- [ ] Same".to_vec(), "A").unwrap();
    let b = parse(b"- [ ] Same\n".to_vec(), "A").unwrap();
    assert_ne!(a.revision, b.revision);
    assert!(matches!((&a.sections[0].rows[0], &b.sections[0].rows[0]),
        (Row::Task { id: x, .. }, Row::Task { id: y, .. }) if x != y));
}

#[test]
fn excludes_metadata_comments_code_and_ambiguous_indentation() {
    let input = "---\n# Hidden\n- [ ] metadata\n---\n<!--\n## Hidden\n- [ ] comment\n-->\n~~~~\n~~~\n- [ ] code\n~~~~\n    - [x] orphan\n- [ ] visible\n```\n- [ ] unfinished";
    let doc = parse(input.as_bytes().to_vec(), "Inbox").unwrap();
    assert_eq!(doc.title, "Inbox");
    assert_eq!(doc.sections.len(), 1);
    assert!(
        matches!(&doc.sections[0].rows[..], [Row::Note { .. }, Row::Task { label, .. }] if label == "visible")
    );
    for hidden in ["metadata", "comment", "code", "orphan", "unfinished"] {
        assert!(doc
            .read_only
            .iter()
            .any(|r| r.contains(&input.find(hidden).unwrap())));
    }
}

#[test]
fn rejects_invalid_utf8_and_unresolved_conflicts() {
    assert_eq!(
        parse(vec![0xff], "Inbox").unwrap_err(),
        ParseError::InvalidUtf8
    );
    for marker in ["<<<<<<< HEAD", "||||||| base", "=======", ">>>>>>> other"] {
        assert_eq!(
            parse(marker.as_bytes().to_vec(), "Inbox").unwrap_err(),
            ParseError::Conflict
        );
    }
}
