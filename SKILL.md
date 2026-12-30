---
name: thinkxray
description: Zero-config local coding-agent dashboard (thinkxray ui), context/MCP bloat doctor (thinkxray doctor / mcp-audit), token/cache-collapse auditor, Stop hook installer, and reasoning trace X-Ray (~/.claude, ~/.codex, ~/.gemini, ~/.opencode, ~/.cursor, ~/.alma). Audits pre-session context budgets, MCP schema bloat, API spend, prefix-cache collapses, blind duplicate file reads, Overthinking Tax %, oscillation loops, and tool-output grounding mismatches with zero LLM calls.
---
# thinkxray — Local Coding-Agent Dashboard, Context Doctor & Loop X-Ray

Use `thinkxray` to audit local coding-agent sessions, pre-session context budgets (`CLAUDE.md` + MCP schemas), and reasoning traces strictly offline (zero LLM calls, zero network uploads, zero telemetry).

## CLI Quick Commands

```bash
# 1. Audit pre-session context budget, MCP tool-schema bloat & Claude 30-day session reaper
thinkxray doctor
thinkxray mcp-audit                # probes enabled local stdio MCP servers (tools/list)
thinkxray doctor --fix --write     # non-destructively merges "cleanupPeriodDays": 3650

# 2. Launch local 127.0.0.1 dashboard pre-loaded with ~/.claude, ~/.codex, ~/.gemini, ~/.opencode, ~/.cursor, ~/.alma
thinkxray ui
thinkxray scan --fail-on-waste     # exits 2 if loops, duplicate reads, or prefix-cache drops found

# 3. Wire Stop hook in 1 command (preserves existing hooks/settings)
thinkxray hook install --target claude --fail-on-waste
thinkxray hook --transcript ~/.claude/projects/app/session.jsonl --format json --fail-on-waste

# 4. Single-trace analysis, diff & CI gates
pbpaste | thinkxray
thinkxray analyze fixtures/deepseek_loop.txt --format json --share-url
thinkxray timeline fixtures/deepseek_loop.txt --out timeline.svg
thinkxray diff fixtures/deepseek_loop.txt fixtures/deepseek_clean.txt --fail-on-regression 5
thinkxray check fixtures/claude_agent_grounding.jsonl --fail-on-loop --max-overthinking 35 --require-grounded
```

## MCP 2.x Server Mode

Run `thinkxray mcp` as an offline stdio MCP server supporting MCP `2025-11-25` and `2024-11-05` over both newline-delimited and `Content-Length:` JSON-RPC 2.0 framing, exposing 7 deterministic tools:
- `scan_local_sessions` — Auto-discovers `~/.claude`, `~/.codex`, `~/.gemini`, `~/.local/share/opencode`, `~/.cursor`, and `~/.alma` / `~/.herdr` logs (or custom `dir`) to report token burn, estimated USD cost, prefix-cache collapses (`CACHE-DROP`), blind duplicate file reads (`DUP-READ`), loops, and grounding mismatches.
- `audit_context_budget` — Audits `CLAUDE.md`/`AGENTS.md`/`SKILL.md`/`.cursor/rules/*.mdc`, MCP configs (`.mcp.json`, `~/.claude.json`, `~/.cursor/mcp.json`, `~/.codex/config.toml`, `~/.gemini/settings.json`, `~/.config/opencode/opencode.json`, `~/.alma/mcp.json`, `~/.herdr/mcp.json`), `cleanupPeriodDays` (`CLEANUP-RISK`), dynamic cache-buster env/headers (`CACHE-RISK`), and optional `probe_mcp` (`MCP-BLOAT`).
- `inspect_session` — Audits a single `.jsonl` or `.json` session transcript file for cost, duplicate reads, cache drops, loops, and remediation recommendations.
- `analyze_reasoning_trace` — Phase segmentation, Overthinking Tax %, 5-gram oscillation loops, truncation & grounding diagnostics.
- `diff_reasoning_traces` — Before/after token, Overthinking Tax, backtrack, loop, and grounding regression comparison.
- `verify_tool_grounding` — Cross-checks concrete tokens (exit codes, failure counts, row counts, file paths) in `tool_result` blocks against reasoning and final answer claims.
- `render_timeline_svg` — Self-contained SVG Reasoning Phase Strip and Loop Heatmap.

## Diagnostic Workflow

1. Run `thinkxray doctor` / `thinkxray mcp-audit` (or `audit_context_budget`) before starting heavy agent sessions to catch `INSTRUCTION-BLOAT`, `MCP-BLOAT`, `CACHE-RISK`, and `CLEANUP-RISK`.
2. Run `thinkxray ui` or `scan_local_sessions` to surface the highest-cost sessions, prefix-cache collapses (`CACHE-DROP`), and blind duplicate file reads (`DUP-READ`).
3. Fix **Blind / Duplicate File Reads** (`DUP-READ`): pin concise module summaries in `CLAUDE.md` / `AGENTS.md` (keeping single files `<= 2,500` tokens) or read targeted line ranges once.
4. Fix **Prefix-Cache Collapse** (`CACHE-DROP` / `CACHE-RISK`): remove dynamic timestamp/nonce env vars from MCP configs and keep system prompts, `CLAUDE.md`, and MCP schemas immutable mid-session.
5. Run `thinkxray hook install` to catch waste at the end of every agent turn automatically.
