# Seaglass (Gemini CLI)

The project's instructions are shared by every coding agent and live in [`AGENTS.md`](AGENTS.md), imported here. This file only keeps what is specific to Gemini CLI: a rule that applies to any agent goes into `AGENTS.md`, not here.

@AGENTS.md

## Gemini CLI specifics

- **GitHub token** (see `docs/maintainer.md`): the user environment variable `GITHUB_GEMINI_TOKEN`, passed per command: `$env:GH_TOKEN = [Environment]::GetEnvironmentVariable('GITHUB_GEMINI_TOKEN','User'); gh …`.
- **Signature** on GitHub (see `docs/maintainer.md`): `— Bebanana's Gemini companion`.
- **Co-Authored-By** on commits: the Gemini model actually in use, e.g. `Co-Authored-By: Gemini <noreply@google.com>`.
- `.claude/` (subagents, launch configurations) belongs to Claude Code: do not rely on it or edit it for Gemini's needs.

## Maintainer setup

Imported here so that Gemini CLI always has it:

@docs/maintainer.md
