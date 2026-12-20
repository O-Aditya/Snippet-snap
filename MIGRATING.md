# Upgrading from 1.x to 2.0

2.0 is a Rust rewrite with a pure, scriptable CLI.

## Your data

Existing databases remain usable in place. On first open, Snippet-Snap:

- Keeps the existing `snippets` table and triggers.
- Migrates legacy FTS5 tables to `tokenize='trigram'`.
- Rebuilds the search index from `snippets`.
- Uses `PRAGMA user_version` for future migrations.

Back up first if desired:

```sh
snap export > backup.json
```

## Command changes

| 1.x | 2.0 |
|---|---|
| `snap list` | `snap ls` (`list` remains an alias) |
| Interactive `snap find` TUI | `snap find <query>` plus optional `snap find <query> --pick` |
| `snap copy` prompts on stdin | `--var`, `SNAP_VAR_<NAME>`, or the controlling TTY |
| Styled TUI output | Plain tab-separated piped output and aligned TTY columns |

## Search

Queries of three or more characters use FTS5. One- and two-character queries use SQLite substring matching.

## New commands

- `snap show <ref>`
- `snap export [file]`
- `snap import <file> --on-conflict <skip|rename>`
- `snap completions <bash|zsh|fish|powershell>`

## Exit codes

- `0`: success
- `1`: runtime error
- `2`: usage or missing input
- `3`: not found
