# Zendu2

Windows desktop checklist shell built with Tauri 2, React, strict TypeScript, Tailwind CSS and Zustand. Rust parses the embedded `src-tauri/Marketing.md` sample for the read-only desktop view. This version does not select, create or remember a workspace.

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

The desktop command starts Vite on `127.0.0.1:1420`. Do not start a separate Vite server first. Close the window to stop development. `npm.cmd run dev` previews only the shell in a browser; the sample requires the desktop Rust command.

## Checks

```powershell
npm.cmd run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

In the desktop window, Tab to **Sample checklist** and press Enter. Expect Marketing, 2 of 6 completed, and disabled file and editing controls. Resize to check wrapping and sidebar navigation. Close and relaunch: the main pane should be empty again, with no workspace created.
