# Zendu2

Windows desktop checklist shell built with Tauri 2, React, strict TypeScript, Tailwind CSS and Zustand. Choose a workspace with **Open folder** or switch with **Settings → Change folder**. Expand folders to browse Markdown checklists. Click a checkbox or press Space on it to toggle and save locally. Zendu2 watches the selected folder and its subfolders, and checks again on window focus. External edits reload automatically when there is no draft. If automatic updates are unavailable, use **Refresh**. Hidden entries, links and junctions are excluded. Browsing alone does not write to the workspace.

Wait for **Saved locally** before pulling or editing externally. This does not commit or push to Git. Zendu2 checks the original bytes immediately before atomic replacement, but there is still a small race with concurrent writers. If the file changed or disappeared, **Save my version as a copy** includes unsubmitted checklist text in a new sibling file. Alternatively, confirm **Reload from disk** to discard the draft. A missing file is not recreated. For I/O errors, restore access and retry. Switching lists or closing the window waits for pending saves. If a save fails, the draft stays open until you resolve the error. Finish unsubmitted text with Enter or cancel with Escape before leaving.

## Creating checklists

Click the workspace name to target the root, or select a folder in the sidebar. **New folder** selects the newly created folder. **New checklist** adds `.md` if needed and opens the new file. Existing names are never overwritten.

Use **Add section** to append a heading. Enter a task in the first input for ungrouped tasks or beneath a section for grouped tasks. Press Enter to save and keep typing, or Escape to cancel the current input.

Click a task label or press F2 on its checkbox to rename it. Enter or leaving the field saves valid text; Escape cancels. Use the row’s **…** actions to add a subtask or confirm deletion of the task and all its descendants. When notes interrupt a subtree, deletion is disabled. Choose **Open in Notepad** to review the file externally, then use **Refresh**.

## Windows prerequisites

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

## Checks

```powershell
npm.cmd test
npm.cmd run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

Choose an empty disposable folder and restart. The folder should reopen and remain empty. Cancel **Settings → Change folder** to keep the selection. Move the folder while the app is closed and relaunch: use **Retry** after restoring it or **Choose another folder**. Zendu2 never recreates a missing workspace.

Windows stores the absolute folder path, relative checklist path and local preferences in `%APPDATA%\plus.peter.zendu2\settings.toml`, outside the workspace. If settings are malformed, correct them and retry, or choose another folder to replace them.
