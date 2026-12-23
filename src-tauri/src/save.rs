use crate::browse;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;
use zendu2::{apply_edit, Document, Edit, Row};

#[derive(Debug, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "lowercase")]
pub enum Failure {
    Conflict,
    Stale,
    Io(String),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        #[cfg(windows)]
        if matches!(error.raw_os_error(), Some(5 | 32 | 33)) {
            return Self::Io(
                "Windows denied access. Another editor or app may be locking this file. Close the file there, then click Retry. If that doesn’t help, check your write permissions.".into(),
            );
        }
        Self::Io(error.to_string())
    }
}

#[derive(Clone, Deserialize)]
pub struct Toggle {
    id: String,
    label: String,
    depth: usize,
    done: bool,
}

#[derive(Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Operation {
    Task(Toggle),
    Rename {
        id: String,
        label: String,
    },
    AddSubtask {
        id: String,
        label: String,
    },
    DeleteSubtree {
        id: String,
        descendants: usize,
    },
    AddSection {
        title: String,
    },
    MoveSection {
        start: usize,
        direction: zendu2::SectionMove,
    },
    AddTask {
        section: Option<usize>,
        label: String,
    },
}

pub struct Loaded {
    pub path: String,
    pub source: Vec<u8>,
    pub revision: String,
}

impl Loaded {
    pub fn new(path: &str, doc: &Document) -> Self {
        Self {
            path: path.into(),
            source: doc.source.clone(),
            revision: doc.revision.clone(),
        }
    }

    pub fn replay(&self, revision: &str, operations: &[Operation]) -> Result<Document, Failure> {
        if self.revision != revision || operations.is_empty() {
            return Err(Failure::Stale);
        }
        let title = Path::new(&self.path)
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or(Failure::Stale)?;
        let mut doc = zendu2::parse(self.source.clone(), title).map_err(|_| Failure::Stale)?;
        let mut shifted = false;
        for operation in operations {
            let target;
            let edit = match operation {
                Operation::AddSection { title } => Edit::AddSection { title },
                Operation::MoveSection { start, direction } => {
                    // A move changes both row offsets and section indices.
                    if operations.len() != 1 {
                        return Err(Failure::Stale);
                    }
                    Edit::MoveSection {
                        start: *start,
                        direction: *direction,
                    }
                }
                Operation::AddTask { section, label } => {
                    // Earlier task insertions may have shifted the heading's byte offset.
                    let section_start = section
                        .map(|index| {
                            doc.sections
                                .iter()
                                .filter(|s| s.heading.is_some())
                                .nth(index)
                                .map(|s| s.span.start)
                                .ok_or(Failure::Stale)
                        })
                        .transpose()?;
                    shifted = true;
                    Edit::AddTask {
                        section_start,
                        label,
                    }
                }
                Operation::Rename { id, label } => {
                    shifted = true;
                    Edit::Rename { id, label }
                }
                Operation::AddSubtask { id, label } => {
                    shifted = true;
                    Edit::AddSubtask { parent: id, label }
                }
                Operation::DeleteSubtree { id, descendants } => {
                    if zendu2::deletion_count(&doc, id) != Ok(*descendants) {
                        return Err(Failure::Stale);
                    }
                    shifted = true;
                    Edit::DeleteSubtree { id }
                }
                Operation::Task(toggle) => {
                    if shifted {
                        return Err(Failure::Stale);
                    }
                    // A checkbox patch never shifts a byte. Only rebase the revision, never match by label.
                    let (base, offset) = toggle.id.split_once(':').ok_or(Failure::Stale)?;
                    if base != revision {
                        return Err(Failure::Stale);
                    }
                    target = format!("{}:{offset}", doc.revision);
                    let mut matches = doc.sections.iter().flat_map(|s| &s.rows).filter(|row| {
                        matches!(row,
                Row::Task { id, .. } if id == &target)
                    });
                    let Some(Row::Task {
                        label, depth, done, ..
                    }) = matches.next()
                    else {
                        return Err(Failure::Stale);
                    };
                    if matches.next().is_some()
                        || label != &toggle.label
                        || *depth != toggle.depth
                        || *done != toggle.done
                    {
                        return Err(Failure::Stale);
                    }
                    Edit::Toggle { id: &target }
                }
            };
            doc =
                apply_edit(&doc.source, title, &doc.revision, edit).map_err(|_| Failure::Stale)?;
        }
        Ok(doc)
    }
}

fn staged(parent: &Path, bytes: &[u8]) -> Result<NamedTempFile, Failure> {
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.flush()?;
    file.as_file().sync_all()?;
    Ok(file)
}

fn current(root: &Path, path: &str) -> Result<std::path::PathBuf, Failure> {
    browse::resolve(root, path).map_err(|message| {
        if !root.join(path).try_exists().unwrap_or(true) {
            Failure::Conflict
        } else {
            Failure::Io(message)
        }
    })
}

pub fn replace(root: &Path, loaded: &Loaded, updated: &[u8]) -> Result<(), Failure> {
    replace_with(root, loaded, updated, |temp, target| {
        // tempfile uses MoveFileExW with REPLACE_EXISTING on Windows. Never unlink the target.
        temp.persist(target).map(|_| ()).map_err(|e| e.error)
    })
}

fn replace_with(
    root: &Path,
    loaded: &Loaded,
    updated: &[u8],
    replace: impl FnOnce(NamedTempFile, &Path) -> io::Result<()>,
) -> Result<(), Failure> {
    let target = current(root, &loaded.path)?;
    let temp = staged(target.parent().ok_or(Failure::Stale)?, updated)?;
    let target = current(root, &loaded.path)?;
    match fs::read(&target) {
        Ok(bytes) if bytes == loaded.source => (),
        Ok(_) => return Err(Failure::Conflict),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Failure::Conflict),
        Err(e) => return Err(e.into()),
    }
    replace(temp, &target)?;
    Ok(())
}

pub fn copy(root: &Path, relative: &str, bytes: &[u8]) -> Result<String, Failure> {
    let (folder, name) = relative.rsplit_once('/').unwrap_or(("", relative));
    let parent = if folder.is_empty() {
        root.to_path_buf()
    } else {
        browse::resolve(root, folder).map_err(Failure::Io)?
    };
    let stem = name.rsplit_once('.').ok_or(Failure::Stale)?.0;
    let mut temp = staged(&parent, bytes)?;
    for number in 1..=1000 {
        let name = if number == 1 {
            format!("{stem} - copy.md")
        } else {
            format!("{stem} - copy {number}.md")
        };
        match temp.persist_noclobber(parent.join(&name)) {
            Ok(_) => {
                return Ok(if folder.is_empty() {
                    name
                } else {
                    format!("{folder}/{name}")
                })
            }
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => temp = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    Err(Failure::Io("No available copy name in this folder.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn access_and_lock_errors_suggest_closing_the_file_before_retrying() {
        for code in [5, 32, 33] {
            let failure = Failure::from(io::Error::from_raw_os_error(code));
            assert!(
                matches!(failure, Failure::Io(message) if message.contains("editor") && message.contains("Retry"))
            );
        }
    }

    fn fixture() -> (tempfile::TempDir, Loaded, Toggle) {
        let dir = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let path = "Marketing.md";
        fs::write(dir.path().join(path), include_bytes!("../Marketing.md")).unwrap();
        let doc = browse::open(dir.path(), path).unwrap();
        let Row::Task {
            id,
            label,
            depth,
            done,
            ..
        } = &doc.sections[0].rows[2]
        else {
            panic!()
        };
        (
            dir,
            Loaded::new(path, &doc),
            Toggle {
                id: id.clone(),
                label: label.clone(),
                depth: *depth,
                done: *done,
            },
        )
    }

    #[test]
    fn failed_replacement_keeps_original_and_cleans_temp() {
        let (dir, loaded, toggle) = fixture();
        let draft = loaded
            .replay(&loaded.revision, &[Operation::Task(toggle)])
            .unwrap();
        let result = replace_with(dir.path(), &loaded, &draft.source, |_, _| {
            Err(io::Error::other("injected failure"))
        });
        assert!(matches!(result, Err(Failure::Io(_))));
        assert_eq!(
            fs::read(dir.path().join(&loaded.path)).unwrap(),
            loaded.source
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        replace(dir.path(), &loaded, &draft.source).unwrap();
        let mut expected = loaded.source.clone();
        expected[70] = b'x';
        assert_eq!(fs::read(dir.path().join(&loaded.path)).unwrap(), expected);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn conflict_and_missing_source_never_overwrite_or_recreate() {
        let (dir, loaded, toggle) = fixture();
        let draft = loaded
            .replay(&loaded.revision, &[Operation::Task(toggle)])
            .unwrap();
        let path = dir.path().join(&loaded.path);
        fs::write(&path, "external").unwrap();
        assert!(matches!(
            replace(dir.path(), &loaded, &draft.source),
            Err(Failure::Conflict)
        ));
        assert_eq!(fs::read(&path).unwrap(), b"external");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        fs::remove_file(&path).unwrap();
        assert!(matches!(
            replace(dir.path(), &loaded, &draft.source),
            Err(Failure::Conflict)
        ));
        fs::write(dir.path().join("Marketing - copy.md"), "existing").unwrap();
        let name = copy(dir.path(), &loaded.path, &draft.source).unwrap();
        assert_eq!(name, "Marketing - copy 2.md");
        assert_eq!(fs::read(dir.path().join(name)).unwrap(), draft.source);
        assert_eq!(
            fs::read(dir.path().join("Marketing - copy.md")).unwrap(),
            b"existing"
        );
        assert!(!path.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn queued_additions_keep_notes_and_later_sections_in_place() {
        let input =
            "# List\r\n## Today\r\n- [ ] Parent\r\n  - [x] Child\r\nNote\r\n## Today\r\nLater";
        let doc = zendu2::parse(input.as_bytes().to_vec(), "List").unwrap();
        let loaded = Loaded::new("List.md", &doc);
        let add = |section, text: &str| Operation::AddTask {
            section,
            label: text.into(),
        };
        let operations = [
            add(None, "First"),
            add(Some(0), "A"),
            add(Some(0), "B"),
            add(Some(1), "C"),
            Operation::AddSection {
                title: "Tomorrow".into(),
            },
        ];
        let draft = loaded.replay(&doc.revision, &operations).unwrap();
        assert_eq!(draft.source, b"# List\r\n- [ ] First\r\n## Today\r\n- [ ] Parent\r\n  - [x] Child\r\n- [ ] A\r\n- [ ] B\r\nNote\r\n## Today\r\n- [ ] C\r\nLater\r\n## Tomorrow");
        assert!(loaded
            .replay(&doc.revision, &[add(Some(2), "Unknown")])
            .is_err());
    }

    #[test]
    fn nested_edits_require_the_confirmed_subtree() {
        let (_, loaded, parent) = fixture();
        let child = Operation::AddSubtask {
            id: parent.id,
            label: "Café".into(),
        };
        let doc = loaded.replay(&loaded.revision, &[child]).unwrap();
        let loaded = Loaded::new(&loaded.path, &doc);
        let Row::Task { id, .. } = &doc.sections[0].rows[3] else {
            panic!()
        };
        let doc = loaded
            .replay(
                &doc.revision,
                &[Operation::Rename {
                    id: id.clone(),
                    label: "Café ☕".into(),
                }],
            )
            .unwrap();
        let loaded = Loaded::new(&loaded.path, &doc);
        let Row::Task { id, .. } = &doc.sections[0].rows[2] else {
            panic!()
        };
        let delete = |descendants| Operation::DeleteSubtree {
            id: id.clone(),
            descendants,
        };
        assert_eq!(zendu2::deletion_count(&doc, id), Ok(1));
        assert!(loaded.replay(&doc.revision, &[delete(0)]).is_err());
        let deleted = loaded.replay(&doc.revision, &[delete(1)]).unwrap();
        assert_eq!(deleted.sections[0].rows.len(), 2);
    }

    #[test]
    fn queued_toggles_require_exact_revision_position_and_state() {
        let (_, loaded, toggle) = fixture();
        assert!(matches!(
            loaded.replay("old", &[Operation::Task(toggle.clone())]),
            Err(Failure::Stale)
        ));
        let revision = &loaded.revision;
        let mut second = toggle.clone();
        assert!(matches!(
            loaded.replay(
                revision,
                &[
                    Operation::Task(toggle.clone()),
                    Operation::Task(second.clone())
                ]
            ),
            Err(Failure::Stale)
        ));
        second.done = true;
        assert_eq!(
            loaded
                .replay(
                    revision,
                    &[Operation::Task(toggle.clone()), Operation::Task(second)]
                )
                .unwrap()
                .source,
            loaded.source
        );
        let mut ambiguous = toggle;
        ambiguous.id = format!("{revision}:1");
        assert!(matches!(
            loaded.replay(revision, &[Operation::Task(ambiguous)]),
            Err(Failure::Stale)
        ));
    }
}
