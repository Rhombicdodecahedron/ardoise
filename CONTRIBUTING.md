# Contributing to ardoise

These rules apply to everyone, and to any coding agent working on their behalf.
Read [PRODUCT.md](PRODUCT.md) and [DESIGN.md](DESIGN.md) first: the hard
constraints there are not up for negotiation in a pull request.

## Issues

- One problem or request per issue. Use the issue forms.
- Bugs: the command you ran, what it printed, and what you expected. Include the
  header lines of the output: they give the period and the Claude Code versions.
- Wrong numbers or a wrong attribution: say which source, and which plugin or
  MCP server you believe it should be. Never paste transcript content; describe
  the entry shape instead (field names, not values).
- Features: state the problem and how you would know it is solved.

## Pull requests

- One problem per PR. If it resolves an issue, link it with `Closes #123`.
- Write a test that fails before the fix. Fixtures are built by hand in the
  tests; no real transcript content goes into the repository.
- Fix the cause, and check whether the same cause breaks anything nearby.
- Keep the diff focused. Unrelated refactors go in their own PR.
- Title: [Conventional Commits](https://www.conventionalcommits.org/), e.g.
  `fix(transcripts): count a resumed session once`.
- **How it was verified** is required: the commands you ran and their results.
  A change to what is printed needs the output before and after.
- A change to how transcripts are read updates `docs/transcript-format.md` and
  names the Claude Code version it was observed on.
- If a change needs a product decision you cannot make, ask in the issue and
  stop rather than guessing.

## Layout

```text
src/domain/      ledger maths: events in, rows out, no I/O
src/ports.rs     the three traits the domain is fed and read through
src/adapters/    transcript reader, plugin catalogue, table and JSON output
src/cli.rs       command-line options
skills/ardoise/  the slash command of the Claude Code plugin
```

## Checks

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
