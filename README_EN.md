# Comparer

> A local-first file comparison tool in the spirit of Beyond Compare. Built with **Tauri 2 + Vue 3 + Rust**, it offers six views — text, table, folder, hex, image and three-way merge — and can compare files pulled directly from FTP / SFTP / HTTP servers.

[![Platform](https://img.shields.io/badge/platform-Windows%2010%201803%2B-blue.svg)](https://www.microsoft.com/windows/)
[![Stack](https://img.shields.io/badge/stack-Tauri%202%20%C2%B7%20Vue%203%20%C2%B7%20Rust-orange.svg)](https://tauri.app/)
[![Version](https://img.shields.io/badge/version-0.1.0-green.svg)](package.json)
[![Language](https://img.shields.io/badge/语言-简体中文%20%2F%20English-purple.svg)](README.md)

**中文文档：** [README.md](README.md)

---

## Contents

- [Why Comparer](#why-comparer)
- [At a glance](#at-a-glance)
- [Key features](#key-features)
- [Six comparison views](#six-comparison-views)
- [Quick start](#quick-start)
- [How to use](#how-to-use)
- [Remote file comparison](#remote-file-comparison)
- [CLI & Agent skill](#cli--agent-skill)
- [Architecture](#architecture)
- [Project layout](#project-layout)
- [Tests](#tests)
- [Known limitations & roadmap](#known-limitations--roadmap)
- [License](#license)

---

## Why Comparer

When you need to find the difference between two logs, configs or spreadsheets, web tools require uploading your files, CLI tools make character-level differences hard to see, and mainstream GUI tools do not always fit your workflow. Comparer aims to be:

1. **Local** — your files never leave the machine;
2. **Readable** — character-level inline highlights, visible whitespace, per-line CR/LF distinction;
3. **Fast on big files** — virtual scrolling plus a Rust comparison engine, comfortable with hundred-thousand-line logs;
4. **Editable** — edit either side inline and save per side, with an automatic backup.

## At a glance

The home screen lets you pick a comparison type or drop two files / folders onto the window. Path boxes accept typed or pasted paths — press Enter to compare, or click the folder icon to browse.

![Home screen](docs/images/home.png)

All six views share the same interaction model: previous / next difference, show-only-differences, swap sides, refresh, session history, light/dark theme and Chinese/English UI.

![Feature overview](docs/images/features.svg)

Differences are shown side by side with inline highlights. Consecutive changed lines count as **one block**, and navigation also scrolls horizontally to the changed characters.

![Difference display](docs/images/diff-demo.svg)

## Key features

- **Character-level diffs** — not just "which line changed" but "which characters changed", with correct display columns for CJK text.
- **Visible whitespace** — `·` space, `→···` tab, `␍` CR, `␊` LF, `␍␊` CRLF, plus glyphs for zero-width and control characters, each with a hover explanation.
- **Per-line EOL tracking** — the backend records the actual line ending of every line, so mixed-EOL files are visible. A lone `\r` inside a line stays part of the content and never makes two different logs look identical.
- **Difference-block navigation** — a contiguous run of changed lines is one "difference"; previous / next jumps block by block, wraps around, highlights the whole block and handles horizontal reveal.
- **Inline edit and save** — double-click a line to edit (Enter commits, Esc cancels). Each pane has its own floppy-disk save button with an unsaved-line count. Saves create a `.comparer.bak` backup and preserve the original encoding and line endings.
- **Rules & filters** — one dialog for default ignore-whitespace / ignore-case, folder comparison mode, exclusion patterns, hidden files and filename case. Saving immediately reapplies to open views.
- **Local / remote on either side** — each side independently picks a local file/folder or a remote file/folder; fetched content goes through the exact same comparison pipeline.
- **Sessions & history** — recent pairs are stored locally and reopen in one click. Single-instance mode forwards paths passed from Explorer or the command line to the running window.
- **The details** — frameless window, light/dark themes, bilingual UI, font size control, syntax highlighting, Windows shell menu integration.

## Six comparison views

| View | For | Highlights |
| --- | --- | --- |
| Text | Any text, code or logs | Encoding detection, inline highlights, ignore whitespace/case, inline edit and per-side save |
| Table | `.xlsx` / `.xls` / `.csv` / `.tsv` | Sheet switching, CSV delimiters, cell-level diffs, swap sides, horizontal reveal |
| Folder | Two directories (local or remote FTP/FTPS/SFTP) | Recursive scan, size/time/content hash, exclusion filters, expandable tree |
| Hex | Binary files | Byte offsets, diff highlighting, chunked reads, synced scrolling |
| Image | PNG / JPG / BMP / GIF / WebP | Pixel differences, region selection, synced zoom |
| Merge / Multi | Three versions or many files | Left/base/right side-by-side, multi-file hash overview, quick swap |

Word, PDF and e-book documents are extracted to text and shown in a read-only comparison view (the originals are never written back).

## Quick start

### Requirements

- Node.js 18+ and npm
- Rust with the Windows GNU toolchain (pinned in `rust-toolchain.toml`)
- Windows 10 1803+ / Windows 11 (WebView2 runtime is built in)
- [Git for Windows](https://gitforwindows.org/) — **only needed for SFTP / SCP**, it ships an SFTP-capable curl

### Development

```bash
npm install
npm run dev        # Vite only; open the UI in a regular browser
npm run app:dev    # Launch the Tauri desktop app
```

### Release build

Use the cross-platform Python script (the old `scripts/build.ps1` has been removed):

```bash
python scripts/build.py                     # Windows: packer installer; Linux: deb + AppImage; macOS: unsigned dmg
python scripts/build.py --no-package        # Compile the binary only
python scripts/build.py --tauri             # Use Tauri NSIS on Windows instead
python scripts/build.py --bundles dmg       # Unsigned macOS dmg (must run on macOS)
python scripts/build.py --target universal-apple-darwin --bundles dmg
```

It builds the frontend, compiles Rust with `custom-protocol`, builds `comparer-cli`, verifies that the assets are embedded, then packages for the host platform. Local Windows output is `dist/Comparer_Setup_0.1.0.exe`; CI artifacts are renamed by OS:

- `Comparer_<version>_Windows_x64.msi`
- `Comparer_<version>_Linux_x64.deb`
- `Comparer_<version>_macOS_universal.dmg`

Every package contains the desktop app, `comparer-cli` and `skills/comparer/SKILL.md`.

When CI is triggered by a `v*` tag, the workflow syncs the tag version into `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and the READMEs, so artifact names match the tag. You can also run `python scripts/sync_version.py 1.0.1` locally.

> **An unsigned macOS `.dmg` cannot be built on this Windows machine**: even unsigned, Tauri needs the macOS SDK and bundling tools. Use the `macos-latest` runner in GitHub Actions (see `.github/workflows/release.yml`) or run the command on a real Mac.
>
> If security software locks files under `target`, set `RUSTC_STAGE=1` to skip the `proc-macro2` build probe.

## How to use

1. **Pick files** — click a card on the home screen, or type / paste paths into the boxes and press Enter. Click the folder icon to browse.
2. **Read diffs** — `0/2` in the toolbar means "2 difference **blocks**". Use the arrows or previous / next; navigation wraps around.
3. **Edit** — double-click a line to edit, Enter to commit, Esc to cancel. The save button on that side lights up with an unsaved count; click it or press `Ctrl+S` to write.
4. **Copy to the other side** — right-click a difference row to copy a line or a whole block; toolbar arrows sync a whole block.
5. **Tune rules** — Tools → Rules & filters. Changes apply immediately to open views.
6. **Sessions** — multiple comparison tabs at once; the Session menu can close others / all, refresh and swap sides.

## Remote file comparison

Comparer follows the Beyond Compare model: **each side independently chooses a local file/folder or a remote file/folder**, so local ↔ remote, remote ↔ remote and local ↔ local all use the same comparison views.

- Every path box has a cloud button: open the single-side remote picker, enter host/path/auth, optionally use "Browse" to walk directories, then fetch into a temp folder.
- Tools → **Remote file compare** / **Remote folder compare** configures both remote endpoints at once.
- Fetched content becomes an ordinary local temp path; comparison, editing, saving and recursive folder logic are identical to local files. **Changes to a fetched remote path are automatically written back to the remote side**: sync diff blocks, save manual edits (Ctrl+S), write merge output to the center, and copy/delete on a remote folder side all push back to the matching remote path after the local temp copy is updated (upload supports FTP / FTPS / SFTP / SCP; remote delete supports FTP / FTPS / SFTP). The success toast after save/sync/copy includes the remote path. If the remote upload fails, the local copy is kept but you get a "saved locally, remote push failed" message.

![Remote dialog](docs/images/remote-compare.png)

![Single-side remote picker](docs/images/remote-picker.png)

**Protocols**

`SFTP` · `SCP` · `FTP` · `FTPS` (implicit 990 / explicit STARTTLS) · `HTTPS` · `HTTP`

**Authentication**

| Protocol | Available methods |
| --- | --- |
| SFTP / SCP | Password, private key (with optional passphrase), SSH Agent |
| FTP / FTPS | Anonymous, password, client certificate |
| HTTP / HTTPS | Anonymous, password (Basic), Bearer Token, client certificate |

Remote **files** support all protocols above; remote **folder** browsing and recursive fetch support `FTP` / `FTPS` / `SFTP` only (`SCP` and HTTP have no standard directory protocol). Folder fetch preserves relative paths, capped at 2000 files and 16 levels.

Credentials are passed to curl through stdin configuration — never on the command line — and passwords, passphrases, tokens and usernames are redacted from error messages. Downloaded files are timestamped and cleaned up after 24 hours.

> **SFTP / SCP prerequisite**: Windows' built-in `curl.exe` is compiled without SFTP. Comparer looks for an SFTP-capable curl in this order: `remote\curl.exe` next to the executable → Git for Windows' `mingw64\bin\curl.exe` → system curl (verified against its protocol list). If none supports SFTP, you get an actionable error. FTP / FTPS / HTTP / HTTPS work with the system curl.

## CLI & Agent skill

Every package ships a standalone `comparer-cli` (`comparer-cli.exe` on Windows) for scripts and AI agents. It defaults to structured JSON, caps diff payloads and uses semantic exit codes:

```bash
comparer-cli --help
comparer-cli compare a.txt b.txt
comparer-cli compare a.txt b.txt --ignore-whitespace --max-diffs 20 --max-chars 300
comparer-cli detect a.txt b.csv config.yaml
```

Exit codes: `0` identical, `1` differences found, `2` argument/runtime error. The `compare` JSON includes `status`, `hasDifferences`, `stats` and `diffs[]`; each diff has `kind`, `leftLine`, `rightLine`, `leftText`, `rightText`, plus `truncated` to tell you if `--max-diffs` cut the list.

The CLI accepts **local paths only** and is **read-only**. To compare remote content, fetch it to a temp folder with the desktop app's single-side remote picker first, then pass that temp path to the CLI; the CLI never takes URLs or credentials and never uploads/writes back. Pushing back to the remote (save, sync, copy, delete) is desktop-only.

The bundled skill at `skills/comparer/SKILL.md` explains how to locate the executable, call `compare` / `detect`, interpret the JSON fields and follow a recommended agent workflow.

## Architecture

![Architecture](docs/images/architecture.svg)

The frontend handles presentation and interaction only; comparison, encoding detection and file writes all live in Rust behind Tauri IPC. Remote endpoints are fetched into a temp folder first and then use the same local engine; directory walking, spreadsheet parsing, document extraction and pixel comparison run in `spawn_blocking` so the UI stays responsive; large files are read in chunks and the frontend renders only visible rows.

- **Frontend**: Vue 3 + TypeScript + Element Plus + Pinia + vue-i18n, built with Vite
- **Shell**: Tauri 2 — frameless window, single instance, CLI argument forwarding, Windows shell menu
- **Engine**: Rust, custom line/inline diff, with `calamine` and image/PDF libraries
- **Transfer**: curl with stdin configuration — no ssh2 / OpenSSL native dependencies

## Project layout

```text
comparer/
├── src/                     # Vue frontend
│   ├── views/               # Six comparison views + home
│   ├── components/          # Title bar, path input, rules/remote dialogs
│   ├── stores/              # Sessions, settings, status, command bus
│   ├── api/                 # Tauri invoke wrappers
│   ├── i18n/                # Chinese / English strings
│   └── styles/              # Theme and comparison styles
├── src-tauri/               # Rust backend
│   └── src/
│       ├── cli.rs           # comparer-cli parsing and output
│       ├── bin/
│       │   └── comparer-cli.rs  # CLI entry point
│       ├── textdiff.rs      # Text loading and diff engine
│       ├── table_diff.rs    # Excel / CSV / TSV
│       ├── folder.rs        # Directory comparison
│       ├── hexdiff.rs / imgdiff.rs
│       ├── doctext.rs       # Word / PDF text extraction
│       ├── remote.rs        # FTP/FTPS/SFTP/SCP/HTTP(S) fetch
│       └── merge.rs / detect.rs / fsops.rs / ipc.rs / shellmenu.rs
├── scripts/                 # Build, version sync, icons and shell-menu ACL scripts
├── skills/comparer/         # Agent skill (SKILL.md)
├── samples/                 # Demo and unit-test fixtures
├── tests/                   # Python build-helper tests
├── docs/images/             # README illustrations
├── README.md                # 中文文档
└── README_EN.md             # This file
```

## Tests

Unit tests cover the comparison engine, encodings and line endings, folder filters, tables, hex, images, type detection, three-way merge, sync-back writes, CLI output and remote authentication config. Fixed fixtures live under `samples/tests/` so results stay deterministic.

```bash
# Rust engine and CLI (70 tests)
cd src-tauri && cargo test --lib

# Build helper scripts (version sync)
python -m unittest discover -s tests -v
```

GitHub Actions runs both suites before every release build.

## Known limitations & roadmap

Deliberately out of scope for the current release:

- Document comparison (Word / PDF) is a **read-only** extracted-text view; writing back is not supported;
- Edit → Undo / Redo / Find, Check for updates and Shortcuts help are still placeholder menu items;
- Remote comparison fetches **single files** into a temp folder — no remote directory browsing and no write-back;
- Three-way merge offers side-by-side comparison but no one-click "accept this side into a result file";
- Explicit FTPS requires the server to support STARTTLS correctly.

Next up: the remaining edit commands, remote directory browsing and write-back, saving merge results, and richer diff filters.

## License

No LICENSE file is provided yet. Please contact the author via a repository issue if you want to use, fork or contribute to this project.
