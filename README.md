# ardoise

What each Claude Code plugin costs you in context, and how often you actually use it.

Every plugin adds text to the model's context: its skill list, its MCP tool
definitions and instructions, the text its hooks inject. That text is read again
on every turn, whether the plugin is used or not. `claude plugin details` gives a
static estimate that leaves out hooks and MCP servers. `ardoise` reads the
session history already on your machine and reports, per plugin, what it cost
over your real sessions and how many times it was used.

Read-only and offline: nothing under `~/.claude` is modified, nothing is sent
anywhere.

## Install

```
cargo install --path .
```

## Use

```
ardoise                  # one row per source, last 30 days
ardoise superpowers      # detail of one source
ardoise --since 7d       # 7d, 30d, 90d, any <n>d, or all
ardoise --project ~/code/my-project
ardoise --json
ardoise --include-builtin
```

## Columns

- **Footprint**: tokens the source keeps in context, re-read on each request,
  averaged over the sessions where it was present.
- **Permanent**: tokens × requests for that always-present text, summed over the
  period. Rows are sorted on this.
- **On use**: the same sum for content loaded because you used the source (a
  skill's body, MCP tool results). Never added to Permanent.
- **Uses**: skill invocations, MCP tool calls and agent launches.
- **Verdict**: `used`, `rarely used` (less than one use per ten sessions),
  `never used`, or `always on` for a source that works through hooks, whose use
  cannot be measured.

`ardoise <source>` adds the split between hooks, skills, MCP and agents, and the
list of skills and tools with the never-used ones first.

## Limits

- Token counts are estimates (characters ÷ 4), marked `≈`.
- Only the main conversation of each session is counted, not sub-agents.
- A skill typed as a slash command counts as a use, but the text it loads is not
  added to On use.
- A screenshot or other image returned by a tool is counted as a flat ≈ 1 500
  tokens.
- The transcript format is undocumented and may change; see
  `docs/transcript-format.md` for what was observed. Unknown or unreadable lines
  are skipped and reported.
- `(not installed locally)` means the plugin appears in your history but not in
  your local plugin folders. It may have been uninstalled, or be provided by
  your account.
