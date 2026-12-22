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
}

#[derive(Deserialize, Serialize)]
struct Settings {
    workspace: PathBuf,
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
}

impl Workspaces {
    pub fn new(config: PathBuf) -> Self {
        Self {
            config,
            active: None,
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

    fn validate(&self, root: &Path) -> Result<(), String> {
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
            .starts_with(resolved)
        {
            return Err(
                "Choose a folder that does not contain Zendu2’s settings directory.".into(),
            );
        }
        Ok(())
    }

    fn activate(&mut self, path: PathBuf) -> Workspace {
        let workspace = Workspace {
            handle: Uuid::new_v4().to_string(),
            name: path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            path,
        };
        self.active = Some(workspace.clone());
        workspace
    }

    pub fn restore(&mut self) -> Result<Option<Workspace>, String> {
        let Some(settings) = self.settings(false)? else {
            self.active = None;
            return Ok(None);
        };
        self.validate(&settings.workspace)?;
        Ok(Some(self.activate(settings.workspace)))
    }

    pub fn check(&self) -> Result<Option<Workspace>, String> {
        if let Some(active) = &self.active {
            self.validate(&active.path)?;
        }
        Ok(self.active.clone())
    }

    pub fn choose(&mut self, selected: Option<PathBuf>) -> Result<Option<Workspace>, String> {
        let Some(root) = selected else {
            return Ok(None);
        };
        self.validate(&root)?;
        let mut settings = self.settings(true)?.unwrap_or_else(|| Settings {
            workspace: root.clone(),
            theme: system_theme(),
            auto_save: true,
        });
        settings.workspace = root.clone();
        let text = toml::to_string(&settings).map_err(|e| e.to_string())?;
        self.save(&text)
            .map_err(|e| format!("Cannot save workspace settings: {e}"))?;
        Ok(Some(self.activate(root)))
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
