use std::collections::BTreeMap;

use super::model::{Component, Event, Session, SourceId};
use super::session_cost::session_cost;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    AlwaysOn,
    NeverUsed,
    RarelyUsed,
    Used,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRow {
    pub component: Component,
    pub name: String,
    pub permanent: u64,
    pub uses: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
    pub source: SourceId,
    /// Mean tokens re-read per request, over the sessions where the source was present.
    pub footprint: u64,
    pub permanent: u64,
    pub on_use: u64,
    pub uses: u64,
    pub sessions_present: u64,
    pub hook_injections: u64,
    pub hook_runs: u64,
    pub verdict: Verdict,
    pub by_component: BTreeMap<Component, u64>,
    pub items: Vec<ItemRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ledger {
    pub sessions: u64,
    pub requests: u64,
    pub partial_sessions: u64,
    pub compaction_seen: bool,
    pub rows: Vec<SourceRow>,
}

#[derive(Default)]
struct Totals {
    footprint_sum: u64,
    permanent: u64,
    on_use: u64,
    uses: u64,
    sessions_present: u64,
    hook_injections: u64,
    hook_runs: u64,
    by_component: BTreeMap<Component, u64>,
    items: BTreeMap<(Component, String), (u64, u64)>,
}

/// A source whose hooks ran works without being invoked: its use cannot be measured.
fn verdict(uses: u64, permanent: u64, hook_activity: u64, sessions_present: u64) -> Verdict {
    if uses == 0 && hook_activity > 0 {
        Verdict::AlwaysOn
    } else if uses == 0 && permanent > 0 {
        Verdict::NeverUsed
    } else if uses * 10 < sessions_present {
        Verdict::RarelyUsed
    } else {
        Verdict::Used
    }
}

/// Aggregates sessions into one row per source. Sessions without any model
/// request are left out entirely.
pub fn build_ledger(sessions: &[Session]) -> Ledger {
    let mut ledger = Ledger::default();
    let mut totals: BTreeMap<SourceId, Totals> = BTreeMap::new();

    for session in sessions {
        let cost = session_cost(session);
        if cost.requests == 0 {
            continue;
        }
        ledger.sessions += 1;
        ledger.requests += cost.requests;
        ledger.partial_sessions += u64::from(session.partial);
        ledger.compaction_seen |= session.events.contains(&Event::Compaction);

        for (source, c) in cost.by_source {
            let idle = c.permanent == 0 && c.on_use == 0 && c.uses == 0;
            if idle && c.hook_injections == 0 && c.hook_runs == 0 {
                continue;
            }
            let t = totals.entry(source).or_default();
            t.sessions_present += 1;
            t.footprint_sum += c.permanent / cost.requests;
            t.permanent += c.permanent;
            t.on_use += c.on_use;
            t.uses += c.uses;
            t.hook_injections += c.hook_injections;
            t.hook_runs += c.hook_runs;
            for (component, tokens) in c.by_component {
                *t.by_component.entry(component).or_default() += tokens;
            }
            for (key, item) in c.items {
                let entry = t.items.entry(key).or_default();
                entry.0 += item.permanent;
                entry.1 += item.uses;
            }
        }
    }

    ledger.rows = totals
        .into_iter()
        .map(|(source, t)| {
            let mut items: Vec<ItemRow> = t
                .items
                .into_iter()
                .map(|((component, name), (permanent, uses))| ItemRow {
                    component,
                    name,
                    permanent,
                    uses,
                })
                .collect();
            items.sort_by(|a, b| {
                a.uses
                    .cmp(&b.uses)
                    .then(b.permanent.cmp(&a.permanent))
                    .then(a.name.cmp(&b.name))
            });
            SourceRow {
                footprint: t.footprint_sum / t.sessions_present,
                verdict: verdict(
                    t.uses,
                    t.permanent,
                    t.hook_injections + t.hook_runs,
                    t.sessions_present,
                ),
                source,
                permanent: t.permanent,
                on_use: t.on_use,
                uses: t.uses,
                sessions_present: t.sessions_present,
                hook_injections: t.hook_injections,
                hook_runs: t.hook_runs,
                by_component: t.by_component,
                items,
            }
        })
        .collect();
    ledger
        .rows
        .sort_by(|a, b| b.permanent.cmp(&a.permanent).then(a.source.cmp(&b.source)));
    ledger
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::{ElementKey, ElementKind};

    fn plugin(name: &str) -> SourceId {
        SourceId::Plugin(name.into())
    }

    fn set(source: SourceId, kind: ElementKind, name: &str, tokens: u64) -> Event {
        Event::ElementSet {
            source,
            key: ElementKey {
                kind,
                name: name.into(),
            },
            tokens,
        }
    }

    fn skill(source: &str, name: &str, tokens: u64) -> Event {
        set(plugin(source), ElementKind::SkillLine, name, tokens)
    }

    fn hook(source: &str, tokens: u64) -> Event {
        Event::ElementAdded {
            source: plugin(source),
            kind: ElementKind::HookText,
            item: None,
            tokens,
        }
    }

    fn used(source: &str, item: &str) -> Event {
        Event::Use {
            source: plugin(source),
            component: Component::Skills,
            item: item.into(),
        }
    }

    fn session(events: Vec<Event>) -> Session {
        Session {
            id: "s".into(),
            cwd: "/w".into(),
            started_at_unix: 0,
            partial: false,
            events,
        }
    }

    fn requests(n: usize) -> Vec<Event> {
        vec![Event::Request; n]
    }

    fn row<'a>(ledger: &'a Ledger, name: &str) -> &'a SourceRow {
        ledger
            .rows
            .iter()
            .find(|r| r.source == plugin(name))
            .expect("row")
    }

    #[test]
    fn footprint_is_mean_tokens_per_request() {
        let a = session([vec![skill("p", "a", 100)], requests(2)].concat());
        let b = session([vec![skill("p", "a", 100)], requests(5)].concat());
        let ledger = build_ledger(&[a, b]);
        assert_eq!(row(&ledger, "p").footprint, 100);
        assert_eq!(row(&ledger, "p").permanent, 700);
        assert_eq!(ledger.requests, 7);
        assert_eq!(ledger.sessions, 2);
    }

    #[test]
    fn zero_request_sessions_are_dropped() {
        let empty = session(vec![skill("p", "a", 100)]);
        let real = session([vec![skill("p", "a", 100)], requests(1)].concat());
        let ledger = build_ledger(&[empty, real]);
        assert_eq!(ledger.sessions, 1);
        assert_eq!(row(&ledger, "p").sessions_present, 1);
    }

    #[test]
    fn verdict_always_on() {
        let s = session([vec![hook("p", 10), skill("p", "a", 100)], requests(1)].concat());
        assert_eq!(row(&build_ledger(&[s]), "p").verdict, Verdict::AlwaysOn);
    }

    #[test]
    fn verdict_always_on_for_hooks_that_run_silently() {
        let s = session(
            [
                vec![
                    Event::HookRan {
                        source: plugin("p"),
                    },
                    skill("p", "a", 100),
                ],
                requests(1),
            ]
            .concat(),
        );
        let ledger = build_ledger(&[s]);
        assert_eq!(row(&ledger, "p").verdict, Verdict::AlwaysOn);
        assert_eq!(row(&ledger, "p").hook_runs, 1);
    }

    #[test]
    fn source_with_only_silent_hooks_is_present() {
        let s = session(
            [
                vec![Event::HookRan {
                    source: plugin("p"),
                }],
                requests(1),
            ]
            .concat(),
        );
        assert_eq!(row(&build_ledger(&[s]), "p").sessions_present, 1);
    }

    #[test]
    fn verdict_never_used() {
        let s = session(
            [
                vec![set(plugin("p"), ElementKind::McpToolName, "t", 5)],
                requests(1),
            ]
            .concat(),
        );
        assert_eq!(row(&build_ledger(&[s]), "p").verdict, Verdict::NeverUsed);
    }

    #[test]
    fn verdict_rarely_used_below_one_use_per_ten_sessions() {
        let mut sessions: Vec<Session> = (0..11)
            .map(|_| session([vec![skill("p", "a", 100)], requests(1)].concat()))
            .collect();
        sessions[0].events.push(used("p", "a"));
        assert_eq!(
            row(&build_ledger(&sessions), "p").verdict,
            Verdict::RarelyUsed
        );

        sessions.pop();
        assert_eq!(row(&build_ledger(&sessions), "p").verdict, Verdict::Used);
    }

    #[test]
    fn rows_sorted_by_permanent_desc() {
        let s = session(
            [
                vec![
                    skill("small", "a", 10),
                    skill("big", "b", 100),
                    skill("mid", "c", 50),
                ],
                requests(1),
            ]
            .concat(),
        );
        let names: Vec<_> = build_ledger(&[s])
            .rows
            .into_iter()
            .map(|r| r.source)
            .collect();
        assert_eq!(names, vec![plugin("big"), plugin("mid"), plugin("small")]);
    }

    #[test]
    fn items_never_used_first() {
        let s = session(
            [
                vec![
                    skill("p", "busy", 10),
                    skill("p", "idle-small", 5),
                    skill("p", "idle-big", 50),
                ],
                requests(1),
                vec![used("p", "busy")],
            ]
            .concat(),
        );
        let ledger = build_ledger(&[s]);
        let names: Vec<_> = row(&ledger, "p")
            .items
            .iter()
            .map(|i| i.name.as_str())
            .collect();
        assert_eq!(names, vec!["idle-big", "idle-small", "busy"]);
    }

    #[test]
    fn partial_sessions_counted() {
        let mut s = session(requests(1));
        s.partial = true;
        assert_eq!(build_ledger(&[s]).partial_sessions, 1);
    }

    #[test]
    fn compaction_seen_is_reported() {
        let plain = session(requests(1));
        assert!(!build_ledger(std::slice::from_ref(&plain)).compaction_seen);
        let compacted = session(vec![Event::Request, Event::Compaction, Event::Request]);
        assert!(build_ledger(&[plain, compacted]).compaction_seen);
    }
}
