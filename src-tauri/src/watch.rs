use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::Path,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

fn relevant(root: &Path, event: &Event) -> bool {
    if event.need_rescan() {
        return true;
    }
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    event.paths.is_empty()
        || event.paths.iter().any(|path| {
            let relative = path.strip_prefix(root).unwrap_or(path);
            !relative.iter().any(|part| {
                let name = part.to_string_lossy();
                name.starts_with('.')
                    || name.starts_with("~$")
                    || name.ends_with('~')
                    || name.to_ascii_lowercase().ends_with(".tmp")
            })
        })
}

// Dropping the watcher disconnects its sender, stopping the grouping thread.
pub fn start(
    root: &Path,
    signal: impl Fn(bool) + Send + 'static,
) -> Result<RecommendedWatcher, String> {
    let (tx, rx) = mpsc::channel();
    let watched = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        let failed = match result {
            Ok(event) if !relevant(&watched, &event) => return,
            Ok(_) => false,
            Err(_) => true,
        };
        let _ = tx.send(failed);
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;
    thread::Builder::new()
        .name("workspace-events".into())
        .spawn(move || {
            while let Ok(mut failed) = rx.recv() {
                let start = Instant::now();
                // Wait for quiet after editor rename bursts, but don't starve continuous changes.
                while start.elapsed() < Duration::from_millis(700) {
                    match rx.recv_timeout(Duration::from_millis(140)) {
                        Ok(error) => failed |= error,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(mpsc::RecvTimeoutError::Timeout) => break,
                    }
                }
                signal(failed);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_temp_and_git_but_keeps_final_rename() {
        let root = Path::new("workspace");
        for temp in [
            ".git/index",
            "personal/.tmp123",
            "file.tmp",
            "file.md~",
            "~$file.md",
        ] {
            let event = Event::new(EventKind::Any).add_path(root.join(temp));
            assert!(!relevant(root, &event));
            assert!(relevant(
                root,
                &event.add_path(root.join("personal/file.md"))
            ));
        }
    }

    #[test]
    fn observes_nested_changes_and_stops_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("nested");
        std::fs::create_dir(&nested).unwrap();
        let (tx, rx) = mpsc::channel();
        let watcher = start(dir.path(), move |failed| {
            let _ = tx.send(failed);
        })
        .unwrap();
        std::fs::write(nested.join("Inbox.md"), "# Inbox").unwrap();
        assert!(!rx.recv_timeout(Duration::from_secs(5)).unwrap());
        drop(watcher);
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(3)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }
}
