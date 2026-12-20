# Snippet-Snap

A fast, scriptable snippet manager for the terminal.

Binary: `snap`

## Install

Use the installers from the GitHub release page, or build from source:

```sh
cargo install --path snap
```

## Usage

```sh
snap add docker-clean -l bash -t docker,cleanup -c "docker system prune -af"
snap ls
snap list
snap ls --lang bash --tag docker
snap ls --json
snap show docker-clean
snap find docker
snap find docker --pick
snap copy docker-clean --print
snap edit docker-clean
snap rm docker-clean
snap rm docker-clean -f
snap export
snap export snippets.json
snap import snippets.json --on-conflict rename
snap completions bash
```

## Content input

`snap add <alias>` reads content in this order:

1. `-c/--content`
2. piped stdin
3. the temp-file editor selected from `VISUAL`, then `EDITOR`

The temporary file uses an extension derived from `-l/--lang`.

## Placeholders

Templates use `{{NAME}}` placeholders with uppercase names.

Values resolve in this order:

1. `--var KEY=VAL`
2. `SNAP_VAR_<NAME>`
3. an interactive prompt on the controlling TTY

Without a TTY, unresolved variables cause exit code 2 and list every missing name.

## Database

The SQLite database is stored in the platform data directory:

- Linux: `$XDG_DATA_HOME/snippet-snap/snippets.db` or `~/.local/share/snippet-snap/snippets.db`
- macOS: `~/Library/Application Support/snippet-snap/snippets.db`
- Windows: `%APPDATA%\snippet-snap\data\snippets.db`

Override with `--db <path>` or `SNAP_DB`.

The Rust release reuses the existing Go `snippets` and `snippets_fts` tables and triggers. Legacy FTS tables are migrated to trigram tokenization and rebuilt. Queries shorter than three characters use substring matching.

## Exit codes

- `0`: success
- `1`: runtime error
- `2`: usage or missing input
- `3`: not found
