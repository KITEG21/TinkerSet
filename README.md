# TinkerSet

**Bulk file organizer for Windows and Linux, built visually or from a plain-language request.**
Filter files by name, extension, size or date, then rename, move, copy or delete them in one go, with a live preview of every change before anything touches the disk.

[**⬇ Download the latest release**](https://github.com/KITEG21/TinkerSet/releases/latest)

![TinkerSet editor: renaming episodes with a regex capture and a live preview](docs/screenshots/editor.png)

## Features

- **Visual workflow editor.** Combine filters (extension, name contains / equals / regex, size, modified date, files vs folders) with an ordered chain of actions.
- **Live preview.** Every edit recomputes the before → after list, including name conflicts (`photo (1).jpg`), copies and deletions. The preview and the real run share one planner, so what you see is what you get.
- **Rename modes.** Find and replace, templates (`{name}`, `{ext}`, regex captures `{1}`, `{2}`…) and sequential numbering with padding, prefix and suffix (natural sort: `ep 2` comes before `ep 10`).
- **Safe by design.** Changes only run after a review dialog. Existing files are never overwritten, deletions go to the Recycle Bin / Trash, and folders are processed after their contents so nested renames don't break.
- **AI assistant.** Describe the task ("copy videos larger than 100 MB to ./backup", "numera las carpetas con 2 dígitos") and it fills in the editor for you to review. Works with Groq, OpenAI, a local Ollama model or any OpenAI-compatible API. It also works **offline** with a built-in rule-based interpreter (English and Spanish), with no API key.
- **Small and native.** Rust core with the system webview (WebView2 on Windows, WebKitGTK on Linux), no runtime to install.

| AI assistant (offline rules)                                                         | Review before applying                                             |
| ------------------------------------------------------------------------------------ | ------------------------------------------------------------------ |
| ![AI assistant turning a request into a workflow](docs/screenshots/ai-assistant.png) | ![Review dialog listing every change](docs/screenshots/review.png) |

| AI provider settings                                   | Dark theme                               |
| ------------------------------------------------------ | ---------------------------------------- |
| ![AI provider settings](docs/screenshots/settings.png) | ![Dark theme](docs/screenshots/dark.png) |

## Install

Download the file for your system from the [Releases page](https://github.com/KITEG21/TinkerSet/releases/latest).

### Windows 10/11

- `TinkerSet_x.y.z_x64-setup.exe`: installer (no admin rights needed, adds a Start menu entry and an uninstaller).
- `TinkerSet_x.y.z_x64-portable.exe`: a single executable you can run from anywhere.

Requires the WebView2 runtime (preinstalled on Windows 11; the installer adds it if missing). The binaries are not code-signed, so SmartScreen may warn on first launch: choose **More info → Run anyway**.

### Linux (x86_64)

| Package                                                      | Install                                                   |
| ------------------------------------------------------------ | --------------------------------------------------------- |
| `TinkerSet_x.y.z_amd64.AppImage`                             | `chmod +x TinkerSet_*.AppImage && ./TinkerSet_*.AppImage` |
| `TinkerSet_x.y.z_amd64.deb` (Debian, Ubuntu, Mint, Pop!\_OS) | `sudo apt install ./TinkerSet_*.deb`                      |
| `TinkerSet_x.y.z_x86_64.rpm` (Fedora, openSUSE, RHEL)        | `sudo dnf install ./TinkerSet_*.rpm`                      |

The `.deb` and `.rpm` packages are small (about 4 MB) and install their dependencies (WebKitGTK 4.1) through your package manager. The AppImage is larger because it bundles WebKitGTK, so it runs without installing anything.

### AI provider (optional)

Open **AI settings** in the app and pick a provider:

| Provider      | Needs                                                          | Default model             |
| ------------- | -------------------------------------------------------------- | ------------------------- |
| Offline rules | nothing                                                        | —                         |
| Groq          | free API key from [console.groq.com](https://console.groq.com) | `llama-3.3-70b-versatile` |
| OpenAI        | API key                                                        | `gpt-4o-mini`             |
| Ollama        | [Ollama](https://ollama.com) running locally                   | `llama3.2`                |
| Custom        | any OpenAI-compatible `/chat/completions` endpoint             | —                         |

Settings are stored in `%APPDATA%\com.gabrielrd.tinkerset\settings.json` on Windows and `~/.config/com.gabrielrd.tinkerset/settings.json` on Linux. Only your prompt and, if enabled, up to 40 file names are sent to the provider. If the provider fails, the offline interpreter is used and the app tells you so.

## Architecture

```
React + TypeScript UI (Vite, Tailwind, Zustand)
        │  Tauri IPC (invoke)
        ▼
Rust core (src-tauri/src)
  ├─ engine.rs    scan → filter → plan → execute (shared by preview and run)
  ├─ llm.rs       prompt → job: OpenAI-compatible client, validation, offline rules
  ├─ settings.rs  AI provider settings (per-user JSON)
  └─ models.rs    types shared with the frontend
```

All file operations happen in Rust. The planner simulates the filesystem (claimed and freed names) so the preview matches execution exactly, and execution re-checks that every destination is still free before moving anything.

## Development

Prerequisites: [Node.js 20+](https://nodejs.org), [Rust](https://rustup.rs) and the platform build tools from the [Tauri prerequisites](https://tauri.app/start/prerequisites/):

- **Windows:** Visual Studio C++ Build Tools (MSVC).
- **Linux (Debian/Ubuntu):** `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf build-essential file`

```bash
npm install
npm run tauri:dev     # run the desktop app with hot reload
npm run tauri:build   # build the installer and exe locally
```

Built files end up in `src-tauri/target/release/` (the binary) and `src-tauri/target/release/bundle/` (`nsis/` on Windows; `deb/`, `rpm/`, `appimage/` on Linux).

Checks:

```bash
npm run lint
npm run build                                   # typecheck + bundle the UI
cargo test --manifest-path src-tauri/Cargo.toml # engine and AI-parsing tests
```

## Releasing

Releases are built by GitHub Actions ([.github/workflows/release.yml](.github/workflows/release.yml)) on Windows and Ubuntu runners, then published together as one release:

```bash
npm version 1.1.0        # bumps package.json, commits and creates tag v1.1.0
git push --follow-tags   # the workflow builds and publishes the release
```

The app version comes from `package.json`. The workflow fails early if the tag doesn't match it. You can also run the workflow manually from the Actions tab to build the files without publishing a release.

## License

[MIT](LICENSE)
