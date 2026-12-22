use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use zendu2::{parse, Document, ParseError};

#[derive(Debug, Serialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub children: Option<Vec<Entry>>,
}

fn visible(name: &str, metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & (HIDDEN | REPARSE_POINT) != 0 {
            return false;
        }
    }
    !name.starts_with('.') && !metadata.is_symlink()
}

fn markdown(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md"))
}

// Only accept the slash-separated paths emitted by the tree. Recheck every
// component on access: a previously listed directory can become a junction.
pub fn resolve(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    for name in relative.split('/') {
        if name.is_empty()
            || name.starts_with('.')
            || name.contains(['\\', ':', '\0'])
            || name.ends_with(['.', ' '])
        {
            return Err("Invalid workspace path.".into());
        }
        path.push(name);
        let metadata =
            fs::symlink_metadata(&path).map_err(|_| "Item unavailable. Refresh the workspace.")?;
        if !visible(name, &metadata)
            || path
                .canonicalize()
                .map_err(|_| "Cannot resolve workspace path.")?
                != path
        {
            return Err("Hidden or redirected paths cannot be opened.".into());
        }
    }
    Ok(path)
}

pub fn list(root: &Path) -> Result<Vec<Entry>, String> {
    scan(root, "")
}

fn scan(root: &Path, prefix: &str) -> Result<Vec<Entry>, String> {
    let directory = if prefix.is_empty() {
        root.to_path_buf()
    } else {
        resolve(root, prefix)?
    };
    let mut entries = Vec::new();
    for item in fs::read_dir(directory).map_err(|_| format!("Cannot browse folder: {prefix}"))? {
        let item = item.map_err(|_| "Folder changed. Please refresh.")?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        let Ok(metadata) = item.metadata() else {
            continue;
        };
        if !visible(&name, &metadata) {
            continue;
        }
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        if metadata.is_dir() {
            let children = scan(root, &path)?;
            entries.push(Entry {
                name,
                path,
                children: Some(children),
            });
        } else if metadata.is_file() && markdown(&name) {
            entries.push(Entry {
                name: name[..name.len() - 3].to_owned(),
                path,
                children: None,
            });
        }
    }
    entries.sort_by_cached_key(|e| (e.children.is_none(), e.name.to_lowercase(), e.name.clone()));
    Ok(entries)
}

pub fn open(root: &Path, relative: &str) -> Result<Document, String> {
    if !markdown(relative) {
        return Err("Select a Markdown checklist.".into());
    }
    let path = resolve(root, relative)?;
    if !path.is_file() {
        return Err("Select a Markdown file.".into());
    }
    let bytes = fs::read(&path).map_err(|_| "Cannot read checklist. Check access and refresh.")?;
    let fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Invalid file name.")?;
    parse(bytes, fallback).map_err(|e| match e {
        ParseError::InvalidUtf8 => {
            "This file isn’t valid UTF-8. Repair it externally and refresh.".into()
        }
        ParseError::Conflict => "Resolve Git conflict markers externally and refresh.".into(),
    })
}
