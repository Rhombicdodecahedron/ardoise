---
name: ardoise
description: Show what each Claude Code plugin costs in context and how often it is used.
argument-hint: "[source] [--since 7d|30d|90d|all] [--project PATH]"
disable-model-invocation: true
allowed-tools: Bash(ardoise:*)
---

Run this command with the Bash tool, exactly as written, once:

```
ardoise $ARGUMENTS
```

Then:

1. Print the command's output unchanged inside a code block. Do not reformat,
   round, translate or re-sort it.
2. Below it, in at most three short lines, name the sources whose verdict is
   `never used` or `rarely used`, largest `Permanent` first. Say what each one
   is (plugin or MCP server). Do not disable, uninstall or edit anything.
3. If no source has one of those verdicts, say so in one line.

If the command is not found, do not try anything else. Tell the user the plugin
only adds this command and the program is installed separately with:

```
cargo install --git https://github.com/Rhombicdodecahedron/ardoise
```
