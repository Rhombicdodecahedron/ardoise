/// What a piece of context is attributed to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SourceId {
    /// A plugin, by short name (the part before `@marketplace`).
    Plugin(String),
    /// An MCP server or connector that does not come from a plugin.
    McpServer(String),
    PersonalSkills,
    PersonalAgents,
    PersonalHooks,
    /// Hook text that could not be tied to a plugin or a personal hook.
    UnattributedHooks,
    BuiltIn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Component {
    Hooks,
    Skills,
    Mcp,
    Agents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ElementKind {
    SkillLine,
    McpToolName,
    McpToolDefinition,
    McpInstructions,
    AgentLine,
    HookText,
    SkillBody,
    McpToolResult,
}

impl ElementKind {
    pub fn component(self) -> Component {
        match self {
            ElementKind::SkillLine | ElementKind::SkillBody => Component::Skills,
            ElementKind::McpToolName
            | ElementKind::McpToolDefinition
            | ElementKind::McpInstructions
            | ElementKind::McpToolResult => Component::Mcp,
            ElementKind::AgentLine => Component::Agents,
            ElementKind::HookText => Component::Hooks,
        }
    }

    /// Content loaded because the source was used, as opposed to always present.
    pub fn on_use(self) -> bool {
        matches!(self, ElementKind::SkillBody | ElementKind::McpToolResult)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementKey {
    pub kind: ElementKind,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Keyed element: replaces any live element with the same key.
    ElementSet {
        source: SourceId,
        key: ElementKey,
        tokens: u64,
    },
    /// Unkeyed element (hook text, skill body, tool result): accumulates.
    ElementAdded {
        source: SourceId,
        kind: ElementKind,
        item: Option<String>,
        tokens: u64,
    },
    ElementRemoved {
        key: ElementKey,
    },
    /// A hook of the source ran, whether or not it injected text.
    HookRan {
        source: SourceId,
    },
    /// One model response, already de-duplicated.
    Request,
    /// A skill, tool or agent of the source was invoked.
    Use {
        source: SourceId,
        component: Component,
        item: String,
    },
    Compaction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: String,
    pub cwd: String,
    pub started_at_unix: i64,
    pub partial: bool,
    pub events: Vec<Event>,
}
