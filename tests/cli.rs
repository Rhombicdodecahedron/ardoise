use std::fs;
use std::path::Path;

use assert_cmd::Command;
use serde_json::{Value, json};
use tempfile::TempDir;

/// Seconds since the epoch, formatted like transcript timestamps.
fn timestamp(unix: u64) -> String {
    let days = unix / 86_400;
    let (z, secs) = (days as i64 + 719_468, unix % 86_400);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        secs / 3_600,
        secs % 3_600 / 60,
        secs % 60
    )
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn session_lines(session: &str, started: u64) -> String {
    let common = |n: usize, mut body: Value| {
        let extra = json!({"uuid": format!("{session}-{n}"), "sessionId": session,
            "timestamp": timestamp(started), "version": "2.1.330", "cwd": "/work/proj"});
        for (k, v) in extra.as_object().unwrap() {
            body[k] = v.clone();
        }
        format!("{body}\n")
    };
    [
        common(1, json!({"type": "attachment", "attachment": {"type": "skill_listing",
            "content": "- alpha:one: Does one thing\n- alpha:two: Does another thing",
            "names": ["alpha:one", "alpha:two"]}})),
        common(2, json!({"type": "attachment", "attachment": {"type": "deferred_tools_record",
            "entries": [{"name": "mcp__figma__shot", "description": "Takes a screenshot",
                "input_schema": {"type": "object"}, "defer_loading": false}]}})),
        common(3, json!({"type": "assistant", "message": {"id": format!("{session}-m1"), "model": "claude-x",
            "content": [{"type": "tool_use", "id": format!("{session}-t1"), "name": "Skill",
                "input": {"skill": "alpha:one"}}]}})),
        common(4, json!({"type": "assistant", "message": {"id": format!("{session}-m2"), "model": "claude-x",
            "content": [{"type": "text", "text": "done"}]}})),
    ]
    .concat()
}

/// A fake `~/.claude` with plugin `alpha`, one recent session and one from 60 days ago.
fn claude_home() -> TempDir {
    let home = TempDir::new().unwrap();
    let root = home.path();
    let alpha = root.join("plugins/cache/market/alpha/1.0.0");
    fs::create_dir_all(&alpha).unwrap();
    fs::write(
        root.join("plugins/installed_plugins.json"),
        json!({"version": 2, "plugins": {"alpha@market": [{"installPath": alpha}]}}).to_string(),
    )
    .unwrap();
    let projects = root.join("projects/proj");
    fs::create_dir_all(&projects).unwrap();
    fs::write(
        projects.join("recent.jsonl"),
        session_lines("recent", now() - 3_600),
    )
    .unwrap();
    fs::write(
        projects.join("old.jsonl"),
        session_lines("old", now() - 60 * 86_400),
    )
    .unwrap();
    home
}

fn ardoise(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("ardoise").unwrap();
    cmd.arg("--claude-home").arg(home);
    cmd
}

fn stdout(cmd: &mut Command) -> String {
    let output = cmd.assert().success().get_output().stdout.clone();
    String::from_utf8(output).unwrap()
}

#[test]
fn summary_runs_on_fixtures() {
    let home = claude_home();
    let text = stdout(&mut ardoise(home.path()));
    assert!(
        text.contains("Period: last 30 days · 1 sessions · 2 requests"),
        "{text}"
    );
    let alpha = text
        .lines()
        .find(|l| l.starts_with("alpha"))
        .expect("alpha row");
    assert!(alpha.ends_with("used"), "{alpha}");
    let figma = text
        .lines()
        .find(|l| l.starts_with("figma (MCP)"))
        .expect("figma row");
    assert!(figma.ends_with("never used"), "{figma}");
}

#[test]
fn since_all_includes_older_sessions() {
    let home = claude_home();
    let text = stdout(ardoise(home.path()).args(["--since", "all"]));
    assert!(
        text.contains("Period: all time · 2 sessions · 4 requests"),
        "{text}"
    );
}

#[test]
fn since_accepts_any_number_of_days() {
    let home = claude_home();
    let text = stdout(ardoise(home.path()).args(["--since", "90d"]));
    assert!(text.contains("Period: last 90 days · 2 sessions"), "{text}");
}

#[test]
fn project_filter_excludes_other_projects() {
    let home = claude_home();
    let text = stdout(ardoise(home.path()).args(["--project", "/elsewhere"]));
    assert!(text.contains("0 sessions"), "{text}");
    assert!(
        text.contains("No plugin or MCP context found in this period."),
        "{text}"
    );
}

#[test]
fn relative_project_path_is_resolved_against_the_current_directory() {
    let home = claude_home();
    let text = stdout(
        ardoise(home.path())
            .current_dir("/")
            .args(["--project", "work"]),
    );
    assert!(text.contains("1 sessions"), "{text}");
}

#[test]
fn detail_for_known_source_ignores_case() {
    let home = claude_home();
    let text = stdout(ardoise(home.path()).arg("ALPHA"));
    assert!(text.contains("By component:"), "{text}");
    assert!(
        text.find("alpha:two").unwrap() < text.find("alpha:one").unwrap(),
        "never used first"
    );
}

#[test]
fn unknown_source_exits_2_and_lists_sources() {
    let home = claude_home();
    let assert = ardoise(home.path()).arg("nope").assert().code(2);
    let stderr = String::from_utf8(assert.get_output().stderr.clone()).unwrap();
    assert!(
        stderr.contains("Unknown source \"nope\". Known sources: "),
        "{stderr}"
    );
    assert!(
        stderr.contains("alpha") && stderr.contains("figma (MCP)"),
        "{stderr}"
    );
}

#[test]
fn missing_projects_dir_is_friendly() {
    let home = TempDir::new().unwrap();
    let text = stdout(&mut ardoise(home.path()));
    assert!(text.contains("No Claude Code sessions found in"), "{text}");
}

#[test]
fn json_flag_outputs_json() {
    let home = claude_home();
    let text = stdout(ardoise(home.path()).arg("--json"));
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["sessions"], 1);
    assert_eq!(v["sources"][0]["name"], "alpha");
}

#[test]
fn invalid_since_is_rejected() {
    let home = claude_home();
    ardoise(home.path())
        .args(["--since", "soon"])
        .assert()
        .failure()
        .code(2);
}

#[test]
fn claude_home_is_left_untouched() {
    let home = claude_home();
    let before: Vec<_> = walk(home.path());
    stdout(&mut ardoise(home.path()));
    assert_eq!(before, walk(home.path()));
}

fn walk(dir: &Path) -> Vec<(std::path::PathBuf, u64)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        } else {
            found.push((path.clone(), fs::metadata(&path).unwrap().len()));
        }
    }
    found.sort();
    found
}
