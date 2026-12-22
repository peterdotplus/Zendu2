use crate::browse;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tempfile::NamedTempFile;

fn validate(name: &str) -> Result<(), String> {
    if name.trim().is_empty()
        || name.starts_with('.')
        || name.ends_with([' ', '.'])
        || name.encode_utf16().count() > 255
    {
        return Err(
            "Use a visible name of at most 255 characters without a trailing space or dot.".into(),
        );
    }
    if name
        .chars()
        .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return Err(
            "Enter a single name without path separators or invalid Windows characters.".into(),
        );
    }
    let device = name
        .split('.')
        .next()
        .unwrap()
        .trim_end()
        .to_ascii_uppercase();
    let port = device
        .strip_prefix("COM")
        .or_else(|| device.strip_prefix("LPT"));
    if matches!(
        device.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || port.is_some_and(|s| s.chars().count() == 1 && "123456789¹²³".contains(s))
    {
        return Err("Windows reserves this name. Choose another.".into());
    }
    Ok(())
}

fn checklist_name(input: &str) -> Result<(String, &str), String> {
    let mut title = input;
    while let Some((stem, ext)) = title.rsplit_once('.') {
        if !ext.eq_ignore_ascii_case("md") {
            break;
        }
        title = stem;
    }
    validate(title)?;
    let name = format!("{title}.md");
    validate(&name)?;
    Ok((name, title))
}

fn create_file(path: &Path, title: &str) -> io::Result<()> {
    let mut file = NamedTempFile::new_in(path.parent().unwrap())?;
    writeln!(file, "# {title}")?;
    file.flush()?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

pub fn create(root: &Path, parent: &str, input: &str, folder: bool) -> Result<String, String> {
    let directory = if parent.is_empty() {
        root.to_path_buf()
    } else {
        browse::resolve(root, parent)?
    };
    if !directory.is_dir() {
        return Err("Select an existing folder.".into());
    }
    let (name, title) = if folder {
        validate(input)?;
        (input.to_owned(), input)
    } else {
        checklist_name(input)?
    };
    let path = directory.join(&name);
    let result = if folder {
        fs::create_dir(&path)
    } else {
        create_file(&path, title)
    };
    result.map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists || path.exists() {
            format!("{name} already exists. Choose another name.")
        } else {
            format!("Couldn’t create {name}: {e}")
        }
    })?;
    Ok(if parent.is_empty() {
        name
    } else {
        format!("{parent}/{name}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_windows_names_cannot_create_files_or_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in [
            "", " ", ".", "..", ".git", "NUL", "CoN.txt", "com1.md", "LPT²", "AUX .txt", "a/b",
            "a\\b", "C:other", "a*", "a\nb", "name.", "name ",
        ] {
            for folder in [true, false] {
                assert!(create(&root, "", name, folder).is_err(), "{name}");
            }
        }
        assert!(create(&root, "..", "outside", false).is_err());
        assert!(create(&root, "missing", "outside", false).is_err());
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn creates_once_without_truncating_or_leaving_temporary_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let parent = create(&root, "", "peter.plus", true).unwrap();
        assert!(create(&root, "", "peter.plus", true).is_err());
        let file = create(&root, &parent, "Café.MD.md", false).unwrap();
        assert_eq!(file, "peter.plus/Café.md");
        assert_eq!(fs::read(root.join(&file)).unwrap(), "# Café\n".as_bytes());
        fs::write(root.join(&file), "keep this").unwrap();
        for name in ["Café", "Café.md", "Café.MD"] {
            assert!(create(&root, &parent, name, false).is_err());
        }
        assert_eq!(fs::read(root.join(&file)).unwrap(), b"keep this");
        assert_eq!(fs::read_dir(root.join(parent)).unwrap().count(), 1);
    }
}
