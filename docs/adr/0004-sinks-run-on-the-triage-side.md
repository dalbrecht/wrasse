# ADR 0004: Run issue sinks in the CLI, not in the server

- **Status:** Accepted
- **Date:** 2026-12-08
- **Related:** `docs/specs/2026-12-08-wrasse-design.md` (Triage)
- **Supersedes:** —
- **Extends:** —

## Context

Trackers differ in where they live. Montipora runs on a private tailnet that a Cloudflare
Worker cannot reach; GitHub is public. Holding tracker credentials in the server would also
widen what a compromised Worker can do.

## Decision

`IssueSink` lives in `wrasse-cli`. Filing runs on the operator's machine (or an agent session
there): it reads the report and its attachments through the admin API, writes the issue and
attachments to the sink, then marks the reports `filed` on the server. Sink credentials are
named by environment variable in `wrasse-cli.toml` and never reach the server. Built-in sinks:
Montipora, GitHub Issues, generic webhook.

## Consequences

- Filing needs a machine that can reach both the server and the tracker; there is no
  server-side auto-filing.
- The MCP server exposes reads and status changes only; an agent files through the CLI or the
  tracker's own tools.
- A new tracker is a new `IssueSink` implementation, with no server change.
