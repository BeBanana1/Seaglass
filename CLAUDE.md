# Seaglass (Claude Code)

The project's instructions are shared by every coding agent and live in [`AGENTS.md`](AGENTS.md), imported here. This file only keeps what is specific to Claude Code: a rule that applies to any agent goes into `AGENTS.md`, not here.

@AGENTS.md

## Claude Code specifics

- **Subagents** (`.claude/agents/`, on Sonnet): `explorer` for a read-only search where only the conclusion matters, `verifier` for fmt, clippy, tests, `pnpm check` / `pnpm test` and the version check with a report limited to errors. Design and edits stay in the main session.
- **GitHub token** (see `docs/maintainer.md`): the user environment variable `GITHUB_CLAUDE_TOKEN`, passed per command: `$env:GH_TOKEN = [Environment]::GetEnvironmentVariable('GITHUB_CLAUDE_TOKEN','User'); gh …`.
- **Signature** on GitHub (see `docs/maintainer.md`): `— Bebanana's Claude companion`.
- `GEMINI.md` belongs to Gemini CLI: do not edit it for Claude's needs.
- **Launch configurations** for the preview pane are in `.claude/launch.json`.

## Maintainer setup

Imported here so that Claude Code always has it (other agents read it as `AGENTS.md` says):

@docs/maintainer.md
