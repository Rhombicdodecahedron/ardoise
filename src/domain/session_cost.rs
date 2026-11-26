use std::collections::BTreeMap;

use super::model::{Component, ElementKey, ElementKind, Event, Session, SourceId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemCost {
    pub permanent: u64,
    pub uses: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SourceSessionCost {
    pub permanent: u64,
    pub on_use: u64,
    pub uses: u64,
    pub hook_injections: u64,
    pub hook_runs: u64,
    /// Permanent cost per component.
    pub by_component: BTreeMap<Component, u64>,
    /// Named skills, tools and agents.
    pub items: BTreeMap<(Component, String), ItemCost>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionCost {
    pub requests: u64,
    pub by_source: BTreeMap<SourceId, SourceSessionCost>,
}

struct Unkeyed {
    source: SourceId,
    kind: ElementKind,
    tokens: u64,
}

/// Replays a session: every live element is charged once per model request
/// made after it appeared.
pub fn session_cost(session: &Session) -> SessionCost {
    let mut cost = SessionCost::default();
    let mut keyed: BTreeMap<ElementKey, (SourceId, u64)> = BTreeMap::new();
    let mut unkeyed: Vec<Unkeyed> = Vec::new();

    for event in &session.events {
        match event {
            Event::ElementSet {
                source,
                key,
                tokens,
            } => {
                keyed.insert(key.clone(), (source.clone(), *tokens));
            }
            Event::ElementAdded {
                source,
                kind,
                tokens,
                ..
            } => {
                if *kind == ElementKind::HookText {
                    cost.by_source
                        .entry(source.clone())
                        .or_default()
                        .hook_injections += 1;
                }
                unkeyed.push(Unkeyed {
                    source: source.clone(),
                    kind: *kind,
                    tokens: *tokens,
                });
            }
            Event::HookRan { source } => {
                cost.by_source.entry(source.clone()).or_default().hook_runs += 1;
            }
            Event::ElementRemoved { key } => {
                keyed.remove(key);
            }
            Event::Compaction => unkeyed.clear(),
            Event::Use {
                source,
                component,
                item,
            } => {
                let entry = cost.by_source.entry(source.clone()).or_default();
                entry.uses += 1;
                entry
                    .items
                    .entry((*component, item.clone()))
                    .or_default()
                    .uses += 1;
            }
            Event::Request => {
                cost.requests += 1;
                for (key, (source, tokens)) in &keyed {
                    let entry = cost.by_source.entry(source.clone()).or_default();
                    let component = key.kind.component();
                    entry.permanent += tokens;
                    *entry.by_component.entry(component).or_default() += tokens;
                    entry
                        .items
                        .entry((component, key.name.clone()))
                        .or_default()
                        .permanent += tokens;
                }
                for element in &unkeyed {
                    let entry = cost.by_source.entry(element.source.clone()).or_default();
                    if element.kind.on_use() {
                        entry.on_use += element.tokens;
                    } else {
                        entry.permanent += element.tokens;
                        *entry
                            .by_component
                            .entry(element.kind.component())
                            .or_default() += element.tokens;
                    }
                }
            }
        }
    }
    cost
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p() -> SourceId {
        SourceId::Plugin("p".into())
    }

    fn key(name: &str) -> ElementKey {
        ElementKey {
            kind: ElementKind::SkillLine,
            name: name.into(),
        }
    }

    fn set(name: &str, tokens: u64) -> Event {
        Event::ElementSet {
            source: p(),
            key: key(name),
            tokens,
        }
    }

    fn hook(tokens: u64) -> Event {
        Event::ElementAdded {
            source: p(),
            kind: ElementKind::HookText,
            item: None,
            tokens,
        }
    }

    fn cost(events: Vec<Event>) -> SessionCost {
        session_cost(&Session {
            id: "s".into(),
            cwd: "/w".into(),
            started_at_unix: 0,
            partial: false,
            events,
        })
    }

    #[test]
    fn element_counts_for_each_later_request() {
        let c = cost(vec![
            set("a", 100),
            Event::Request,
            Event::Request,
            Event::Request,
        ]);
        assert_eq!(c.by_source[&p()].permanent, 300);
    }

    #[test]
    fn element_after_requests_counts_only_later_ones() {
        let c = cost(vec![
            Event::Request,
            Event::Request,
            set("a", 100),
            Event::Request,
        ]);
        assert_eq!(c.requests, 3);
        assert_eq!(c.by_source[&p()].permanent, 100);
    }

    #[test]
    fn same_key_replaces() {
        let c = cost(vec![
            set("a", 100),
            Event::Request,
            set("a", 40),
            Event::Request,
        ]);
        assert_eq!(c.by_source[&p()].permanent, 140);
    }

    #[test]
    fn removed_stops_counting() {
        let c = cost(vec![
            set("a", 100),
            Event::Request,
            Event::ElementRemoved { key: key("a") },
            Event::Request,
        ]);
        assert_eq!(c.by_source[&p()].permanent, 100);
    }

    #[test]
    fn hook_text_accumulates_until_compaction() {
        let c = cost(vec![
            hook(10),
            Event::Request,
            hook(10),
            Event::Request,
            Event::Compaction,
            Event::Request,
        ]);
        let s = &c.by_source[&p()];
        assert_eq!(s.permanent, 30);
        assert_eq!(s.hook_injections, 2);
        assert_eq!(s.by_component[&Component::Hooks], 30);
    }

    #[test]
    fn hook_runs_counted_without_any_text() {
        let c = cost(vec![
            Event::HookRan { source: p() },
            Event::HookRan { source: p() },
        ]);
        assert_eq!(c.by_source[&p()].hook_runs, 2);
        assert_eq!(c.by_source[&p()].permanent, 0);
    }

    #[test]
    fn keyed_elements_survive_compaction() {
        let c = cost(vec![set("a", 100), Event::Compaction, Event::Request]);
        assert_eq!(c.by_source[&p()].permanent, 100);
    }

    #[test]
    fn on_use_is_separate() {
        let c = cost(vec![
            Event::ElementAdded {
                source: p(),
                kind: ElementKind::SkillBody,
                item: Some("s".into()),
                tokens: 500,
            },
            Event::Request,
        ]);
        let s = &c.by_source[&p()];
        assert_eq!(s.on_use, 500);
        assert_eq!(s.permanent, 0);
        assert_eq!(s.hook_injections, 0);
    }

    #[test]
    fn uses_counted_per_item() {
        let u = || Event::Use {
            source: p(),
            component: Component::Skills,
            item: "s".into(),
        };
        let c = cost(vec![u(), u()]);
        let s = &c.by_source[&p()];
        assert_eq!(s.uses, 2);
        assert_eq!(s.items[&(Component::Skills, "s".to_string())].uses, 2);
    }

    #[test]
    fn named_element_cost_lands_on_its_item() {
        let c = cost(vec![set("a", 100), Event::Request, Event::Request]);
        let s = &c.by_source[&p()];
        assert_eq!(
            s.items[&(Component::Skills, "a".to_string())].permanent,
            200
        );
        assert_eq!(s.by_component[&Component::Skills], 200);
    }

    #[test]
    fn no_requests_means_zero_cost() {
        let c = cost(vec![set("a", 100)]);
        assert_eq!(c.requests, 0);
        assert_eq!(c.by_source.get(&p()).map(|s| s.permanent).unwrap_or(0), 0);
    }
}
