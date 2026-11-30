# Unit test fixtures

Fixed inputs used by `cargo test --lib`. Keep these files stable: tests assert exact row counts, byte offsets and detected types.

| Path | Purpose |
| --- | --- |
| `text/left.txt`, `text/right.txt` | Text diff: replace, insert, ignore whitespace/case |
| `text/whitespace-*.txt` | Whitespace-only difference and inline spans |
| `text/case-*.txt` | Case-only difference |
| `text/bom-crlf.txt` | UTF-8 BOM + CRLF decoding |
| `text/empty.txt`, `text/no-trailing.txt` | Empty input and missing trailing newline |
| `table/*.csv`, `table/*.tsv` | CSV/TSV delimiter detection and cell diffs |
| `folder/left`, `folder/right` | Folder modes: left/right only, hidden files, case-insensitive names |
| `hex/left.bin`, `hex/right.bin`, `hex/same.bin` | Byte diffs, size mismatch, first-diff offset |
| `detect/image.dat` | PNG renamed to `.dat` — detection must use magic bytes |
| `detect/readme.txt` | Plain text detection |
