---
name: comparer-cli
description: Compare two files (text, code, CSV, TSV, logs) with line and inline character level diffs, or inspect file types, using the bundled comparer-cli executable. Use when the user asks to compare files, find what changed between two versions, verify whether two files are identical, or identify file types before comparison.
---

# Comparer CLI

`comparer-cli` is the command-line companion to the Comparer desktop app. It is bundled in every Comparer installer and is designed for scripts and AI agents: stable JSON output, bounded diff payloads and semantic exit codes.

## Locate the executable

The executable is named:

- Windows: `comparer-cli.exe`
- Linux / macOS: `comparer-cli`

It is installed next to (or in the resources directory of) the main Comparer app. If it is not on `PATH`, locate the Comparer installation directory and run it from there. You can always start with:

```bash
comparer-cli --help
comparer-cli compare --help
```

## Compare two files

```bash
comparer-cli compare <LEFT> <RIGHT>
comparer-cli compare a.txt b.txt --ignore-whitespace --max-diffs 20 --max-chars 300
comparer-cli compare a.txt b.txt --no-text
```

Useful options:

- `--format json|text`: JSON is the default and is preferred for machine consumption.
- `--ignore-whitespace`: ignore whitespace-only changes.
- `--ignore-case`: case-insensitive comparison.
- `--max-diffs N`: cap the number of returned difference rows (default 50, `0` = unlimited).
- `--max-chars N`: truncate each changed line (default 500, `0` = unlimited).
- `--no-text`: omit `leftText` / `rightText` if you only need statistics.

The JSON result contains:

- `status`: `identical` or `different`
- `hasDifferences`: boolean
- `stats`: `equal`, `modified`, `inserted`, `deleted`, `totalLines`
- `diffCount`: total number of differences found
- `returnedDiffs` / `truncated`: whether output was capped by `--max-diffs`
- `diffs[]`: each item has `kind` (`replace` / `insert` / `delete`), `leftLine`, `rightLine`, `whitespaceOnly`, `leftText`, `rightText`

Line numbers are 1-based; `null` means the line does not exist on that side.

## Detect file types

```bash
comparer-cli detect <PATH> [PATH...]
```

Use this before comparing when file types are uncertain. `kind` can be `text`, `table`, `folder`, `image`, `pdf`, `office` or `hex`.

`compare` supports text-like files: plain text, source code, logs, CSV and TSV. Binary, image, PDF and Office files should be opened in the desktop app.

## Exit codes

- `0`: files are identical, or `detect` succeeded
- `1`: differences found
- `2`: argument or runtime error

Always check the exit code in scripts. When using `--format json`, errors are also emitted as JSON with `status: "error"` and an `error` field.

## Recommended agent workflow

1. Run `comparer-cli detect <left> <right>` if types are unknown.
2. Run `comparer-cli compare <left> <right>` with JSON output.
3. Check `exitCode` / `status`; use `stats` for a quick summary.
4. Read `diffs[]` for details; if `truncated` is true, rerun with a larger `--max-diffs` or narrower files.
5. Never assume the GUI app is running — the CLI is standalone.
