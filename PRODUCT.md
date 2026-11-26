# Product

## Platform

Command-line program for Linux and macOS, written in Rust, plus a Claude Code
plugin that adds one slash command calling it. No service, no account, no
network. Scope: this record covers the `ardoise` binary and the plugin in this
repository.

## Users

- **Primary: Claude Code users with several plugins and MCP servers installed.**
  They added tools over time, their context fills faster than it used to, and
  they cannot tell which plugin is responsible or which ones they still use.
- **Secondary: plugin authors.** They want to know what their plugin really adds
  to a session, hooks included, and whether its skills get invoked.

## Product Purpose

Every plugin adds text to the model's context: its skill list, its MCP tool
definitions and instructions, the text its hooks inject. That text is read again
on every request, used or not. `ardoise` reads the session history already on
the machine and prints, per source, what it cost over the user's real sessions
and how many times it was used. Success means a user can decide what to disable
from one screen of numbers, and trusts those numbers.

## Positioning

"The tab each plugin runs up." Claude Code's own `claude plugin details` gives a
static projection per plugin; it labels hooks as having no model context cost
and does not count MCP tool schemas. `ardoise` measures from real sessions,
includes hook text and MCP, multiplies by the requests actually made, and puts
real usage next to the cost. It does not compress, filter or change anything: it
is a measuring tool, not another token saver.

## Operating Context

- Run by hand in a terminal now and then, or from inside Claude Code with the
  slash command, after installing a plugin or when context feels heavy.
- Input is `~/.claude/projects` (session transcripts) and `~/.claude/plugins`.
  The transcript format is undocumented and changes between Claude Code
  versions; `docs/transcript-format.md` records what was observed.
- Histories can be large (hundreds of megabytes). A 30-day report must feel
  instant.

## Capabilities and Constraints

Hard constraints future work must preserve:

1. Read-only. Nothing under `~/.claude` is ever written, moved or deleted.
2. Offline. No network access, no telemetry, no API key.
3. Every estimated token count is shown with `≈`. An estimate is never presented
   as a measurement.
4. No false accusation. A source whose use cannot be measured (it works through
   hooks) never gets a `never used` verdict.
5. Never crash on input. An unreadable line or an unknown entry type is skipped;
   the session is reported as partially read.
6. The tool measures and reports. It does not disable, uninstall or edit plugins.
7. The plugin itself must cost nothing until invoked: its command is not
   model-invocable, so its description stays out of the context.

Other facts:

- Installing the plugin is the whole installation. It ships binaries for Linux
  and macOS, built by CI from the commit they sit next to, and a launcher that
  picks the right one. Nothing is fetched at run time.
- Ports and adapters: the domain computes a ledger from events and does no I/O.
  Transcript reading, plugin discovery and output are adapters.
- Only the main conversation of a session is counted, not sub-agents.
- Token counts are characters ÷ 4. No tokenizer is bundled.

## Brand Commitments

- Name: ardoise, lower case in running text. French for a slate, and for a tab
  left unpaid at the bar.
- Not affiliated with Anthropic. Claude and Claude Code are trademarks of
  Anthropic, PBC.
- Voice is plain, short and factual. Numbers come with their conditions. No
  savings percentages are claimed: the tool saves nothing by itself.

## Evidence on Hand

- One real run by the author: 422 sessions over 30 days read in 0.24 s on a
  desktop Linux machine, Claude Code 2.1.302 to 2.1.332.
- On that machine, one plugin's start-up hook was 54% of its permanent cost,
  where `claude plugin details` reported no context cost for hooks.
- No benchmarks against other tools, no user counts, no testimonials exist. Do
  not fabricate them.
