use crate::save::{self, Failure, Loaded, Operation};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Workspace {
    handle: String,
    name: String,
    path: PathBuf,
    #[serde(skip)]
    root: PathBuf,
    last_checklist: Option<String>,
}

#[derive(Deserialize, Serialize)]
struct Settings {
    workspace: PathBuf,
    last_checklist: Option<String>,
    #[serde(default = "system_theme")]
    theme: String,
    #[serde(default = "enabled")]
    auto_save: bool,
}

fn system_theme() -> String {
    "system".into()
}
fn enabled() -> bool {
    true
}

pub struct Workspaces {
    config: PathBuf,
    active: Option<Workspace>,
    loaded: Option<Loaded>,
    watcher: Option<notify::RecommendedWatcher>,
}

impl Workspaces {
    pub fn new(config: PathBuf) -> Self {
        Self {
            config,
            active: None,
            loaded: None,
            watcher: None,
        }
    }

    fn settings(&self, replace_invalid: bool) -> Result<Option<Settings>, String> {
        let file = self.config.join("settings.toml");
        match fs::read_to_string(&file) {
            Ok(text) => match toml::from_str(&text) {
                Ok(settings) => Ok(Some(settings)),
                Err(_) if replace_invalid => Ok(None),
                Err(_) => Err(format!("Invalid settings in {}. Repair the file and retry, or choose another folder to replace the settings.", file.display())),
            },
            Err(e) if replace_invalid && e.kind() == io::ErrorKind::InvalidData => Ok(None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Cannot read {}: {e}", file.display())),
        }
    }

    fn validate(&self, root: &Path) -> Result<PathBuf, String> {
        if !root.is_absolute() || root.to_str().is_none() {
            return Err("The workspace must be an absolute Unicode path.".into());
        }
        fs::read_dir(root).map_err(|e| {
            let reason = match e.kind() {
                io::ErrorKind::NotFound => "Folder not found",
                io::ErrorKind::PermissionDenied => "Access denied",
                _ => "Folder unavailable",
            };
            format!(
                "{reason}: {}. Restore access and retry, or choose another folder.",
                root.display()
            )
        })?;
        // Check the existing ancestor before creating even the settings directory.
        let resolved = root.canonicalize().map_err(|e| e.to_string())?;
        let ancestor = self
            .config
            .ancestors()
            .find(|p| p.exists())
            .ok_or("Configuration directory unavailable")?;
        if ancestor
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(&resolved)
        {
            return Err(
                "Choose a folder that does not contain Zendu2’s settings directory.".into(),
            );
        }
        Ok(resolved)
    }

    fn activate(&mut self, settings: Settings, root: PathBuf) -> Workspace {
        let path = settings.workspace;
        let workspace = Workspace {
            handle: Uuid::new_v4().to_string(),
            root,
            last_checklist: settings.last_checklist,
            name: path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            path,
        };
        self.watcher = None;
        self.loaded = None;
        self.active = Some(workspace.clone());
        workspace
    }

    pub fn restore(&mut self) -> Result<Option<Workspace>, String> {
        let Some(settings) = self.settings(false)? else {
            self.watcher = None;
            self.loaded = None;
            self.active = None;
            return Ok(None);
        };
        let root = self.validate(&settings.workspace)?;
        Ok(Some(self.activate(settings, root)))
    }

    pub fn check(&self) -> Result<Option<Workspace>, String> {
        if let Some(active) = &self.active {
            self.require(&active.handle)?;
        }
        Ok(self.active.clone())
    }

    pub fn choose(&mut self, selected: Option<PathBuf>) -> Result<Option<Workspace>, String> {
        let Some(root) = selected else {
            return Ok(None);
        };
        let resolved = self.validate(&root)?;
        let mut settings = self.settings(true)?.unwrap_or_else(|| Settings {
            workspace: root.clone(),
            last_checklist: None,
            theme: system_theme(),
            auto_save: true,
        });
        if settings.workspace != root {
            settings.last_checklist = None;
        }
        settings.workspace = root;
        self.save_settings(&settings)?;
        Ok(Some(self.activate(settings, resolved)))
    }

    fn require(&self, handle: &str) -> Result<&Workspace, String> {
        let active = self
            .active
            .as_ref()
            .filter(|w| w.handle == handle)
            .ok_or("Workspace has changed. Reopen the folder.")?;
        if self.validate(&active.path)? != active.root {
            return Err("The workspace now points to a different folder. Choose it again.".into());
        }
        Ok(active)
    }

    pub fn watch(
        &mut self,
        handle: &str,
        signal: impl Fn(bool) + Send + 'static,
    ) -> Result<(), String> {
        let root = &self.require(handle)?.root;
        self.watcher = Some(crate::watch::start(root, signal)?);
        Ok(())
    }

    // Probe without replacing the snapshot: a draft can start while the read is in flight.
    pub fn changed(&self, handle: &str, path: &str, revision: &str) -> Result<bool, String> {
        let active = self.require(handle)?;
        let loaded = self
            .loaded
            .as_ref()
            .filter(|file| file.path == path && file.revision == revision)
            .ok_or("The selected checklist changed.")?;
        let file = crate::browse::resolve(&active.root, path)?;
        fs::read(file)
            .map(|bytes| bytes != loaded.source)
            .map_err(|e| e.to_string())
    }

    pub fn list_tree(&self, handle: &str) -> Result<Vec<crate::browse::Entry>, String> {
        crate::browse::list(&self.require(handle)?.root)
    }

    pub fn open_checklist(&mut self, handle: &str, path: &str) -> Result<zendu2::Document, String> {
        let active = self.require(handle)?;
        let document = crate::browse::open(&active.root, path)?;
        if active.last_checklist.as_deref() != Some(path) {
            let mut settings = self
                .settings(false)?
                .filter(|s| s.workspace == active.path)
                .ok_or("Workspace settings changed. Reopen the folder.")?;
            settings.last_checklist = Some(path.to_owned());
            self.save_settings(&settings)?;
            if let Some(active) = &mut self.active {
                active.last_checklist = settings.last_checklist;
            }
        }
        self.loaded = Some(Loaded::new(path, &document));
        Ok(document)
    }

    pub fn create(
        &self,
        handle: &str,
        parent: &str,
        name: &str,
        folder: bool,
    ) -> Result<String, String> {
        crate::create::create(&self.require(handle)?.root, parent, name, folder)
    }

    pub fn deletion_preview(
        &self,
        handle: &str,
        path: &str,
        id: &str,
    ) -> Result<Option<usize>, String> {
        self.require(handle)?;
        let loaded = self
            .loaded
            .as_ref()
            .filter(|file| file.path == path)
            .ok_or("Checklist changed. Refresh first.")?;
        let doc =
            zendu2::parse(loaded.source.clone(), "").map_err(|_| "Cannot parse checklist.")?;
        match zendu2::deletion_count(&doc, id) {
            Ok(count) => Ok(Some(count)),
            Err(zendu2::EditError::Ambiguous) => Ok(None),
            Err(_) => Err("Task changed. Refresh first.".into()),
        }
    }

    pub fn open_external(&self, handle: &str, path: &str) -> Result<(), String> {
        let active = self.require(handle)?;
        if !self.loaded.as_ref().is_some_and(|file| file.path == path) {
            return Err("Select a checklist first.".into());
        }
        let file = crate::browse::resolve(&active.root, path)?;
        if !file.is_file() {
            return Err("Checklist unavailable.".into());
        }
        let windows = std::env::var_os("SystemRoot").ok_or("Windows directory unavailable.")?;
        std::process::Command::new(PathBuf::from(windows).join("System32/notepad.exe"))
            .arg(active.path.join(path))
            .spawn()
            .map_err(|e| format!("Cannot open Notepad: {e}"))?;
        Ok(())
    }

    pub fn save_edits(
        &mut self,
        handle: &str,
        path: &str,
        revision: &str,
        operations: &[Operation],
        as_copy: bool,
    ) -> Result<(String, zendu2::Document), Failure> {
        let active = self.require(handle).map_err(Failure::Io)?;
        let loaded = self
            .loaded
            .as_ref()
            .filter(|file| file.path == path)
            .ok_or(Failure::Stale)?;
        let draft = loaded.replay(revision, operations)?;
        if as_copy {
            let copy = save::copy(&active.root, path, &draft.source)?;
            return Ok((copy, draft));
        }
        save::replace(&active.root, loaded, &draft.source)?;
        self.loaded = Some(Loaded::new(path, &draft));
        Ok((path.to_owned(), draft))
    }

    fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        let text = toml::to_string(settings).map_err(|e| e.to_string())?;
        self.save(&text)
            .map_err(|e| format!("Cannot save workspace settings: {e}"))
    }

    fn save(&self, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.config)?;
        let mut temp = NamedTempFile::new_in(&self.config)?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(self.config.join("settings.toml"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_probe_ignores_acknowledged_saves_and_preserves_the_loaded_draft() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("workspace");
        fs::create_dir(&root).unwrap();
        let mut session = Workspaces::new(dir.path().join("config"));
        let handle = session.choose(Some(root.clone())).unwrap().unwrap().handle;
        let path = session.create(&handle, "", "Test", false).unwrap();
        let opened = session.open_checklist(&handle, &path).unwrap();
        let edit = Operation::AddTask {
            section: None,
            label: "Mine".into(),
        };
        let (_, saved) = session
            .save_edits(&handle, &path, &opened.revision, &[edit], false)
            .unwrap();
        assert!(!session.changed(&handle, &path, &saved.revision).unwrap());
        fs::write(root.join(&path), "External").unwrap();
        assert!(session.changed(&handle, &path, &saved.revision).unwrap());
        assert_eq!(session.loaded.as_ref().unwrap().source, saved.source);
        assert!(session.changed("expired", &path, &saved.revision).is_err());
    }

    #[test]
    fn lists_metadata_and_remembers_only_successfully_opened_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Demo");
        let config = temp.path().join("config");
        for folder in ["peter.plus", "Personal", ".git", ".hidden"] {
            fs::create_dir_all(root.join(folder)).unwrap();
            fs::write(
                root.join(folder).join("Marketing.md"),
                include_bytes!("../Marketing.md"),
            )
            .unwrap();
        }
        for file in ["Inbox.MD", "ignore.txt", ".private.md"] {
            fs::write(root.join(file), b"").unwrap();
        }
        fs::write(root.join("bad.md"), [0xff]).unwrap();
        fs::write(root.join("Conflict.md"), "<<<<<<< HEAD").unwrap();
        let mut session = Workspaces::new(config.clone());
        let handle = session.choose(Some(root.clone())).unwrap().unwrap().handle;
        let tree = session.list_tree(&handle).unwrap();
        assert_eq!(
            tree.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Personal", "peter.plus", "bad", "Conflict", "Inbox"]
        );
        assert_eq!(
            tree[0].children.as_ref().unwrap()[0].path,
            "Personal/Marketing.md"
        );
        let empty = session.open_checklist(&handle, "Inbox.MD").unwrap();
        assert_eq!(empty.title, "Inbox");
        assert!(empty.sections.is_empty());
        for path in ["Personal/Marketing.md", "peter.plus/Marketing.md"] {
            let doc = session.open_checklist(&handle, path).unwrap();
            assert_eq!(doc.source, include_bytes!("../Marketing.md"));
            assert_eq!(
                session
                    .settings(false)
                    .unwrap()
                    .unwrap()
                    .last_checklist
                    .as_deref(),
                Some(path)
            );
        }
        for invalid in [
            "bad.md",
            "Conflict.md",
            "ignore.txt",
            ".private.md",
            ".git/Marketing.md",
            "../Inbox.MD",
            "Personal/../Inbox.MD",
            "Personal\\Marketing.md",
            "/Inbox.MD",
            "C:/Inbox.MD",
            "Inbox.MD:stream.md",
        ] {
            assert!(
                session.open_checklist(&handle, invalid).is_err(),
                "accepted {invalid}"
            );
        }
        let mut restart = Workspaces::new(config);
        let restored = restart.restore().unwrap().unwrap();
        assert_eq!(
            restored.last_checklist.as_deref(),
            Some("peter.plus/Marketing.md")
        );
        let next = temp.path().join("Next");
        fs::create_dir(&next).unwrap();
        fs::write(next.join("Inbox.MD"), "# Other").unwrap();
        assert!(session
            .choose(Some(next))
            .unwrap()
            .unwrap()
            .last_checklist
            .is_none());
        assert!(session.list_tree(&handle).is_err());
        assert!(session.open_checklist(&handle, "Inbox.MD").is_err());
    }

    #[test]
    fn rechecks_redirected_directory_after_listing() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Demo");
        let child = root.join("Nested");
        let outside = temp.path().join("Outside");
        fs::create_dir_all(&child).unwrap();
        fs::write(child.join("Inbox.md"), "# Inbox").unwrap();
        let mut session = Workspaces::new(temp.path().join("config"));
        let handle = session.choose(Some(root.clone())).unwrap().unwrap().handle;
        assert_eq!(session.list_tree(&handle).unwrap().len(), 1);
        fs::rename(&child, &outside).unwrap();
        #[cfg(windows)]
        {
            use std::process::Command;
            assert!(Command::new("cmd")
                .args(["/d", "/c", "mklink", "/J"])
                .arg(&child)
                .arg(&outside)
                .status()
                .unwrap()
                .success());
            let hidden = root.join("Hidden.md");
            fs::write(&hidden, "Hidden").unwrap();
            assert!(Command::new("attrib")
                .arg("+h")
                .arg(hidden)
                .status()
                .unwrap()
                .success());
            assert!(session.open_checklist(&handle, "Hidden.md").is_err());
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &child).unwrap();
        assert!(session.open_checklist(&handle, "Nested/Inbox.md").is_err());
        assert!(session.list_tree(&handle).unwrap().is_empty());
    }

    #[test]
    fn restart_move_retry_and_recover_without_workspace_writes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("Café 工作 todos");
        let moved = temp.path().join("Moved");
        let config = temp.path().join("config");
        fs::create_dir(&root).unwrap();
        let mut session = Workspaces::new(config.clone());
        assert_eq!(session.restore().unwrap(), None);
        assert_eq!(session.choose(None).unwrap(), None);
        assert!(!config.exists());
        let selected = session.choose(Some(root.clone())).unwrap().unwrap();
        assert_eq!(selected.name, "Café 工作 todos");
        let mut restarted = Workspaces::new(config.clone());
        assert_eq!(restarted.restore().unwrap().unwrap().path, root);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        fs::rename(&root, &moved).unwrap();
        assert!(restarted.check().is_err());
        let mut recovery = Workspaces::new(config);
        assert!(recovery.restore().is_err());
        assert!(!root.exists());
        fs::rename(&moved, &root).unwrap();
        assert_eq!(recovery.restore().unwrap().unwrap().path, root);
        fs::rename(&root, &moved).unwrap();
        recovery.choose(Some(moved.clone())).unwrap();
        assert_eq!(recovery.restore().unwrap().unwrap().path, moved);
        assert!(!root.exists());
        assert_eq!(fs::read_dir(moved).unwrap().count(), 0);
    }

    #[test]
    fn cancel_and_failure_keep_selection_success_replaces_handle_and_keeps_preferences() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join("config");
        let first = temp.path().join("A");
        let second = temp.path().join("B");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let mut session = Workspaces::new(config.clone());
        let old = session.choose(Some(first)).unwrap().unwrap();
        let file = config.join("settings.toml");
        let before = fs::read(&file).unwrap();
        assert_eq!(session.choose(None).unwrap(), None);
        assert!(session.choose(Some(temp.path().join("missing"))).is_err());
        assert_eq!(session.check().unwrap().as_ref(), Some(&old));
        assert_eq!(fs::read(&file).unwrap(), before);
        let mut prefs = session.settings(false).unwrap().unwrap();
        prefs.auto_save = false;
        fs::write(&file, toml::to_string(&prefs).unwrap()).unwrap();
        let new = session.choose(Some(second)).unwrap().unwrap();
        assert_ne!(new.handle, old.handle);
        assert_eq!(session.check().unwrap(), Some(new));
        assert!(!session.settings(false).unwrap().unwrap().auto_save);
    }

    #[test]
    fn malformed_settings_are_untouched_until_explicit_choice() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join("config");
        fs::create_dir(&config).unwrap();
        let file = config.join("settings.toml");
        let mut session = Workspaces::new(config);
        for bad in ["workspace = [", "workspace = 'relative'"] {
            fs::write(&file, bad).unwrap();
            assert!(session.restore().is_err());
            session.choose(None).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), bad);
        }
        fs::write(&file, "[broken").unwrap();
        let root = temp.path().join("empty");
        fs::create_dir(&root).unwrap();
        session.choose(Some(root.clone())).unwrap();
        assert_eq!(session.restore().unwrap().unwrap().path, root);
    }

    #[test]
    fn refuses_config_inside_workspace_and_failed_settings_save() {
        let temp = tempfile::tempdir().unwrap();
        let config = temp.path().join("config");
        let mut session = Workspaces::new(config.clone());
        assert!(session.choose(Some(temp.path().to_owned())).is_err());
        assert!(!config.exists());
        let root = temp.path().join("empty");
        fs::create_dir(&root).unwrap();
        fs::write(&config, "not a directory").unwrap();
        assert!(session.choose(Some(root)).is_err());
        assert!(session.active.is_none());
    }
}
