# Zendu2

Zendu2 is a Windows desktop app for local Markdown checklists. It works offline without an account or Git. Each checklist is an ordinary UTF-8 `.md` file that you can read and edit without the app.

## Open a workspace

Choose a workspace with **Open folder** or switch with **Settings → Change folder**. Expand folders to browse Markdown checklists. Click a checkbox or press Space on it to toggle and save locally. Zendu2 watches the selected folder and its subfolders, and checks again on window focus. External edits reload automatically when there is no draft. If automatic updates are unavailable, use **Refresh**. Hidden entries, links and junctions are excluded. Browsing alone does not write to the workspace.

Wait for **Saved locally** before pulling or editing externally. This does not commit or push to Git. Zendu2 checks the original bytes immediately before atomic replacement, but there is still a small race with concurrent writers. If the file changed or disappeared, **Save my version as a copy** includes unsubmitted checklist text in a new sibling file. Alternatively, confirm **Reload from disk** to discard the draft. A missing file is not recreated. For I/O errors, restore access and retry. Switching lists or closing the window waits for pending saves. If a save fails, the draft stays open until you resolve the error. Finish unsubmitted text with Enter or cancel with Escape before leaving.

## Creating checklists

Click the workspace name to target the root, or select a folder in the sidebar. **New folder** selects the newly created folder. **New checklist** adds `.md` if needed and opens the new file. Existing names are never overwritten.

Use **Add section** to append a heading. Enter a task in the first input for ungrouped tasks or beneath a section for grouped tasks. Press Enter to save and keep typing, or Escape to cancel the current input.

Click a task label or press F2 on its checkbox to rename it. Enter or leaving the field saves valid text; Escape cancels. Use the row’s **…** actions to add a subtask or confirm deletion of the task and all its descendants. When notes interrupt a subtree, deletion is disabled. Choose **Open in Notepad** to review the file externally, then use **Refresh**.

## Move sections

Use **… → Move up** or **Move down** beside a section heading to swap it with a neighboring section, including its tasks, subtasks and notes. A move never changes which tasks belong to a section, even when the section is empty. A direction is disabled when there is no neighboring group that way. A bare Markdown heading (`##`) marks the start of **Ungrouped** below a named section. Moving the ungrouped tasks back to the top removes that separator.

## Zen mode

Choose **… → Zen mode** on an unfinished task to show just its label. Hover over the bottom button or press Tab to reveal **Mark as done**. It checks only that task and returns to the list. Press Escape or click **×** to leave without changing it.

## Back up and restore with Git

Git is optional and managed outside Zendu2. **Saved locally** means the file is on disk, not that it has been backed up.

1. **Back up:** Open your local checkout as the workspace. After saving, inspect the changes in GitHub Desktop (or `git diff` and `git status`). Include any new Markdown files you want to keep. Commit, then push and confirm the push succeeded.
2. **Restore on another computer:** Clone the remote into a new folder, then select that folder in Zendu2. Workspace paths and the last open checklist are local to each computer, not part of the backup.
3. **Update an existing checkout:** Finish drafts, wait for **Saved locally** and commit local work before pulling or switching branches. A clean checklist reloads automatically. Use **Refresh** if needed.
4. **Recover a draft:** If the file changed during editing, choose **Save my version as a copy**. Compare the sibling copy with the pulled file before reconciling them manually. Git conflict markers block editing until you resolve them externally and refresh.

## Run the Windows build

Run `Zendu2_0.1.0_x64-setup.exe` to install, then launch Zendu2 from Windows. You do not need Node.js, Rust or a development server to use the app. Windows needs the Microsoft Edge WebView2 Runtime; installation may require a download if it is missing.

## Windows development prerequisites

- Node.js 22.12+ (22 LTS or newer LTS) with npm
- Visual Studio 2022 Build Tools with **Desktop development with C++** and a Windows SDK
- Microsoft Edge WebView2 Runtime
- Stable Rust and Cargo via rustup with the MSVC toolchain

See the [Tauri Windows setup guide](https://v2.tauri.app/start/prerequisites/). Open a new PowerShell window after installation. Initial dependency downloads require network access.

## Development

From the project root:

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

The desktop command starts Vite on `127.0.0.1:1420`. Do not start a separate Vite server first. Close the window to stop development. `npm.cmd run dev` previews only the shell in a browser; the native picker requires the desktop app.

## Build the Windows x64 installer

On Windows x64, after `npm.cmd ci`, run `npm.cmd run tauri build -- --bundles nsis`. The installer is written to `src-tauri/target/release/bundle/nsis/Zendu2_0.1.0_x64-setup.exe`. The first build may download packaging tools.

## Checks

Close the development app before running the full Rust test suite so Windows can replace the debug executable.

```powershell
npm.cmd test
npm.cmd run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

Choose an empty disposable folder and restart. The folder should reopen and remain empty. Cancel **Settings → Change folder** to keep the selection. Move the folder while the app is closed and relaunch: use **Retry** after restoring it or **Choose another folder**. Zendu2 never recreates a missing workspace.

Windows stores the absolute folder path, relative checklist path and local preferences in `%APPDATA%\plus.peter.zendu2\settings.toml`, outside the workspace. If settings are malformed, correct them and retry, or choose another folder to replace them.
