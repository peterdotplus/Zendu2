use zendu2::{apply_edit, parse, Document, Edit, EditError, Row, SectionMove};

fn move_section(doc: &Document, index: usize, direction: SectionMove) -> Document {
    apply(
        doc,
        Edit::MoveSection {
            start: doc.sections[index].span.start,
            direction,
        },
    )
}

#[test]
fn last_section_cannot_move_down_even_with_a_task() {
    for prefix in ["", "- [ ] Loose\n", "## Earlier\n"] {
        let doc = open(&format!("{prefix}## Today\n- [ ] Only today\n"));
        let edit = Edit::MoveSection {
            start: prefix.len(),
            direction: SectionMove::Down,
        };
        assert_eq!(
            apply_edit(&doc.source, "Inbox", &doc.revision, edit).unwrap_err(),
            EditError::InvalidTarget
        );
    }
}

#[test]
fn empty_section_stays_empty_when_moved_above_loose_tasks() {
    let prefix = "\u{feff}# Work\r\n\r\nIntro\r\n";
    let tasks = (1..=10)
        .map(|i| format!("- [ ] Task {i}  \r\n"))
        .collect::<String>();
    let doc = open(&format!("{prefix}{tasks}## Today"));
    let moved = move_section(&doc, 1, SectionMove::Up);
    assert!(moved.sections[1].rows.is_empty());
    assert_eq!(
        moved.source,
        format!(
            "{prefix}## Today\r\n##\r\n{}",
            tasks.trim_end_matches("\r\n")
        )
        .as_bytes()
    );
    assert_eq!(
        move_section(&moved, 1, SectionMove::Down).source,
        doc.source
    );
}

#[test]
fn populated_section_moves_above_loose_tasks_without_adopting_them() {
    for (eol, suffix) in [("\n", "\n"), ("\r\n", "")] {
        let prefix = format!("\u{feff}# Work{eol}Intro{eol}");
        let loose = format!("- [ ] Loose{eol}  - [X] Child  ");
        let today = format!("## Today{eol}- [ ] Only today{eol}<!-- keep -->");
        let doc = open(&format!("{prefix}{loose}{eol}{today}{suffix}"));
        let moved = move_section(&doc, 1, SectionMove::Up);
        assert_eq!(
            moved.source,
            format!("{prefix}{today}{eol}##{eol}{loose}{suffix}").as_bytes()
        );
        assert_eq!(moved.sections[1].rows.len(), 1);
        assert_eq!(moved.sections[2].rows.len(), 2);
        assert_eq!(
            move_section(&moved, 1, SectionMove::Down).source,
            doc.source
        );
    }
}

#[test]
fn swap_duplicate_sections_with_subtasks_notes_and_fenced_text() {
    let prefix = "# Work\n- [ ] Loose\n";
    let a = "## Today\n- [X] Café\n  - [ ] Child\n<!-- hidden -->";
    let b = "## Today\nNote\n```\n## Example\n```";
    for suffix in ["", "\n"] {
        let doc = open(&format!("{prefix}{a}\n\n{b}{suffix}"));
        let moved = move_section(&doc, 2, SectionMove::Up);
        assert_eq!(
            moved.source,
            format!("{prefix}{b}\n\n{a}{suffix}").as_bytes()
        );
        assert_eq!(
            move_section(&moved, 1, SectionMove::Down).source,
            doc.source
        );
    }
}

#[test]
fn invalid_or_unsafe_section_moves_are_rejected() {
    let doc = open("## One\n## Two\n```\n");
    for (start, direction, expected) in [
        (0, SectionMove::Up, EditError::InvalidTarget),
        (1, SectionMove::Down, EditError::InvalidTarget),
        (0, SectionMove::Down, EditError::Ambiguous),
    ] {
        assert_eq!(
            apply_edit(
                &doc.source,
                "Inbox",
                &doc.revision,
                Edit::MoveSection { start, direction }
            )
            .unwrap_err(),
            expected
        );
    }
}

fn open(text: &str) -> Document {
    parse(text.as_bytes().to_vec(), "Inbox").unwrap()
}

fn id(doc: &Document, index: usize) -> &str {
    match &doc.sections[0].rows[index] {
        Row::Task { id, .. } => id,
        _ => panic!("expected a task"),
    }
}

fn apply(doc: &Document, edit: Edit<'_>) -> Document {
    apply_edit(&doc.source, "Inbox", &doc.revision, edit).unwrap()
}

#[test]
fn second_duplicate_changes_exactly_one_byte() {
    let lf = include_str!("../Marketing.md");
    let crlf = lf.trim_end_matches('\n').replace('\n', "\r\n");
    for (input, offset) in [(lf, 70), (crlf.as_str(), 76)] {
        let doc = open(input);
        let updated = apply(&doc, Edit::Toggle { id: id(&doc, 2) });
        let mut expected = input.as_bytes().to_vec();
        assert_eq!(input.rfind("- [ ] Follow up").unwrap() + 3, offset);
        assert_eq!(expected[offset], b' ');
        expected[offset] = b'x';
        assert_eq!(updated.source, expected);
        assert_ne!(doc.revision, updated.revision);
        assert_eq!(
            updated
                .sections
                .iter()
                .flat_map(|s| &s.rows)
                .filter(|r| matches!(r, Row::Task { done: true, .. }))
                .count(),
            3
        );
        println!(
            "{} bytes: offset {offset}, 0x20 -> 0x78; all other bytes identical",
            expected.len()
        );
        for (before, after) in input
            .lines()
            .zip(std::str::from_utf8(&updated.source).unwrap().lines())
        {
            if before != after {
                println!("-{before}\n+{after}");
            }
        }
        assert_eq!(
            apply(
                &updated,
                Edit::Toggle {
                    id: id(&updated, 2)
                }
            )
            .source,
            doc.source
        );
    }
}

#[test]
fn child_toggle_and_rename_preserve_parent_bom_and_whitespace() {
    let original = "\u{feff}- [x] Parent  \r\n  - [X] café ☕  \t";
    let doc = open(original);
    let toggled = apply(&doc, Edit::Toggle { id: id(&doc, 1) });
    assert_eq!(toggled.source, original.replace("[X]", "[ ]").as_bytes());
    let renamed = apply(
        &toggled,
        Edit::Rename {
            id: id(&toggled, 1),
            label: "旅 #one",
        },
    );
    assert_eq!(
        renamed.source,
        "\u{feff}- [x] Parent  \r\n  - [ ] 旅 #one  \t".as_bytes()
    );
}

#[test]
fn inserts_after_all_descendants_before_notes_and_next_section() {
    let doc = open("## A\r\n- [ ] P\r\n  - [x] C\r\n    - [ ] G\r\n\r\nNote\r\n## B");
    let child = apply(
        &doc,
        Edit::AddSubtask {
            parent: id(&doc, 0),
            label: "Sibling",
        },
    );
    let task = apply(
        &child,
        Edit::AddTask {
            section_start: Some(0),
            label: "Last",
        },
    );
    assert_eq!(task.source, b"## A\r\n- [ ] P\r\n  - [x] C\r\n    - [ ] G\r\n  - [ ] Sibling\r\n- [ ] Last\r\n\r\nNote\r\n## B");
    let section = apply(&task, Edit::AddSection { title: "C" });
    assert!(section.source.ends_with(b"## B\r\n## C"));
    let last = apply(
        &section,
        Edit::AddTask {
            section_start: Some(section.sections[2].span.start),
            label: "End",
        },
    );
    assert!(last.source.ends_with(b"## C\r\n- [ ] End"));
}

#[test]
fn empty_and_ungrouped_insertions() {
    let add = Edit::AddTask {
        section_start: None,
        label: "First",
    };
    let empty = apply(&open(""), add);
    assert_eq!(empty.source, b"- [ ] First\n");
    assert_eq!(empty.title, "Inbox");
    let doc = open("\u{feff}# Title\n## Later\n");
    let added = apply(
        &doc,
        Edit::AddTask {
            section_start: None,
            label: "Now",
        },
    );
    assert_eq!(
        added.source,
        "\u{feff}# Title\n- [ ] Now\n## Later\n".as_bytes()
    );
}

#[test]
fn delete_only_subtree_beside_notes() {
    let doc = open("Before\r\n- [ ] Parent\r\n  - [x] Child\r\n    - [ ] Grandchild\r\nAfter  \r\n\r\n- [ ] Next");
    let deleted = apply(&doc, Edit::DeleteSubtree { id: id(&doc, 1) });
    assert_eq!(deleted.source, b"Before\r\nAfter  \r\n\r\n- [ ] Next");
    let final_row = open("\u{feff}- [ ] Keep\r\n- [ ] Delete");
    let deleted = apply(
        &final_row,
        Edit::DeleteSubtree {
            id: id(&final_row, 1),
        },
    );
    assert_eq!(deleted.source, "\u{feff}- [ ] Keep".as_bytes());
}

#[test]
fn refuses_interrupted_subtrees_and_ambiguous_insertions() {
    for gap in ["Note", "<!-- hidden -->", "  continuation"] {
        let doc = open(&format!("- [ ] P\n{gap}\n  - [ ] orphan\n"));
        assert_eq!(
            apply_edit(
                &doc.source,
                "Inbox",
                &doc.revision,
                Edit::DeleteSubtree { id: id(&doc, 0) }
            )
            .unwrap_err(),
            EditError::Ambiguous
        );
    }
    let doc = open("```\nexample");
    for edit in [
        Edit::AddSection { title: "A" },
        Edit::AddTask {
            section_start: None,
            label: "B",
        },
    ] {
        assert_eq!(
            apply_edit(&doc.source, "Inbox", &doc.revision, edit).unwrap_err(),
            EditError::Ambiguous
        );
    }
}

#[test]
fn stale_revisions_targets_and_invalid_labels_are_rejected() {
    let doc = open("- [ ] Same\n");
    let edit = Edit::Toggle { id: id(&doc, 0) };
    assert_eq!(
        apply_edit(b"- [ ] Same", "Inbox", &doc.revision, edit).unwrap_err(),
        EditError::StaleRevision
    );
    let other = open("- [ ] Same");
    for edit in [
        Edit::Toggle { id: id(&other, 0) },
        Edit::AddTask {
            section_start: Some(3),
            label: "A",
        },
    ] {
        assert_eq!(
            apply_edit(&doc.source, "Inbox", &doc.revision, edit).unwrap_err(),
            EditError::InvalidTarget
        );
    }
    for label in ["", " \t", "a\nb", "a\rb"] {
        for edit in [
            Edit::Rename {
                id: id(&doc, 0),
                label,
            },
            Edit::AddSection { title: label },
            Edit::AddTask {
                section_start: None,
                label,
            },
            Edit::AddSubtask {
                parent: id(&doc, 0),
                label,
            },
        ] {
            assert_eq!(
                apply_edit(&doc.source, "Inbox", &doc.revision, edit).unwrap_err(),
                EditError::InvalidLabel
            );
        }
    }
}
