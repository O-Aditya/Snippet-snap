use anyhow::{Context, Result};
use clap::{Args, CommandFactory, Parser, Subcommand};
use clap_complete::{generate, Shell};
use snap_core::{
    db::Db,
    placeholders::{find_variables, replace_variables},
    transfer::{deserialize, export, serialize, ConflictPolicy},
};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Parser)]
#[command(name = "snap", version, about = "Manage snippets from the terminal")]
struct Cli {
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Save a new snippet.
    Add(AddArgs),
    /// List saved snippets.
    #[command(alias = "list")]
    Ls(LsArgs),
    /// Print raw snippet content.
    Show(ShowArgs),
    /// Search snippets with full-text matching.
    Find(FindArgs),
    /// Copy a snippet to the clipboard.
    Copy(CopyArgs),
    /// Edit a snippet in an external editor.
    Edit(EditArgs),
    /// Remove a snippet.
    Rm(RmArgs),
    /// Export snippets as JSON.
    Export(ExportArgs),
    /// Import snippets from JSON.
    Import(ImportArgs),
    /// Generate shell completions.
    Completions(CompletionArgs),
}

#[derive(Args)]
struct AddArgs {
    alias: String,
    #[arg(short = 'l', long)]
    lang: Option<String>,
    #[arg(short = 't', long)]
    tags: Option<String>,
    #[arg(short = 'c', long)]
    content: Option<String>,
}

#[derive(Args)]
struct LsArgs {
    #[arg(long)]
    lang: Option<String>,
    #[arg(long)]
    tag: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct ShowArgs {
    reference: String,
    #[arg(long)]
    highlight: bool,
}

#[derive(Args)]
struct FindArgs {
    query: String,
    #[arg(long)]
    json: bool,
    #[arg(long)]
    pick: bool,
}

#[derive(Args)]
struct CopyArgs {
    reference: String,
    #[arg(long = "var", value_name = "KEY=VAL")]
    vars: Vec<String>,
    #[arg(long)]
    print: bool,
}

#[derive(Args)]
struct EditArgs {
    reference: String,
}

#[derive(Args)]
struct RmArgs {
    reference: String,
    #[arg(short = 'f', long)]
    force: bool,
}

#[derive(Args)]
struct ExportArgs {
    #[arg(value_name = "FILE")]
    file: Option<PathBuf>,
}

#[derive(Args)]
struct ImportArgs {
    file: PathBuf,
    #[arg(long, value_name = "skip|rename", default_value = "skip")]
    on_conflict: String,
}

#[derive(Args)]
struct CompletionArgs {
    shell: CompletionShell,
}

#[derive(clap::ValueEnum, Clone)]
enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    Powershell,
}

enum ExitKind {
    Runtime,
    Usage,
    NotFound,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct MissingInput(String);

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct NotFound(String);

fn main() {
    let cli = Cli::parse();
    let db_path = match resolve_db_path(cli.db.as_ref()) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("error: {error:#}");
            std::process::exit(1);
        }
    };
    let mut db = match Db::open(&db_path) {
        Ok(db) => db,
        Err(error) => {
            eprintln!("error: {error:#}");
            std::process::exit(1);
        }
    };
    if let Err((kind, message)) = run(cli.command, &mut db) {
        eprintln!("{message}");
        std::process::exit(match kind {
            ExitKind::Runtime => 1,
            ExitKind::Usage => 2,
            ExitKind::NotFound => 3,
        });
    }
}

fn run(command: Commands, db: &mut Db) -> std::result::Result<(), (ExitKind, String)> {
    match command {
        Commands::Add(args) => add(args, db).map_err(command_error),
        Commands::Ls(args) => ls(args, db).map_err(command_error),
        Commands::Show(args) => show(args, db).map_err(command_error),
        Commands::Find(args) => find(args, db).map_err(command_error),
        Commands::Copy(args) => copy(args, db).map_err(command_error),
        Commands::Edit(args) => edit(args, db).map_err(command_error),
        Commands::Rm(args) => remove(args, db).map_err(command_error),
        Commands::Export(args) => export_command(args, db).map_err(command_error),
        Commands::Import(args) => import_command(args, db).map_err(command_error),
        Commands::Completions(args) => completions(args).map_err(command_error),
    }
}

fn command_error(error: anyhow::Error) -> (ExitKind, String) {
    if let Some(error) = error.downcast_ref::<MissingInput>() {
        return usage(error.to_string());
    }
    if let Some(error) = error.downcast_ref::<NotFound>() {
        return not_found(error.to_string());
    }
    runtime(error)
}

fn runtime(error: anyhow::Error) -> (ExitKind, String) {
    (ExitKind::Runtime, format!("error: {error:#}"))
}

fn usage(message: impl Into<String>) -> (ExitKind, String) {
    (ExitKind::Usage, message.into())
}

fn not_found(message: impl Into<String>) -> (ExitKind, String) {
    (ExitKind::NotFound, message.into())
}

fn resolve_db_path(flag: Option<&PathBuf>) -> Result<PathBuf> {
    if let Some(path) = flag {
        return Ok(path.clone());
    }
    if let Some(path) = std::env::var_os("SNAP_DB") {
        return Ok(PathBuf::from(path));
    }
    let project_dirs = directories::ProjectDirs::from("", "", "snippet-snap")
        .context("resolve user data directory")?;
    Ok(project_dirs.data_dir().join("snippets.db"))
}

fn add(args: AddArgs, db: &mut Db) -> Result<()> {
    if db.get_by_alias(&args.alias)?.is_some() {
        anyhow::bail!("alias '{}' already exists", args.alias);
    }
    let content = if let Some(content) = args.content {
        content
    } else if !std::io::stdin().is_terminal() {
        let mut content = String::new();
        std::io::stdin()
            .read_to_string(&mut content)
            .context("read piped stdin")?;
        content
    } else {
        open_editor_content(args.lang.as_deref())?
    };
    if content.is_empty() {
        anyhow::bail!(MissingInput("missing content".to_owned()));
    }
    let id = db.add(
        &args.alias,
        &content,
        args.lang.as_deref().unwrap_or(""),
        args.tags.as_deref().unwrap_or(""),
    )?;
    eprintln!("saved {} (id {})", args.alias, id);
    Ok(())
}

fn open_editor_content(language: Option<&str>) -> Result<String> {
    let extension = language
        .map(|language| format!(".{}", language.trim_start_matches('.')))
        .unwrap_or_else(|| ".txt".to_owned());
    let mut path = std::env::temp_dir();
    path.push(format!("snap-{}{}", std::process::id(), extension));
    fs::write(&path, "").context("create temporary editor file")?;
    let editors = editor_candidates();
    if editors.is_empty() {
        anyhow::bail!(MissingInput(
            "missing editor: set VISUAL or EDITOR".to_owned()
        ));
    }
    for editor in editors {
        if run_editor_command(&editor, &path)? {
            let content = fs::read_to_string(&path).context("read temporary editor file")?;
            let _ = fs::remove_file(&path);
            return Ok(content);
        }
    }
    let _ = fs::remove_file(&path);
    anyhow::bail!("editor failed")
}

fn editor_candidates() -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(value) = std::env::var_os("VISUAL") {
        candidates.push(value.to_string_lossy().into_owned());
    }
    if let Some(value) = std::env::var_os("EDITOR") {
        candidates.push(value.to_string_lossy().into_owned());
    }
    candidates
}

fn run_editor_command(editor: &str, path: &std::path::Path) -> Result<bool> {
    let mut parts = shell_split(editor);
    let command = match parts.first() {
        Some(command) => command.clone(),
        None => return Ok(false),
    };
    parts.remove(0);
    parts.push(path.to_string_lossy().into_owned());
    let status = Command::new(command)
        .args(parts)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .context("launch editor")?;
    Ok(status.success())
}

fn shell_split(value: &str) -> Vec<String> {
    value.split_whitespace().map(str::to_owned).collect()
}

fn ls(args: LsArgs, db: &mut Db) -> Result<()> {
    let snippets = db.list(args.lang.as_deref(), args.tag.as_deref())?;
    if args.json {
        serde_json::to_writer_pretty(std::io::stdout(), &snippets).context("write JSON")?;
        println!();
        return Ok(());
    }
    let now = snap_core::relative::unix_now();
    if std::io::stdout().is_terminal() {
        let id_width = snippets
            .iter()
            .map(|s| s.id.to_string().len())
            .max()
            .unwrap_or(2)
            .max(2);
        let alias_width = snippets
            .iter()
            .map(|s| s.alias.len())
            .max()
            .unwrap_or(5)
            .max(5);
        let lang_width = snippets
            .iter()
            .map(|s| s.language.len())
            .max()
            .unwrap_or(4)
            .max(4);
        let tags_width = snippets
            .iter()
            .map(|s| s.tags.len())
            .max()
            .unwrap_or(4)
            .max(4);
        println!(
            "{:>width_id$}  {:<width_alias$}  {:<width_lang$}  {:<width_tags$}  AGE",
            "ID",
            "ALIAS",
            "LANG",
            "TAGS",
            width_id = id_width,
            width_alias = alias_width,
            width_lang = lang_width,
            width_tags = tags_width,
        );
        for snippet in snippets {
            println!(
                "{:>width_id$}  {:<width_alias$}  {:<width_lang$}  {:<width_tags$}  {}",
                snippet.id,
                snippet.alias,
                snippet.language,
                snippet.tags,
                snap_core::relative::relative_time(snippet.updated_at, now),
                width_id = id_width,
                width_alias = alias_width,
                width_lang = lang_width,
                width_tags = tags_width,
            );
        }
        return Ok(());
    }
    for snippet in snippets {
        println!(
            "{}\t{}\t{}\t{}\t{}",
            snippet.id,
            snippet.alias,
            snippet.language,
            snippet.tags,
            snap_core::relative::relative_time(snippet.updated_at, now)
        );
    }
    Ok(())
}

fn show(args: ShowArgs, db: &mut Db) -> Result<()> {
    let snippet = db
        .get(&args.reference)?
        .ok_or_else(|| NotFound(format!("snippet '{}' not found", args.reference)))?;
    if args.highlight && std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none() {
        print_highlighted(&snippet.content, &snippet.language)
    } else {
        print_raw(&snippet.content)
    }
}

fn print_highlighted(content: &str, language: &str) -> Result<()> {
    let _ = language;
    let mut stdout = std::io::stdout().lock();
    for line in content.lines() {
        writeln!(stdout, "\x1b[36m{line}\x1b[0m").context("write highlighted content")?;
    }
    if content.ends_with('\n') {
        stdout.flush().context("flush highlighted content")?;
    }
    Ok(())
}

fn print_raw(content: &str) -> Result<()> {
    std::io::stdout()
        .write_all(content.as_bytes())
        .context("write content")?;
    Ok(())
}

fn find(args: FindArgs, db: &mut Db) -> Result<()> {
    let snippets = db.find(&args.query)?;
    if args.pick {
        if !command_exists("fzf") {
            anyhow::bail!(MissingInput(
                "fzf is not installed; install fzf or run find without --pick".to_owned()
            ));
        }
        let mut child = Command::new("fzf")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .context("launch fzf")?;
        if let Some(mut stdin) = child.stdin.take() {
            for snippet in &snippets {
                writeln!(stdin, "{}", snippet.alias).context("pipe candidates to fzf")?;
            }
        }
        let output = child.wait_with_output().context("wait for fzf")?;
        if !output.status.success() {
            anyhow::bail!("fzf selection cancelled");
        }
        std::io::stdout()
            .write_all(output.stdout.as_slice())
            .context("write selected alias")?;
        return Ok(());
    }
    if args.json {
        serde_json::to_writer_pretty(std::io::stdout(), &snippets).context("write JSON")?;
        println!();
    } else {
        for snippet in snippets {
            println!(
                "{}\t{}\t{}\t{}",
                snippet.id, snippet.alias, snippet.language, snippet.tags
            );
        }
    }
    Ok(())
}

fn command_exists(command: &str) -> bool {
    let checker = if cfg!(windows) { "where" } else { "which" };
    Command::new(checker)
        .arg(command)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn copy(args: CopyArgs, db: &mut Db) -> Result<()> {
    let snippet = db
        .get(&args.reference)?
        .ok_or_else(|| NotFound(format!("snippet '{}' not found", args.reference)))?;
    let mut values = HashMap::new();
    for item in args.vars {
        let Some((key, value)) = item.split_once('=') else {
            anyhow::bail!("invalid --var '{}': expected KEY=VAL", item);
        };
        values.insert(key.to_owned(), value.to_owned());
    }
    let names = find_variables(&snippet.content);
    let mut missing = Vec::new();
    for name in names {
        if values.contains_key(&name) {
            continue;
        }
        if let Some(value) = std::env::var_os(format!("SNAP_VAR_{name}")) {
            values.insert(name.clone(), value.to_string_lossy().into_owned());
            continue;
        }
        let interactive_tty = std::io::stdin().is_terminal()
            || (!std::io::stdin().is_terminal() && cfg!(unix) && controlling_tty_available());
        if interactive_tty {
            match prompt_variable(&name)? {
                Some(value) => {
                    values.insert(name, value);
                }
                None => missing.push(name),
            }
        } else {
            missing.push(name);
        }
    }
    if !missing.is_empty() {
        anyhow::bail!(MissingInput(format!(
            "missing variable values: {}",
            missing.join(", ")
        )));
    }
    let resolved = replace_variables(&snippet.content, &values);
    if args.print {
        std::io::stdout()
            .write_all(resolved.as_bytes())
            .context("write resolved content")?;
    } else {
        copy_to_clipboard(&resolved)?;
        eprintln!("copied {}", snippet.alias);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_to_clipboard(text: &str) -> Result<()> {
    for (command, args) in [
        ("wl-copy", vec![]),
        ("xclip", vec!["-selection", "clipboard"]),
        ("xsel", vec!["--clipboard", "--input"]),
    ] {
        if let Ok(mut child) = Command::new(command)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                if stdin.write_all(text.as_bytes()).is_ok() {
                    if let Ok(status) = child.wait() {
                        if status.success() {
                            return Ok(());
                        }
                    }
                }
            }
        }
    }
    let mut clipboard = arboard::Clipboard::new().context("open clipboard")?;
    clipboard
        .set_text(text.to_owned())
        .context("copy to clipboard")?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn copy_to_clipboard(text: &str) -> Result<()> {
    let mut clipboard = arboard::Clipboard::new().context("open clipboard")?;
    clipboard
        .set_text(text.to_owned())
        .context("copy to clipboard")?;
    Ok(())
}

fn prompt_variable(name: &str) -> Result<Option<String>> {
    eprint!("{name}: ");
    let _ = std::io::stderr().flush();
    #[cfg(unix)]
    let mut tty = fs::OpenOptions::new()
        .read(true)
        .open("/dev/tty")
        .context("open controlling TTY")?;
    #[cfg(windows)]
    let mut tty = fs::OpenOptions::new()
        .read(true)
        .open("CONIN$")
        .context("open console input")?;
    let mut line = String::new();
    let mut reader = BufReader::new(&mut tty);
    reader.read_line(&mut line).context("read TTY input")?;
    let value = line.trim().to_owned();
    if value.is_empty() {
        Ok(None)
    } else {
        Ok(Some(value))
    }
}

fn controlling_tty_available() -> bool {
    #[cfg(unix)]
    {
        fs::OpenOptions::new().read(true).open("/dev/tty").is_ok()
    }
    #[cfg(windows)]
    {
        fs::OpenOptions::new().read(true).open("CONIN$").is_ok()
    }
}

fn edit(args: EditArgs, db: &mut Db) -> Result<()> {
    let mut snippet = db
        .get(&args.reference)?
        .ok_or_else(|| NotFound(format!("snippet '{}' not found", args.reference)))?;
    let extension = if snippet.language.is_empty() {
        ".txt".to_owned()
    } else {
        format!(".{}", snippet.language.trim_start_matches('.'))
    };
    let mut path = std::env::temp_dir();
    path.push(format!("snap-edit-{}{}", std::process::id(), extension));
    fs::write(&path, &snippet.content).context("write temporary edit file")?;
    let mut candidates = editor_candidates();
    if candidates.is_empty() {
        candidates.push(if cfg!(windows) {
            "notepad".to_owned()
        } else {
            "vi".to_owned()
        });
    }
    let mut succeeded = false;
    for editor in candidates {
        if run_editor_command(&editor, &path)? {
            succeeded = true;
            break;
        }
    }
    if !succeeded {
        let _ = fs::remove_file(&path);
        anyhow::bail!("editor failed");
    }
    let edited = fs::read_to_string(&path).context("read edited content")?;
    let _ = fs::remove_file(&path);
    if edited == snippet.content {
        eprintln!("unchanged {}", snippet.alias);
        return Ok(());
    }
    snippet.content = edited;
    db.update(&snippet)?;
    eprintln!("updated {}", snippet.alias);
    Ok(())
}

fn remove(args: RmArgs, db: &mut Db) -> Result<()> {
    let snippet = db
        .get(&args.reference)?
        .ok_or_else(|| NotFound(format!("snippet '{}' not found", args.reference)))?;
    if !args.force {
        if !std::io::stdin().is_terminal() {
            anyhow::bail!(MissingInput(
                "missing --force: cannot confirm removal without a TTY".to_owned()
            ));
        }
        eprint!("Remove {} (id {})? [y/N] ", snippet.alias, snippet.id);
        let _ = std::io::stderr().flush();
        let mut answer = String::new();
        std::io::stdin()
            .read_line(&mut answer)
            .context("read confirmation")?;
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            eprintln!("cancelled");
            return Ok(());
        }
    }
    db.remove(&args.reference)?;
    eprintln!("removed {}", snippet.alias);
    Ok(())
}

fn export_command(args: ExportArgs, db: &mut Db) -> Result<()> {
    let envelope = export(db)?;
    let json = serialize(&envelope)?;
    if let Some(path) = args.file {
        fs::write(path, format!("{json}\n")).context("write export file")?;
    } else {
        println!("{json}");
    }
    Ok(())
}

fn import_command(args: ImportArgs, db: &mut Db) -> Result<()> {
    let policy = match args.on_conflict.to_ascii_lowercase().as_str() {
        "skip" => ConflictPolicy::Skip,
        "rename" => ConflictPolicy::Rename,
        _ => anyhow::bail!(
            "invalid --on-conflict value '{}': use skip or rename",
            args.on_conflict
        ),
    };
    let data = fs::read_to_string(&args.file).context("read import file")?;
    let envelope = deserialize(&data)?;
    let count = snap_core::transfer::import(db, envelope, policy)?;
    eprintln!("imported {count}");
    Ok(())
}

fn completions(args: CompletionArgs) -> Result<()> {
    let mut command = Cli::command();
    let shell = match args.shell {
        CompletionShell::Bash => Shell::Bash,
        CompletionShell::Zsh => Shell::Zsh,
        CompletionShell::Fish => Shell::Fish,
        CompletionShell::Powershell => Shell::PowerShell,
    };
    generate(shell, &mut command, "snap", &mut std::io::stdout());
    Ok(())
}
