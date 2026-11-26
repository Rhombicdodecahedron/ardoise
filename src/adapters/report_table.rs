use std::io::Write;

use super::names::{component_label, installed, source_name, verdict_label, visible_rows};
use crate::domain::ledger::{Ledger, SourceRow, Verdict};
use crate::ports::{PluginCatalog, ReportMeta, Reporter};

pub struct TableReporter;

/// `4200` → `4 200`.
fn group_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// Every token count is an estimate, hence the `≈`.
fn format_tokens(tokens: u64) -> String {
    match tokens {
        0 => "0".to_string(),
        1..=9_999 => format!("≈ {}", group_thousands(tokens)),
        10_000..=999_999 => format!("≈ {:.1} k", tokens as f64 / 1_000.0),
        _ => format!("≈ {:.1} M", tokens as f64 / 1_000_000.0),
    }
}

/// Pads cells into columns; the first column is left-aligned, the others right-aligned.
fn write_table(out: &mut dyn Write, indent: &str, rows: &[Vec<String>]) -> anyhow::Result<()> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |c: usize| {
        rows.iter()
            .filter_map(|r| r.get(c))
            .map(|cell| cell.chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..columns).map(width).collect();
    for row in rows {
        let mut line = String::from(indent);
        for (c, cell) in row.iter().enumerate() {
            let pad = " ".repeat(widths[c] - cell.chars().count());
            if c == 0 {
                line.push_str(cell);
                line.push_str(&pad);
            } else {
                line.push_str("  ");
                line.push_str(&pad);
                line.push_str(cell);
            }
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(())
}

fn display_name(row: &SourceRow, catalog: &dyn PluginCatalog) -> String {
    let name = source_name(&row.source);
    match installed(&row.source, catalog) {
        Some(false) => format!("{name} (not installed locally)"),
        _ => name,
    }
}

fn write_header(out: &mut dyn Write, ledger: &Ledger, meta: &ReportMeta) -> anyhow::Result<()> {
    writeln!(
        out,
        "Period: {} · {} sessions · {} requests",
        meta.period_label,
        group_thousands(ledger.sessions),
        group_thousands(ledger.requests)
    )?;
    writeln!(
        out,
        "Main conversation only. Token counts are estimates (≈)."
    )?;
    if ledger.partial_sessions > 0 {
        writeln!(
            out,
            "{} sessions read partially (unreadable lines skipped).",
            ledger.partial_sessions
        )?;
    }
    if !meta.versions.is_empty() {
        let versions: Vec<&str> = meta.versions.iter().map(String::as_str).collect();
        writeln!(out, "Claude Code versions seen: {}.", versions.join(", "))?;
    }
    if !ledger.compaction_seen {
        writeln!(
            out,
            "No compaction marker recognised: hook text is counted to the end of each session."
        )?;
    }
    writeln!(out)?;
    Ok(())
}

const COLUMNS: [&str; 6] = [
    "Source",
    "Footprint",
    "Permanent",
    "On use",
    "Uses",
    "Verdict",
];

fn source_cells(row: &SourceRow, catalog: &dyn PluginCatalog) -> Vec<String> {
    let uses = if row.verdict == Verdict::AlwaysOn && row.uses == 0 {
        "—".to_string()
    } else {
        group_thousands(row.uses)
    };
    vec![
        display_name(row, catalog),
        format_tokens(row.footprint),
        format_tokens(row.permanent),
        format_tokens(row.on_use),
        uses,
        verdict_label(row.verdict).to_string(),
    ]
}

fn write_sources(
    out: &mut dyn Write,
    rows: &[&SourceRow],
    catalog: &dyn PluginCatalog,
) -> anyhow::Result<()> {
    let mut table = vec![COLUMNS.iter().map(|c| c.to_string()).collect::<Vec<_>>()];
    table.extend(rows.iter().map(|row| source_cells(row, catalog)));
    write_table(out, "", &table)
}

impl Reporter for TableReporter {
    fn summary(
        &self,
        ledger: &Ledger,
        meta: &ReportMeta,
        catalog: &dyn PluginCatalog,
        out: &mut dyn Write,
    ) -> anyhow::Result<()> {
        write_header(out, ledger, meta)?;
        let rows = visible_rows(ledger, meta);
        if rows.is_empty() {
            writeln!(out, "No plugin or MCP context found in this period.")?;
            return Ok(());
        }
        write_sources(out, &rows, catalog)
    }

    fn detail(
        &self,
        ledger: &Ledger,
        row: &SourceRow,
        meta: &ReportMeta,
        catalog: &dyn PluginCatalog,
        out: &mut dyn Write,
    ) -> anyhow::Result<()> {
        write_header(out, ledger, meta)?;
        write_sources(out, &[row], catalog)?;

        writeln!(out, "\nBy component:")?;
        let total: u64 = row.by_component.values().sum();
        let components: Vec<Vec<String>> = row
            .by_component
            .iter()
            .map(|(component, tokens)| {
                let share = (*tokens as f64 * 100.0 / total.max(1) as f64).round();
                vec![
                    component_label(*component).to_string(),
                    format_tokens(*tokens),
                    format!("{share}%"),
                ]
            })
            .collect();
        write_table(out, "  ", &components)?;

        writeln!(out, "\nItems:")?;
        let mut items = vec![vec![
            "Name".to_string(),
            "Component".to_string(),
            "Permanent".to_string(),
            "Uses".to_string(),
        ]];
        items.extend(row.items.iter().map(|item| {
            vec![
                item.name.clone(),
                component_label(item.component).to_string(),
                format_tokens(item.permanent),
                group_thousands(item.uses),
            ]
        }));
        write_table(out, "  ", &items)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::adapters::transcripts::attribute::tests::FakeCatalog;
    use crate::domain::ledger::ItemRow;
    use crate::domain::model::Component;
    use crate::domain::model::SourceId;
    use std::collections::BTreeMap;

    pub(crate) fn row(source: SourceId, permanent: u64, uses: u64, verdict: Verdict) -> SourceRow {
        SourceRow {
            source,
            footprint: 4200,
            permanent,
            on_use: 0,
            uses,
            sessions_present: 3,
            hook_injections: 0,
            hook_runs: 0,
            verdict,
            by_component: BTreeMap::new(),
            items: Vec::new(),
        }
    }

    pub(crate) fn ledger(rows: Vec<SourceRow>) -> Ledger {
        Ledger {
            sessions: 142,
            requests: 3910,
            partial_sessions: 0,
            compaction_seen: true,
            rows,
        }
    }

    pub(crate) fn meta() -> ReportMeta {
        ReportMeta {
            period_label: "last 30 days".into(),
            ..Default::default()
        }
    }

    fn catalog() -> FakeCatalog {
        FakeCatalog {
            installed: vec!["alpha"],
            ..Default::default()
        }
    }

    fn summary(ledger: &Ledger, meta: &ReportMeta) -> String {
        let mut out = Vec::new();
        TableReporter
            .summary(ledger, meta, &catalog(), &mut out)
            .unwrap();
        String::from_utf8(out).unwrap()
    }

    fn alpha(permanent: u64, uses: u64, verdict: Verdict) -> SourceRow {
        row(SourceId::Plugin("alpha".into()), permanent, uses, verdict)
    }

    #[test]
    fn header_lines_exact() {
        let text = summary(&ledger(vec![alpha(10, 1, Verdict::Used)]), &meta());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            "Period: last 30 days · 142 sessions · 3 910 requests"
        );
        assert_eq!(
            lines[1],
            "Main conversation only. Token counts are estimates (≈)."
        );
        assert_eq!(lines[2], "");
        assert_eq!(
            lines[3].split_whitespace().collect::<Vec<_>>(),
            vec![
                "Source",
                "Footprint",
                "Permanent",
                "On",
                "use",
                "Uses",
                "Verdict"
            ]
        );
    }

    #[test]
    fn numbers_formatted() {
        assert_eq!(format_tokens(0), "0");
        assert_eq!(format_tokens(450), "≈ 450");
        assert_eq!(format_tokens(4200), "≈ 4 200");
        assert_eq!(format_tokens(9999), "≈ 9 999");
        assert_eq!(format_tokens(310_000), "≈ 310.0 k");
        assert_eq!(format_tokens(16_400_000), "≈ 16.4 M");
    }

    #[test]
    fn row_shows_all_columns() {
        let mut r = alpha(16_400_000, 312, Verdict::Used);
        r.on_use = 310_000;
        let text = summary(&ledger(vec![r]), &meta());
        let line = text.lines().find(|l| l.starts_with("alpha")).unwrap();
        for cell in ["≈ 4 200", "≈ 16.4 M", "≈ 310.0 k", "312", "used"] {
            assert!(line.contains(cell), "{cell} missing in {line:?}");
        }
    }

    #[test]
    fn builtin_hidden_by_default_shown_with_flag() {
        let l = ledger(vec![
            alpha(10, 1, Verdict::Used),
            row(SourceId::BuiltIn, 99, 1, Verdict::Used),
        ]);
        assert!(!summary(&l, &meta()).contains("Claude Code (built-in)"));
        let with = ReportMeta {
            include_builtin: true,
            ..meta()
        };
        assert!(summary(&l, &with).contains("Claude Code (built-in)"));
    }

    #[test]
    fn not_installed_suffix() {
        let l = ledger(vec![
            alpha(10, 1, Verdict::Used),
            row(SourceId::Plugin("gone".into()), 5, 1, Verdict::Used),
        ]);
        let text = summary(&l, &meta());
        assert!(text.contains("gone (not installed locally)"));
        assert!(!text.contains("alpha (not installed"));
    }

    #[test]
    fn always_on_shows_dash_for_uses() {
        let text = summary(&ledger(vec![alpha(10, 0, Verdict::AlwaysOn)]), &meta());
        let line = text.lines().find(|l| l.starts_with("alpha")).unwrap();
        assert!(line.contains("—"));
        assert!(line.ends_with("always on"));
    }

    #[test]
    fn optional_notes() {
        let quiet = summary(&ledger(vec![alpha(10, 1, Verdict::Used)]), &meta());
        assert!(!quiet.contains("read partially"));
        assert!(!quiet.contains("versions seen"));
        assert!(!quiet.contains("No compaction marker"));

        let mut l = ledger(vec![alpha(10, 1, Verdict::Used)]);
        l.partial_sessions = 2;
        l.compaction_seen = false;
        let mut m = meta();
        m.versions = ["2.1.330".to_string(), "2.1.332".to_string()].into();
        let noisy = summary(&l, &m);
        assert!(noisy.contains("2 sessions read partially (unreadable lines skipped)."));
        assert!(noisy.contains("Claude Code versions seen: 2.1.330, 2.1.332."));
        assert!(noisy.contains(
            "No compaction marker recognised: hook text is counted to the end of each session."
        ));
    }

    #[test]
    fn empty_ledger_message() {
        let only_builtin = ledger(vec![row(SourceId::BuiltIn, 99, 1, Verdict::Used)]);
        assert!(
            summary(&only_builtin, &meta())
                .contains("No plugin or MCP context found in this period.")
        );
    }

    #[test]
    fn detail_lists_components_and_items_in_ledger_order() {
        let mut r = alpha(200, 3, Verdict::Used);
        r.by_component = [(Component::Hooks, 50), (Component::Skills, 150)].into();
        r.items = vec![
            ItemRow {
                component: Component::Skills,
                name: "alpha:idle".into(),
                permanent: 100,
                uses: 0,
            },
            ItemRow {
                component: Component::Skills,
                name: "alpha:busy".into(),
                permanent: 50,
                uses: 3,
            },
        ];
        let l = ledger(vec![r.clone()]);
        let mut out = Vec::new();
        TableReporter
            .detail(&l, &r, &meta(), &catalog(), &mut out)
            .unwrap();
        let text = String::from_utf8(out).unwrap();

        assert!(text.starts_with("Period: last 30 days"));
        assert!(text.contains("By component:"));
        let hooks = text
            .lines()
            .find(|l| l.trim_start().starts_with("hooks"))
            .unwrap();
        assert!(hooks.contains("≈ 50") && hooks.contains("25%"), "{hooks:?}");
        let skills = text
            .lines()
            .find(|l| l.trim_start().starts_with("skills"))
            .unwrap();
        assert!(skills.contains("75%"), "{skills:?}");
        assert!(text.contains("Items:"));
        assert!(text.find("alpha:idle").unwrap() < text.find("alpha:busy").unwrap());
    }
}
