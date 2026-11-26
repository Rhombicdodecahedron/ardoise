mod cli;

use std::io::{self, Write};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use clap::Parser;

use ardoise::adapters::catalog::FsPluginCatalog;
use ardoise::adapters::names::{source_name, visible_rows};
use ardoise::adapters::report_json::JsonReporter;
use ardoise::adapters::report_table::TableReporter;
use ardoise::adapters::transcripts::JsonlSessionSource;
use ardoise::domain::ledger::build_ledger;
use ardoise::ports::{Period, ReportMeta, Reporter, SessionSource};

const EXIT_UNKNOWN_SOURCE: u8 = 2;

fn run(cli: cli::Cli, out: &mut dyn Write) -> anyhow::Result<ExitCode> {
    let claude_home = match cli.claude_home {
        Some(path) => path,
        None => std::env::home_dir()
            .context("cannot find the home directory")?
            .join(".claude"),
    };
    let projects_dir = claude_home.join("projects");
    let catalog = FsPluginCatalog::load(&claude_home)?;
    let source = JsonlSessionSource::new(projects_dir.clone(), &catalog);
    if !source.has_session_files() {
        writeln!(
            out,
            "No Claude Code sessions found in {}.",
            projects_dir.display()
        )?;
        return Ok(ExitCode::SUCCESS);
    }

    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
    // Sessions record an absolute working directory; compare like with like.
    let project = cli.project.map(|path| match path.canonicalize() {
        Ok(resolved) => resolved,
        Err(_) => std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path),
    });
    let period = Period {
        since_unix: cli.since.since_unix(now),
        project,
    };
    let (sessions, stats) = source.sessions(&period)?;
    let ledger = build_ledger(&sessions);
    let meta = ReportMeta {
        period_label: cli.since.label(),
        versions: stats.versions,
        include_builtin: cli.include_builtin,
    };
    let reporter: &dyn Reporter = if cli.json {
        &JsonReporter
    } else {
        &TableReporter
    };

    let Some(wanted) = cli.source else {
        reporter.summary(&ledger, &meta, &catalog, out)?;
        return Ok(ExitCode::SUCCESS);
    };
    let rows = visible_rows(&ledger, &meta);
    let found = rows
        .iter()
        .find(|row| source_name(&row.source).eq_ignore_ascii_case(&wanted));
    match found {
        Some(row) => {
            reporter.detail(&ledger, row, &meta, &catalog, out)?;
            Ok(ExitCode::SUCCESS)
        }
        None => {
            let known: Vec<String> = rows.iter().map(|row| source_name(&row.source)).collect();
            eprintln!(
                "Unknown source \"{wanted}\". Known sources: {}",
                known.join(", ")
            );
            Ok(ExitCode::from(EXIT_UNKNOWN_SOURCE))
        }
    }
}

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let mut out = io::stdout().lock();
    match run(cli, &mut out) {
        Ok(code) => code,
        // Output piped into something that stopped reading (`| head`): not an error.
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}
