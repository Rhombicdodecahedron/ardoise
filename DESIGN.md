---
name: ardoise
description: The tab each plugin runs up.
colors:
  slate: "#0b0e11"
  slate-raised: "#12161b"
  hairline: "#232a31"
  chalk: "#f4f1e8"
  chalk-muted: "#a6adb4"
  chalk-faint: "#6b737b"
  chalk-yellow: "#ffd98a"
  chalk-mint: "#8fe3cf"
  chalk-coral: "#ff8b7b"
typography:
  display: "Inter, 800"
  body: "Inter, 400"
  mono: "JetBrains Mono, or the system monospace"
---

# Design System: ardoise

## Overview

**Creative North Star: "The Chalkboard Tab"**

A slate behind a bar: one line per customer, what they owe, written small and
straight. The output is a bill. It is read in a few seconds, in a terminal,
often pasted into an issue or a chat. Everything serves that one reading.

The product has two surfaces. The terminal output is the product itself and
follows the rules below strictly. The repository assets (banner, icon) carry the
brand and may use colour.

### Named Rules

**The ≈ Rule.** A number that is estimated carries `≈`, everywhere: table, detail
view, README examples, banner. Counts of things that were really counted
(sessions, requests, uses) carry none.

**The No-Accusation Rule.** A verdict is a claim about someone's work. `never
used` is printed only when use was measurable and measured at zero. When it is
not measurable, the verdict says what is known: `always on`.

**The One-Screen Rule.** The default report fits one terminal screen for a
typical setup: a three-line header, one row per source, nothing else. Detail
lives behind `ardoise <source>`.

## Terminal output

- Plain text. No colour, no bold, no box-drawing, no emoji: the output must
  survive a pipe, a log file and a paste unchanged.
- The header states the conditions first: period, sessions, requests, then what
  is and is not counted. Optional notes follow, one sentence each, only when
  they apply.
- Tables: first column left-aligned, every other column right-aligned, two
  spaces between columns, no trailing spaces. Widths are counted in characters,
  not bytes.
- Rows are sorted by `Permanent`, largest first. In the detail view, items that
  were never used come first.
- Numbers: below 10 000, digits grouped with a space (`≈ 4 200`); then one
  decimal with a unit (`≈ 16.4 k`, `≈ 1.9 M`). Zero is `0`, without `≈`.
- A value that cannot be known is `—`, never `0`.
- Vocabulary is fixed. Columns: `Source`, `Footprint`, `Permanent`, `On use`,
  `Uses`, `Verdict`. Verdicts: `used`, `rarely used`, `never used`, `always on`.
  Components: `hooks`, `skills`, `MCP`, `agents`. Do not add synonyms.
- Source names are what the user types back: `ardoise <source>` accepts the
  first column as printed, ignoring case.
- Errors go to stderr, start with what is wrong, and say what would work
  (`Unknown source "x". Known sources: …`).
- `--json` carries the same facts with raw numbers and snake_case keys. It never
  contains formatted strings such as `≈ 4 200`.

## Colours

Used in repository assets only.

- **Slate** `#0b0e11` is the ground; **Slate Raised** `#12161b` for panels, with
  a **Hairline** `#232a31` edge.
- **Chalk** `#f4f1e8` for text, **Chalk Muted** and **Chalk Faint** for secondary
  text.
- Three chalk colours carry meaning and nothing else: **Chalk Mint** for `used`,
  **Chalk Yellow** for `always on`, **Chalk Coral** for `never used`.
- The wordmark is the one gradient: Chalk Yellow to Chalk Mint.

## Typography

- Display and body: Inter. Terminal samples: a monospace face.
- Sentence case everywhere. One eyebrow label in spaced capitals on the banner.

## Do's and Don'ts

### Do:

- **Do** put `≈` on every estimated number, in code and in documentation.
- **Do** state the conditions with any number shown in the README: period,
  number of sessions, Claude Code versions.
- **Do** keep the default report to one screen. New facts go in the detail view
  or in `--json` first.
- **Do** keep messages to one sentence that says what happened and what to do.
- **Do** add a test for any output change: the header lines and number formats
  are pinned by tests.

### Don't:

- **Don't** colour or decorate terminal output.
- **Don't** claim savings. The tool measures; the user decides.
- **Don't** print a verdict the data cannot support, or soften one it can.
- **Don't** rename a column, a verdict or a JSON key without a major version.
- **Don't** convert tokens to money: prices change and depend on the plan.
- **Don't** use emoji in output, documentation or assets.
