# Claude Code transcript format, as observed

Undocumented format, read from real session files written by Claude Code
2.1.329 to 2.1.332. Field names only; no real content is reproduced here.
Everything below can change without notice.

## Files

- `~/.claude/projects/<encoded-project-path>/<sessionId>.jsonl`: one main
  conversation per file. The file name is the session id. No session was seen
  spanning two files and no entry `uuid` was seen twice, so resuming did not
  duplicate entries in the sample.
- `~/.claude/projects/<project>/<sessionId>/subagents/agent-<id>.jsonl`:
  sub-agent conversations. Not read by ardoise.

## Common fields

`type`, `uuid`, `sessionId`, `timestamp` (RFC 3339, UTC, `Z` suffix),
`version`, `cwd`, `isSidechain`. Some bookkeeping entries carry only `type`
and `sessionId`.

## Attachments (`type: "attachment"`, payload under `attachment`)

| `attachment.type` | Fields used |
|---|---|
| `skill_listing` | `content` (text), `names[]`, `isInitial`. One item per skill, starting with `- <name>: `; a description may continue on following lines. |
| `deferred_tools_record` | `entries[]`: `name`, `description`, `input_schema`, `defer_loading` |
| `deferred_tools_delta` | `addedNames[]`, `removedNames[]`, `surfacedDefinitions[]`: `name`, `definition` (`name`, `description`, `input_schema`) |
| `mcp_instructions_delta` | `addedNames[]`, `addedBlocks[]` (same order), `removedNames[]` |
| `agent_listing_delta` | `addedTypes[]`, `addedLines[]` (same order), `builtInTypes[]`, `removedTypes[]` |
| `hook_success` | `hookEvent`, `hookName`, `command`, `stdout`, `content`, `toolUseID` |
| `hook_additional_context` | `hookEvent`, `content[]` (one string per injected text), `hookKinds[]` |
| `async_hook_response` | `command`, `pluginId` (not used) |

## Hook text

- One `hook_success` per hook run. `command` holds the hook's `statusMessage`
  when it declares one, otherwise the command line, either expanded or still
  containing `${CLAUDE_PLUGIN_ROOT}`.
- `stdout` is the raw output. When it is JSON, the injected text is
  `hookSpecificOutput.additionalContext`. When it is plain text, `content`
  repeats it.
- `hook_additional_context` then carries the texts actually given to the model
  for that event, with no command. Its strings equal the texts found in the
  `hook_success` entries of the same event (41 of 42 SessionStart strings and
  all PreToolUse strings matched exactly).
- UserPromptSubmit injections appear only as `hook_additional_context`, with no
  `hook_success` at all.
- Plugins declare hooks in `hooks/hooks.json` or under `hooks` in
  `.claude-plugin/plugin.json`.

## Model responses (`type: "assistant"`)

`message.id` identifies one API response; the same id is written on several
lines (one per content block). `message.content[]` holds `tool_use` blocks
(`id`, `name`, `input`): `Skill` → `input.skill`, `Agent` →
`input.subagent_type`, MCP tools → `name` starting with `mcp__`
(`mcp__plugin_<plugin>_<server>__<tool>` for plugin servers).

## User-side entries (`type: "user"`)

- Tool results: `message.content[]` blocks of type `tool_result` with
  `tool_use_id` and `content` (string or list of blocks).
- Skill body: an entry with `isMeta: true` and `sourceToolUseID` equal to the
  `Skill` tool call id; `message.content` holds the skill text.

- Typed slash command: `message.content` is a string containing
  `<command-name>/name</command-name>` (seen for a built-in command only).

## Compaction

`type: "system"`, `subtype: "compact_boundary"`, with `compactMetadata`.
Followed by a `user` entry flagged `isCompactSummary: true`.
