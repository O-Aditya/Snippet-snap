use assert_cmd::Command;
use tempfile::TempDir;

fn temp_db() -> (TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir
        .path()
        .join("snippets.db")
        .to_string_lossy()
        .into_owned();
    (dir, path)
}

#[test]
fn add_list_show_and_rm() {
    let (_dir, db) = temp_db();
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "add", "hello", "-l", "text", "-c", "world"])
        .assert()
        .success();
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "ls"])
        .assert()
        .success()
        .stdout(predicates::str::contains("hello"));
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "show", "hello"])
        .assert()
        .success()
        .stdout("world");
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "rm", "hello", "-f"])
        .assert()
        .success();
}

#[test]
fn copy_print_resolves_environment_variable() {
    let (_dir, db) = temp_db();
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "add", "greet", "-c", "hello {{NAME}}"])
        .assert()
        .success();
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "copy", "greet", "--print"])
        .env("SNAP_VAR_NAME", "Ada")
        .assert()
        .success()
        .stdout("hello Ada");
}

#[test]
fn missing_placeholder_exits_two() {
    let (_dir, db) = temp_db();
    Command::cargo_bin("snap")
        .unwrap()
        .args([
            "--db",
            &db,
            "add",
            "vars",
            "-c",
            "{{FIRST}} {{SECOND}} {{FIRST}}",
        ])
        .assert()
        .success();
    Command::cargo_bin("snap")
        .unwrap()
        .args(["--db", &db, "copy", "vars", "--print"])
        .assert()
        .code(2)
        .stderr(predicates::str::contains("FIRST"))
        .stderr(predicates::str::contains("SECOND"));
}
