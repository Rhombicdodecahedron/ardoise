use std::path::PathBuf;

use clap::Parser;

/// How far back to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Since {
    Days(u32),
    All,
}

impl Since {
    pub fn label(self) -> String {
        match self {
            Since::Days(days) => format!("last {days} days"),
            Since::All => "all time".to_string(),
        }
    }

    pub fn since_unix(self, now_unix: i64) -> Option<i64> {
        match self {
            Since::Days(days) => Some(now_unix - i64::from(days) * 86_400),
            Since::All => None,
        }
    }
}

fn parse_since(text: &str) -> Result<Since, String> {
    if text == "all" {
        return Ok(Since::All);
    }
    text.strip_suffix('d')
        .and_then(|days| days.parse::<u32>().ok())
        .filter(|days| *days > 0)
        .map(Since::Days)
        .ok_or_else(|| "expected a number of days such as 7d, 30d, 90d, or all".to_string())
}

/// What each Claude Code plugin costs in context, and how often it is actually used.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {
    /// Show the detail of one source (a plugin name, as printed in the first column)
    pub source: Option<String>,

    /// Period to cover: 7d, 30d, 90d, any <n>d, or all
    #[arg(long, default_value = "30d", value_parser = parse_since)]
    pub since: Since,

    /// Only sessions started in this directory or below
    #[arg(long, value_name = "PATH")]
    pub project: Option<PathBuf>,

    /// Print JSON instead of a table
    #[arg(long)]
    pub json: bool,

    /// Also show context that ships with Claude Code itself
    #[arg(long)]
    pub include_builtin: bool,

    /// Claude Code data directory [default: ~/.claude]
    #[arg(long, value_name = "PATH")]
    pub claude_home: Option<PathBuf>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn since_values() {
        assert_eq!(parse_since("30d"), Ok(Since::Days(30)));
        assert_eq!(parse_since("all"), Ok(Since::All));
        assert!(parse_since("soon").is_err());
        assert!(parse_since("0d").is_err());
        assert!(parse_since("d").is_err());
    }

    #[test]
    fn since_to_unix_and_label() {
        assert_eq!(
            Since::Days(2).since_unix(1_000_000),
            Some(1_000_000 - 172_800)
        );
        assert_eq!(Since::All.since_unix(1_000_000), None);
        assert_eq!(Since::Days(7).label(), "last 7 days");
        assert_eq!(Since::All.label(), "all time");
    }
}
