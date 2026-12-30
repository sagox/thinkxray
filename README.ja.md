[English](README.md) | [简体中文](README.zh-CN.md) | 日本語 · [![skills.sh](https://img.shields.io/badge/skills.sh-thinkxray-blue)](https://skills.sh/sagox/thinkxray/thinkxray) [![CI](https://github.com/sagox/thinkxray/actions/workflows/ci.yml/badge.svg)](https://github.com/sagox/thinkxray/actions/workflows/ci.yml) [![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-sagox-thinkxray-037013fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-sagox-thinkxray-037013fd) [![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

# thinkxray

**あなたのコーディングエージェントは、肥大化した MCP スキーマ・冗長な `CLAUDE.md`・重複ファイル読み込み・キャッシュ崩壊でトークンを浪費しています。** 1 コマンドでセッション前コンテキスト予算（`thinkxray doctor` / `thinkxray mcp-audit`）を監査し、`127.0.0.1` ローカルダッシュボード（`thinkxray ui`）と `Stop` フックを **Claude Code・Codex CLI・Gemini / Antigravity・OpenCode・Cursor・Alma / Herdr** に導入 — **958 KB・依存クレート 0・100% オフラインの Rust CLI / ローカル UI / MCP 2.x / WASM ツール**。

![thinkxray v0.5.0 — 127.0.0.1 ローカルダッシュボード・セッション詳細インスペクター・Stop Hook](docs/screenshots/hero.gif)

```bash
# 1 コマンドで導入（または: npx skills add sagox/thinkxray）
brew install sagox/tap/thinkxray

# CLAUDE.md/AGENTS.md 肥大化、MCP tools/list スキーマ、キャッシュリスク & 30日自動削除を監査
thinkxray doctor
thinkxray mcp-audit

# ~/.claude, ~/.codex, ~/.gemini, ~/.opencode, ~/.cursor, ~/.alma を自動読込してローカル UI を開く
thinkxray ui

# ~/.claude/settings.json へ Stop Hook を 1 コマンドで安全に追記
thinkxray hook install --target claude --fail-on-waste
```

[ライブ Rust-WASM Playground](https://sagox.github.io/thinkxray/) · [Agent Skill](skills/thinkxray/SKILL.md) · [ベンチマーク](bench/run_bench.sh) · [変更履歴](CHANGELOG.md)

API キー不要、外部 SaaS へのログ送信なし、Python/Node ランタイム不要。**958 KB** 単一バイナリに埋め込まれた `127.0.0.1` **ローカル UI & コンテキストドクター & セッション詳細インスペクター** により、**肥大化 MCP `tools/list` スキーマ（`93k` 文字問題）**・**`CLAUDE.md` 肥大化**・**30 日ログ自動削除（`cleanupPeriodDays`）**・**プロンプトキャッシュ崩壊**（`490k -> 19k`）・**重複ファイル読み込み**・**推論ループ**・**ツール出力矛盾** を数ミリ秒で可視化します。

| `thinkxray` が検知する無駄 | 発生パターン | 対策と効果 |
|---|---|---|
| **`MCP-BLOAT` / `INSTRUCTION-BLOAT`** | 外部 MCP が `>4k–23k` トークンを注入し、長大な `CLAUDE.md` が毎ターン課金 | `thinkxray mcp-audit` が `tools/list` を実測し最大ツールを特定（`--fail-over-tokens`） |
| **`CACHE-RISK` / `CLEANUP-RISK`** | 動的 `$(date)`/`${RANDOM}` 環境変数がキャッシュを破壊；Claude は 30 日でログ削除 | `thinkxray doctor --fix --write` で `"cleanupPeriodDays": 3650` を安全に追記 |
| **`CACHE-DROP(Nx)`** | セッション途中でキャッシュヒットが急落（`490k -> 19k`） | 該当ターンを特定し、システムプロンプト/MCP スキーマ固定を案内 |
| **`DUP-READ(N)`** | 編集せずに同じファイルを 3–5 回再読み込み | `[DUP READ - WASTED]` として強調表示し、Stop Hook で抑止 |
| **`LOOP(Nx)` / `UNGROUNDED(N)`** | 収束後も検証思考を反復、または `exit code 1` なのに「全テスト合格」と報告 | 過剰思考率と決定論的ツール照合でブロック |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/doctor-preview.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/doctor-preview.svg" />
  <img alt="thinkxray doctor — セッション前コンテキスト予算・MCP 肥大化・キャッシュリスク診断カード" src="docs/doctor-preview.svg" width="100%" />
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/scan-preview.svg" />
  <source media="(prefers-color-scheme: light)" srcset="docs/scan-preview.svg" />
  <img alt="thinkxray scan — ローカル Coding-Agent トークン消費・キャッシュ崩壊・ループ診断カード" src="docs/scan-preview.svg" width="100%" />
</picture>

### `127.0.0.1` ローカルダッシュボード & セッション詳細インスペクター（`thinkxray ui`）

![thinkxray 127.0.0.1 ローカルダッシュボードとセッション詳細インスペクター](docs/screenshots/ui-live.png)

---

## インストール

```bash
# Homebrew (macOS & Linux)
brew install sagox/tap/thinkxray

# Linux / macOS 静的バイナリ（SHA-256 検証付き）
curl -fsSL https://raw.githubusercontent.com/sagox/thinkxray/main/install.sh | sh

# Agent Skill（Claude Code / Codex / Cursor / OpenCode / Alma / Antigravity 対応）
npx skills add sagox/thinkxray

# ソースからビルド（外部クレート依存 0）
cargo install --git https://github.com/sagox/thinkxray
```

---

## 主な機能と使い方

### 1. セッション前コンテキスト予算 & MCP 肥大化診断（`thinkxray doctor` / `thinkxray mcp-audit`）

```bash
# リポジトリ＆グローバル設定の CLAUDE.md/AGENTS.md/.mdc・MCP 設定・cleanupPeriodDays を監査
thinkxray doctor

# 有効なローカル stdio MCP へ tools/list プローブを実行（2000ms 上限・外部通信なし）
thinkxray mcp-audit
thinkxray doctor --probe-mcp --fail-over-tokens 12000 --format svg --out doctor-preview.svg

# 非破壊修復（"cleanupPeriodDays": 3650 を既存設定を保ったまま追記）
thinkxray doctor --fix
thinkxray doctor --fix --write
```

### 2. ローカル `127.0.0.1` ダッシュボード（`thinkxray ui`）

```bash
thinkxray ui
thinkxray ui --dir ./archived-sessions --port 8080 --no-open
```

`127.0.0.1` ループバック限定・厳格 CSP・プロセス単位 `X-Thinkxray-Token` 保護で安全に動作し、**Context & MCP Budget** タブ（`/api/doctor`、`/api/doctor.svg`）やセッション行クリックでの全ツール呼び出し・ターン別キャッシュ推移を確認できます。

### 3. ターミナルスキャン & Stop Hook 自動セットアップ

```bash
thinkxray scan --fail-on-waste
thinkxray scan --agent alma --limit 15 --format markdown

thinkxray hook install --target claude --fail-on-waste
thinkxray hook install --target all --project --dry-run
thinkxray hook install --target all --uninstall
```

### 4. 個別トレース詳細診断（`analyze` / `timeline` / `diff` / `check`）

![thinkxray 推論フェーズストリップ & ループヒートマップ](docs/timeline-preview.svg)

```bash
pbpaste | thinkxray
thinkxray analyze fixtures/claude_agent_grounding.jsonl --format json --share-url
thinkxray timeline fixtures/deepseek_loop.txt --out timeline.svg
thinkxray diff fixtures/deepseek_loop.txt fixtures/deepseek_clean.txt --fail-on-regression 5
thinkxray check fixtures/claude_agent_grounding.jsonl --fail-on-loop --max-overthinking 35 --require-grounded
```

### 5. オフライン MCP 2.x サーバー（`thinkxray mcp`）& GitHub Action

MCP `2025-11-25` / `2024-11-05` 対応（`scan_local_sessions`, `audit_context_budget`, `inspect_session`, `analyze_reasoning_trace`, `diff_reasoning_traces`, `verify_tool_grounding`, `render_timeline_svg`）と `sagox/thinkxray@v0.5.0` GitHub Action、ブラウザ版 [Rust-WASM Playground](https://sagox.github.io/thinkxray/) を提供します。

---

## 実測スループット（`./bench/run_bench.sh 1000` · Xeon @ 2.10 GHz）

| ワークロード | レイテンシ / 件 | スループット | API コスト | 依存クレート |
|---|---:|---:|---:|---:|
| DeepSeek / Qwen `<think>` ループ監査 | **0.49 ms** | **2,043 traces/s** | **$0.00** | 0 (`958 KB`) |
| Claude Code `.jsonl` ツール整合性検査 | **0.26 ms** | **3,877 traces/s** | **$0.00** | 0 (`958 KB`) |
| OpenAI Responses サマリー検査 | **0.19 ms** | **5,360 traces/s** | **$0.00** | 0 (`958 KB`) |

---

## 対応モデル料金表と制限事項（Limitations & Non-Goals）

`Claude Opus 5.5/5.6`（\$4/\$20/\$0.20）・`Claude Sonnet 5.5/5.6`（\$2/\$10/\$0.10）・`Claude 4.5/4.6`・`GPT-6.3 Astra`（\$8/\$40、`>272k` 超過料金対応）・`GPT-5.2/6`・`Gemini Helium`（\$1.50/\$7.50）・`Gemini 2.5–4`・`DeepSeek R1/V3–V4`・`Kimi K3`・`Qwen 3` に対応しています。

1. **推定 API コスト**：内蔵の静的料金表に基づく概算値であり、クラウド課金 API には接続しません。
2. **字句・構造ヒューリスティック**：フェーズ分割・過剰思考率・5-gram 反復検出は決定論的ルールで動作し、LLM 判定を行いません。
3. **トークン数の補完**：ログ内の `usage`/`tokens` 値を優先し、欠損時のみ `chars / 4` で近似します。
4. **暗号化 CoT**：OpenAI の `reasoning.encrypted_content` は復号せず、`REDACTED_COT` を記録した上で可視サマリーとツール出力を検査します。

---

**関連ローカルファーストツール:** [readme-visual-skill](https://github.com/sagox/readme-visual-skill)（ゼロ DSL クラスタ構成 SVG & 6 種 README 自動整形） · [devpad](https://github.com/sagox/devpad)（オフライン Go-WASM 開発ワークベンチ & MCP/SSE/JWT 検査） · [planpeek](https://github.com/sagox/planpeek)（DB 接続不要の SQL マイグレーション & Postgres `EXPLAIN` 監査 MCP）。

## ライセンス

[MIT](LICENSE)
