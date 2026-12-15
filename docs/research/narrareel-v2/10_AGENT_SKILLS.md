# 10 · Agent compatibility and workflow

Use **Skill + CLI** first, add a thin MCP adapter to the same service for discovery and scoped execution. No autonomous planning loop inside NarraReel. This is a documentation compatibility review on 2026-12-15. The proposed tools are not installed or integration-tested.

|Local client|Verified MCP|Skill discovery|Deployment caveat|
|---|---|---|---|
|[Claude Code](https://code.claude.com/docs/en/mcp)|Local stdio, remote HTTP, legacy SSE in docs. Prefer stdio.|[Project .claude/skills or user ~/.claude/skills](https://code.claude.com/docs/en/skills)|Review .mcp.json scope. On Windows avoid shell-dependent npx shims for stdio. Use the installed executable.|
|[Codex CLI](https://developers.openai.com/codex/mcp/)|STDIO and Streamable HTTP. Supports codex mcp add and MCP configuration.|[.agents/skills under working directory through repository root or ~/.agents/skills](https://developers.openai.com/codex/skills/)|Check sandbox permission for the chosen output directory. A remote executor cannot assume laptop file access.|
|[Antigravity CLI](https://antigravity.google/docs/mcp/)|Local stdio, remote Streamable HTTP, agy mcp or mcp_config.json.|[.agents/skills, ~/.gemini/config/skills or ~/.agents/skills](https://antigravity.google/docs/skills/). Legacy .agent/skills accepted.|Use CLI instructions for CLI. Verify IDE configuration separately. Local-only skills and GPU access do not follow remote conversations.|

All three local coding environments can invoke an installed CLI subject to terminal and workspace permissions. npm, uv, Python and TS are host dependencies, not an agent transport. REST/OpenAPI requires a client or wrapper, with no assumed native OpenAPI import. Never assume a cloud run can reach loopback on this laptop.

After a verified executable ships, register **one** appropriate bridge per client. Examples use PATH for readability. Prefer an absolute installed executable in the actual configuration. Confirm server trust and tool list in that client.

~~~text
claude mcp add --transport stdio narrareel -- narrareel mcp
codex mcp add narrareel -- narrareel mcp
agy mcp add narrareel -- narrareel mcp
~~~

## Package once

Source `skills/narrareel/SKILL.md` plus `references/cli.md`, `references/video.md`, `references/errors.md` and `examples/reel.json`. Use [Agent Skills frontmatter](https://agentskills.io/specification) and relative links. Install reviewed copies to the appropriate folders. [Vercel skills](https://github.com/vercel-labs/skills) supports `npx skills add owner/repo --skill narrareel` in compatible clients after publication. Verify the installed paths and pin installer and source. It is an optional third-party tool. Codex also documents its skill installer. No helper script needed initially.

Suggested future frontmatter and short body, not an active Skill.

~~~markdown
---
name: narrareel
description: Generate or reuse authorized local narration and timed captions for demos, Reels and video edits using NarraReel.
---
Check nr_status or narrareel doctor --json. Verify installed version before selecting syntax.
List authorized profiles. Use the requested alias or one explicitly configured default.
If missing, report the human enrollment step. Never attest consent or install weights silently.
Write short conversational thoughts. Preserve terms, accent and code-switching.
Choose conversation unless asked otherwise. Avoid hype, invented stage directions and exaggerated punctuation.
Estimate duration. Check for an authorized matching artifact before submitting one job.
Use one request ID and poll it. Retry only documented transient failures with the same ID.
Read duration, word sources, warnings and paths. Flag timing estimates and target misses.
Reuse approved WAV for changes to visuals. Render against its sample timeline.
Return only intended deliverables. Keep private recordings and settings out of logs.
~~~

## Choice by circumstance

CLI alone works in CI and scripts but needs command knowledge. MCP alone offers schemas and narrower permissions but lacks editorial guidance. Skill plus CLI is portable and easy to inspect. Skill plus MCP improves discovery and avoids shell quoting. Hybrid supports both, provided one job is submitted through one route only. Never submit through CLI just because an MCP wait timed out.

Smoke scenario for each client with synthetic fixtures only. Ask for a 45 s project demo. Require one status query, appropriate alias selection, no install, one successful job, word JSON consumed, final duration checked and no second inference when only caption color changes. Exercise denied profile, offline mode, expired ID, cancellation, path spaces and absent MCP fallback. Record actual client release, transport, permission prompts and transcripts with secrets removed. See [contracts](08_MCP_INTEGRATION.md) and [video recipe](11_VIDEO_INTEGRATION.md).
