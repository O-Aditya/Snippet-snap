# snippet-snap

A small command-line tool for keeping the commands you keep forgetting.

Save a command once, find it later, and copy it with the blanks filled in.
One binary, one SQLite file. No account, no sync, nothing running in the background.

```text
$ snap add hello -l bash -t test -c "echo {{NAME}}"
saved hello (id 1)

$ snap ls
1	hello	bash	test	just now

$ snap copy hello --var NAME=world --print
echo world
```

## Install

The v2.0.0 release will provide generated shell and PowerShell installers and
prebuilt binaries on the [GitHub releases page](https://github.com/O-Aditya/Snippet-snap/releases).
Homebrew tap and Scoop bucket publishing are not currently configured.

To build from source, install stable Rust, then:

```sh
git clone https://github.com/O-Aditya/Snippet-snap
cd Snippet-snap
cargo build --release
```

The binary is at `target/release/snap` (`snap.exe` on Windows).

## Commands

| Command | What it does |
|---|---|
| `snap add <alias>` | Save a snippet. Content comes from `-c`, a pipe, or your editor. `-l` sets the language; `-t` sets tags. |
| `snap ls` / `snap list` | List snippets. `--lang` and `--tag` filter; `--json` is for scripts. |
| `snap show <ref>` | Print raw content only, so it pipes cleanly. |
| `snap find <query>` | Search snippets, ranked by FTS5. `--pick` sends candidates to fzf if installed. |
| `snap copy <ref>` | Resolve placeholders, then copy. `--print` writes to stdout instead. |
| `snap edit <ref>` | Open a snippet in `$VISUAL` or `$EDITOR`. |
| `snap rm <ref>` | Remove a snippet. Confirms on a TTY; `-f` skips confirmation. |
| `snap export` / `snap import <file>` | Export or import versioned JSON. Import supports `--on-conflict skip|rename`. |
| `snap completions <shell>` | Generate completions for bash, zsh, fish, or powershell. |

A `<ref>` is either an alias or a numeric id. Use `--db <path>` on any command
to select a database.

## Placeholders

Write `{{NAME}}` in a snippet. Names start with an uppercase letter and can
contain uppercase letters, digits, and underscores.

Values resolve in this order:

1. `--var NAME=value`
2. `SNAP_VAR_NAME`
3. A prompt on the controlling TTY

Repeated names are prompted for once and all occurrences are replaced. If a
value is missing and no TTY is available, `snap` exits with code 2 and lists
every missing name.

```sh
snap copy deploy --var NAMESPACE=prod --var POD=api-0 --print
SNAP_VAR_NAMESPACE=prod snap copy deploy --var POD=api-0 --print
```

## Scripting

- Data goes to stdout; messages, prompts, and errors go to stderr.
- Piped list/search output is plain tab-separated text. `NO_COLOR` is respected.
- Exit codes: `0` success, `1` runtime error, `2` usage or missing input, `3` not found.

```sh
snap find docker --json
snap show docker-clean | pbcopy
snap ls --json
```

`find --pick` requires [fzf](https://github.com/junegunn/fzf). It prints the
selected alias; without fzf it exits with code 2.

## Database

By default, the database is placed in the platform's user data directory:

- Linux: `$XDG_DATA_HOME/snippet-snap/snippets.db`, or `~/.local/share/snippet-snap/snippets.db`
- macOS: `~/Library/Application Support/snippet-snap/snippets.db`
- Windows: `%APPDATA%\snippet-snap\data\snippets.db`

Override the location with `--db <path>` or `SNAP_DB`.

Existing Go databases are supported. On first open, legacy FTS indexes are
rebuilt with trigram tokenization; queries shorter than three characters use
substring matching. Back up important data before upgrading.

## Coming from 1.x

Version 1 was written in Go and included a full-screen fuzzy finder. Version 2
is a plain command-line tool. `snap find <query>` prints ranked results, and
`--pick` optionally hands candidates to fzf. `snap ls` is the short form;
`snap list` remains an alias.

See the [migration guide](MIGRATING.md) for details.

## What it doesn't do

- It doesn't sync between machines. Export and import to move snippets.
- It doesn't run snippets. It copies them and leaves the decision to you.
- It doesn't correct typos in searches.

## Contributing

Use a recent stable Rust toolchain. Before submitting a pull request, run:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/),
for example `feat(db): ...` or `fix(copy): ...`.

## License

MIT. See [LICENSE](LICENSE).
