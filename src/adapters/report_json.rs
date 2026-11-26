use std::io::Write;

use serde_json::{Value, json};

use super::names::{
    component_label, installed, source_kind, source_name, verdict_label, visible_rows,
};
use crate::domain::ledger::{Ledger, SourceRow};
use crate::ports::{PluginCatalog, ReportMeta, Reporter};

pub struct JsonReporter;

fn source_json(row: &SourceRow, catalog: &dyn PluginCatalog) -> Value {
    let by_component: serde_json::Map<String, Value> = row
        .by_component
        .iter()
        .map(|(component, tokens)| (component_label(*component).to_lowercase(), json!(tokens)))
        .collect();
    let items: Vec<Value> = row
        .items
        .iter()
        .map(|item| {
            json!({
                "name": item.name,
                "component": component_label(item.component).to_lowercase(),
                "permanent": item.permanent,
                "uses": item.uses,
            })
        })
        .collect();
    json!({
        "name": source_name(&row.source),
        "kind": source_kind(&row.source),
        "installed": installed(&row.source, catalog),
        "footprint": row.footprint,
        "permanent": row.permanent,
        "on_use": row.on_use,
        "uses": row.uses,
        "sessions_present": row.sessions_present,
        "hook_injections": row.hook_injections,
        "hook_runs": row.hook_runs,
        "verdict": verdict_label(row.verdict).replace(' ', "_"),
        "by_component": by_component,
        "items": items,
    })
}

fn write_json(out: &mut dyn Write, value: &Value) -> anyhow::Result<()> {
    serde_json::to_writer_pretty(&mut *out, value)?;
    writeln!(out)?;
    Ok(())
}

impl Reporter for JsonReporter {
    fn summary(
        &self,
        ledger: &Ledger,
        meta: &ReportMeta,
        catalog: &dyn PluginCatalog,
        out: &mut dyn Write,
    ) -> anyhow::Result<()> {
        let sources: Vec<Value> = visible_rows(ledger, meta)
            .into_iter()
            .map(|row| source_json(row, catalog))
            .collect();
        let report = json!({
            "period": meta.period_label,
            "sessions": ledger.sessions,
            "requests": ledger.requests,
            "partial_sessions": ledger.partial_sessions,
            "compaction_seen": ledger.compaction_seen,
            "versions": meta.versions,
            "estimated": true,
            "sources": sources,
        });
        write_json(out, &report)
    }

    fn detail(
        &self,
        _ledger: &Ledger,
        row: &SourceRow,
        _meta: &ReportMeta,
        catalog: &dyn PluginCatalog,
        out: &mut dyn Write,
    ) -> anyhow::Result<()> {
        write_json(out, &source_json(row, catalog))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::report_table::tests::{ledger, meta, row};
    use crate::adapters::transcripts::attribute::tests::FakeCatalog;
    use crate::domain::ledger::{ItemRow, Verdict};
    use crate::domain::model::{Component, SourceId};

    fn catalog() -> FakeCatalog {
        FakeCatalog {
            installed: vec!["alpha"],
            ..Default::default()
        }
    }

    fn sample() -> SourceRow {
        let mut r = row(SourceId::Plugin("alpha".into()), 200, 0, Verdict::NeverUsed);
        r.by_component = [(Component::Skills, 200)].into();
        r.items = vec![ItemRow {
            component: Component::Skills,
            name: "alpha:one".into(),
            permanent: 200,
            uses: 0,
        }];
        r
    }

    #[test]
    fn summary_is_valid_json_with_raw_numbers() {
        let l = ledger(vec![sample(), row(SourceId::BuiltIn, 9, 1, Verdict::Used)]);
        let mut out = Vec::new();
        JsonReporter
            .summary(&l, &meta(), &catalog(), &mut out)
            .unwrap();
        let v: Value = serde_json::from_slice(&out).unwrap();

        assert_eq!(v["period"], "last 30 days");
        assert_eq!(v["sessions"], 142);
        assert_eq!(v["requests"], 3910);
        assert_eq!(v["estimated"], true);
        assert_eq!(v["compaction_seen"], true);
        let sources = v["sources"].as_array().unwrap();
        assert_eq!(sources.len(), 1, "built-in hidden by default");
        let s = &sources[0];
        assert_eq!(s["name"], "alpha");
        assert_eq!(s["kind"], "plugin");
        assert_eq!(s["installed"], true);
        assert_eq!(s["footprint"], 4200);
        assert_eq!(s["permanent"], 200);
        assert_eq!(s["verdict"], "never_used");
        assert_eq!(s["by_component"]["skills"], 200);
        assert_eq!(s["items"][0]["name"], "alpha:one");
        assert_eq!(s["items"][0]["component"], "skills");
        assert_eq!(s["items"][0]["uses"], 0);
    }

    #[test]
    fn detail_emits_the_single_source() {
        let r = sample();
        let l = ledger(vec![r.clone()]);
        let mut out = Vec::new();
        JsonReporter
            .detail(&l, &r, &meta(), &catalog(), &mut out)
            .unwrap();
        let v: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(v["name"], "alpha");
        assert_eq!(v["sessions_present"], 3);
    }
}
