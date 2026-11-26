<p align="center">
  <img src="https://raw.githubusercontent.com/Rhombicdodecahedron/ardoise/main/assets/banner.png" alt="ardoise: what each Claude Code plugin costs you in context, and how often you use it" width="100%">
</p>

<p align="center">
  <img src="https://raw.githubusercontent.com/Rhombicdodecahedron/ardoise/main/icon.svg" width="28" alt="" align="absmiddle">&nbsp;
  <b>ardoise</b> for <a href="https://claude.com/claude-code">Claude Code</a>
  &nbsp;·&nbsp; <a href="#install">Install</a>
  &nbsp;·&nbsp; <a href="#use-it">Use it</a>
  &nbsp;·&nbsp; <a href="#how-it-counts">How it counts</a>
  &nbsp;·&nbsp; <a href="#limits">Limits</a>
</p>

Every plugin adds text to the model's context: its skill list, its MCP tool
definitions, the text its hooks inject. That text is read again on every
request, whether you use the plugin or not. `ardoise` reads the session history
already on your machine and prints, for each plugin and MCP server, what it cost
over your real sessions and how many times you used it.

It only reads, and it works offline: nothing under `~/.claude` is modified and
nothing is sent anywhere.

---

## What you get

```text
$ ardoise
Period: last 30 days · 142 sessions · 3 910 requests
Main conversation only. Token counts are estimates (≈).

Source          Footprint  Permanent     On use  Uses     Verdict
memory-kit        ≈ 5 478    ≈ 6.1 M  ≈ 472.3 k    26        used
terse-mode        ≈ 1 250    ≈ 1.9 M          0     —   always on
workflow-pack     ≈ 1 576    ≈ 1.7 M    ≈ 5.5 M    14        used
docs (MCP)        ≈ 1 000    ≈ 1.1 M          0     0  never used
design (MCP)      ≈ 1 550   ≈ 88.3 k          0     0  never used
```

The names above are made up; the shape is what you will see.

| Column | Meaning |
| --- | --- |
| Footprint | Tokens the source keeps in context, re-read on each request, averaged over the sessions where it was present |
| Permanent | Tokens × requests for that always-present text, summed over the period. Rows are sorted on this |
| On use | The same sum for content loaded because you used the source: a skill's body, MCP tool results. Never added to Permanent |
| Uses | Skill invocations, MCP tool calls and agent launches |
| Verdict | `used`, `rarely used` (less than one use per ten sessions), `never used`, or `always on` |

`always on` is for a source that works through hooks. Its use cannot be
measured, so it is never called unused.

## Install

**Claude Code**, as two separate prompts:

```
/plugin marketplace add Rhombicdodecahedron/ardoise
```

```
/plugin install ardoise@ardoise
```

On Claude Code 2.1.275 or later, one prompt is enough:

```
/plugin install ardoise --marketplace Rhombicdodecahedron/ardoise
```

That is all: the plugin ships the program, built for Linux and macOS (x86-64
and ARM) by this repository's CI from the same commit. Nothing is downloaded
when it runs.

The plugin is one command and nothing else: no hooks, no MCP server, and its
description stays out of the context until you type it. Its own line in
`ardoise` should read close to zero.

To remove it: `/plugin remove ardoise`.

**In a terminal**, outside Claude Code, or on another platform, with a
[Rust toolchain](https://rustup.rs):

```
cargo install --git https://github.com/Rhombicdodecahedron/ardoise
```

Check that `ardoise --version` answers; if not, add `~/.cargo/bin` to your
`PATH`.

## Use it

Inside Claude Code:

```
/ardoise
/ardoise superpowers --since 7d
```

If another plugin also has an `ardoise` command, the full name is
`/ardoise:ardoise`.

Or straight from a terminal, without the plugin:

```
ardoise                              one row per source, last 30 days
ardoise <source>                     detail of one source
ardoise --since 7d                   7d, 30d, 90d, any <n>d, or all
ardoise --project ~/code/my-project  only sessions started there
ardoise --json                       the same facts, raw numbers
ardoise --include-builtin            also show what Claude Code itself adds
```

The detail view splits a source between hooks, skills, MCP and agents, and lists
its skills and tools with the never-used ones first:

```text
$ ardoise workflow-pack
…
By component:
  hooks   ≈ 937.2 k  54%
  skills  ≈ 796.4 k  46%

Items:
  Name                         Component  Permanent  Uses
  workflow-pack:diagnose          skills  ≈ 114.4 k     0
  workflow-pack:write-plan        skills   ≈ 28.6 k     6
```

## How it counts

Claude Code's own `claude plugin details` gives a static projection per plugin.
It labels hooks as having no model context cost and does not count MCP tool
schemas. `ardoise` works from what happened instead:

1. It replays each session from its transcript. A piece of context (a skill
   line, a tool definition, MCP instructions, a text injected by a hook) starts
   counting when it appears.
2. Each model request made after that point charges the piece once, at its
   estimated size. A newer version of the same piece replaces the old one; a
   removed piece stops counting; hook text stops at the next compaction.
3. Each piece is attributed to its source: by the `plugin:` prefix of a skill,
   the `mcp__plugin_<name>_…` prefix of a tool, or, for hook text, the hook that
   produced it.
4. Uses are read from the same transcripts: skill invocations, MCP tool calls,
   agent launches, and skills typed as slash commands.

## Limits

- Token counts are estimates (characters ÷ 4), always marked `≈`.
- Only the main conversation of each session is counted, not sub-agents. A
  plugin used only by sub-agents can show `never used`.
- An image returned by a tool is counted as a flat ≈ 1 500 tokens.
- The transcript format is undocumented and may change. What was observed is in
  [docs/transcript-format.md](docs/transcript-format.md). Unknown or unreadable
  lines are skipped and reported in the header.
- `(not installed locally)` means the plugin appears in your history but not in
  your local plugin folders. It may have been uninstalled, or be provided by
  your account.
- Linux and macOS. Windows is untested.

## Build from source

```
cargo build --release
cargo test
```

```text
src/domain/      ledger maths: events in, rows out, no I/O
src/ports.rs     the three traits the domain is fed and read through
src/adapters/    transcript reader, plugin catalogue, table and JSON output
skills/ardoise/  the slash command of the Claude Code plugin
bin/             launcher and the binaries the plugin ships (built by CI)
```

[PRODUCT.md](PRODUCT.md) and [DESIGN.md](DESIGN.md) hold the constraints the
tool keeps; [CONTRIBUTING.md](CONTRIBUTING.md) the rules for changes.

## Licence

[MIT](https://github.com/Rhombicdodecahedron/ardoise/blob/main/LICENSE). Not
affiliated with Anthropic.
