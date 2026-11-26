# Security policy

`ardoise` reads private data: your Claude Code session history. It is designed
to read it only, on your machine, and to send nothing anywhere. A way to make it
write under `~/.claude`, reach the network, or print transcript content it should
not is a security problem.

## Reporting a vulnerability

Please do not report security problems in public issues, pull requests or
discussions.

Report them privately through GitHub:
[Report a vulnerability](https://github.com/Rhombicdodecahedron/ardoise/security/advisories/new)
(repository **Security** tab → **Report a vulnerability**). Only the maintainer
can see the report.

Include what you can of:

- the version (`ardoise --version`) and platform;
- steps to reproduce, or a proof of concept, with no real transcript content;
- the impact you expect, and any fix you suggest.

## Supported versions

Security fixes go into the latest version on `main`. Please check that the
problem still occurs there before reporting.
