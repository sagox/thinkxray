use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::analyzer::estimate_tokens;
use crate::json::{escape_json_str, parse_json, to_json_string, to_pretty_json_string, JsonValue};
use crate::local_scan::{
    escape_xml, fmt_compact_num, pricing_for_model, resolve_home_dir, AgentKind,
};
use crate::parser::clip_excerpt;

pub const SINGLE_INSTRUCTION_BLOAT_TOKENS: u64 = 2_500;
pub const TOTAL_INSTRUCTION_BLOAT_TOKENS: u64 = 6_000;
pub const SINGLE_MCP_BLOAT_TOKENS: u64 = 4_000;
pub const TOTAL_MCP_BLOAT_TOKENS: u64 = 15_000;
pub const DEFAULT_CONTEXT_WINDOW_TOKENS: u64 = 200_000;
pub const MIN_SAFE_CLEANUP_DAYS: u64 = 31;
pub const RECOMMENDED_CLEANUP_DAYS: u64 = 3650;

#[derive(Debug, Clone)]
pub struct DoctorOptions {
    pub repo_dir: PathBuf,
    pub include_global: bool,
    pub probe_mcp: bool,
    pub probe_timeout_ms: u64,
    pub fail_over_tokens: Option<u64>,
}

impl Default for DoctorOptions {
    fn default() -> Self {
        Self {
            repo_dir: PathBuf::from("."),
            include_global: true,
            probe_mcp: false,
            probe_timeout_ms: 2000,
            fail_over_tokens: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InstructionAudit {
    pub path: String,
    pub scope: String,
    pub bytes: usize,
    pub lines: usize,
    pub est_tokens: u64,
    pub pct_of_200k: f64,
    pub usd_per_100_turns_sonnet: f64,
    pub usd_per_100_turns_opus: f64,
    pub bloat_flag: bool,
}

#[derive(Debug, Clone)]
pub struct McpToolSchemaInfo {
    pub name: String,
    pub schema_chars: usize,
    pub schema_tokens: u64,
}

#[derive(Debug, Clone)]
pub struct McpServerAudit {
    pub name: String,
    pub source: String,
    pub scope: String,
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub disabled: bool,
    pub cache_risk: bool,
    pub cache_risk_reasons: Vec<String>,
    pub probed: bool,
    pub probe_error: Option<String>,
    pub tools_count: usize,
    pub schema_chars: usize,
    pub schema_tokens: u64,
    pub top_tools: Vec<McpToolSchemaInfo>,
    pub bloat_flag: bool,
    pub(crate) env: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct CleanupAudit {
    pub path: String,
    pub exists: bool,
    pub cleanup_period_days: Option<u64>,
    pub cleanup_risk: bool,
}

#[derive(Debug, Clone)]
pub struct DoctorDiagnostic {
    pub severity: String,
    pub code: String,
    pub target: String,
    pub detail: String,
    pub suggestion: String,
}

#[derive(Debug, Clone)]
pub struct DoctorReport {
    pub repo_dir: String,
    pub include_global: bool,
    pub probe_mcp: bool,
    pub instructions: Vec<InstructionAudit>,
    pub mcp_servers: Vec<McpServerAudit>,
    pub cleanup_checks: Vec<CleanupAudit>,
    pub total_instruction_files: usize,
    pub total_instruction_bytes: usize,
    pub total_instruction_tokens: u64,
    pub total_mcp_configs: usize,
    pub total_mcp_servers: usize,
    pub enabled_mcp_servers: usize,
    pub probed_mcp_servers: usize,
    pub total_mcp_tools: usize,
    pub total_mcp_schema_chars: usize,
    pub total_mcp_schema_tokens: u64,
    pub total_context_tokens: u64,
    pub pct_of_200k: f64,
    pub usd_per_100_turns_sonnet: f64,
    pub usd_per_100_turns_opus: f64,
    pub instruction_bloat: bool,
    pub mcp_bloat: bool,
    pub cache_risk: bool,
    pub cleanup_risk: bool,
    pub flags: Vec<String>,
    pub diagnostics: Vec<DoctorDiagnostic>,
    pub suggested_disabled_mcpjson_servers: Vec<String>,
    pub recommendations: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DoctorFixReport {
    pub target_path: String,
    pub project_scope: bool,
    pub status: String,
    pub written: bool,
    pub cleanup_period_days: u64,
    pub suggested_disabled_mcpjson_servers: Vec<String>,
    pub rendered_settings_json: String,
}

impl DoctorFixReport {
    pub fn to_json(&self) -> String {
        let disabled: Vec<String> = self
            .suggested_disabled_mcpjson_servers
            .iter()
            .map(|s| escape_json_str(s))
            .collect();
        format!(
            concat!(
                "{{\"schema_version\":\"0.5.0\",\"target_path\":{},\"project_scope\":{},",
                "\"status\":{},\"written\":{},\"cleanup_period_days\":{},",
                "\"suggested_disabled_mcpjson_servers\":[{}],\"rendered_settings_json\":{}}}"
            ),
            escape_json_str(&self.target_path),
            self.project_scope,
            escape_json_str(&self.status),
            self.written,
            self.cleanup_period_days,
            disabled.join(","),
            escape_json_str(&self.rendered_settings_json)
        )
    }
}

impl DoctorReport {
    pub fn to_json(&self) -> String {
        let inst_json: Vec<String> = self
            .instructions
            .iter()
            .map(|i| {
                format!(
                    concat!(
                        "{{\"path\":{},\"scope\":{},\"bytes\":{},\"lines\":{},",
                        "\"est_tokens\":{},\"pct_of_200k\":{:.2},",
                        "\"usd_per_100_turns_sonnet\":{:.4},\"usd_per_100_turns_opus\":{:.4},",
                        "\"bloat_flag\":{}}}"
                    ),
                    escape_json_str(&i.path),
                    escape_json_str(&i.scope),
                    i.bytes,
                    i.lines,
                    i.est_tokens,
                    i.pct_of_200k,
                    i.usd_per_100_turns_sonnet,
                    i.usd_per_100_turns_opus,
                    i.bloat_flag
                )
            })
            .collect();

        let mcp_json: Vec<String> = self
            .mcp_servers
            .iter()
            .map(|s| {
                let args: Vec<String> = s.args.iter().map(|a| escape_json_str(a)).collect();
                let reasons: Vec<String> =
                    s.cache_risk_reasons.iter().map(|r| escape_json_str(r)).collect();
                let tools: Vec<String> = s
                    .top_tools
                    .iter()
                    .map(|t| {
                        format!(
                            "{{\"name\":{},\"schema_chars\":{},\"schema_tokens\":{}}}",
                            escape_json_str(&t.name),
                            t.schema_chars,
                            t.schema_tokens
                        )
                    })
                    .collect();
                let probe_err = match &s.probe_error {
                    Some(e) => escape_json_str(e),
                    None => "null".to_string(),
                };
                format!(
                    concat!(
                        "{{\"name\":{},\"source\":{},\"scope\":{},\"transport\":{},\"command\":{},",
                        "\"args\":[{}],\"disabled\":{},\"cache_risk\":{},\"cache_risk_reasons\":[{}],",
                        "\"probed\":{},\"probe_error\":{},\"tools_count\":{},",
                        "\"schema_chars\":{},\"schema_tokens\":{},\"top_tools\":[{}],\"bloat_flag\":{}}}"
                    ),
                    escape_json_str(&s.name),
                    escape_json_str(&s.source),
                    escape_json_str(&s.scope),
                    escape_json_str(&s.transport),
                    escape_json_str(&s.command),
                    args.join(","),
                    s.disabled,
                    s.cache_risk,
                    reasons.join(","),
                    s.probed,
                    probe_err,
                    s.tools_count,
                    s.schema_chars,
                    s.schema_tokens,
                    tools.join(","),
                    s.bloat_flag
                )
            })
            .collect();

        let cleanup_json: Vec<String> = self
            .cleanup_checks
            .iter()
            .map(|c| {
                let days = match c.cleanup_period_days {
                    Some(d) => d.to_string(),
                    None => "null".to_string(),
                };
                format!(
                    "{{\"path\":{},\"exists\":{},\"cleanup_period_days\":{},\"cleanup_risk\":{}}}",
                    escape_json_str(&c.path),
                    c.exists,
                    days,
                    c.cleanup_risk
                )
            })
            .collect();

        let flags_json: Vec<String> = self.flags.iter().map(|f| escape_json_str(f)).collect();
        let diags_json: Vec<String> = self
            .diagnostics
            .iter()
            .map(|d| {
                format!(
                    "{{\"severity\":{},\"code\":{},\"target\":{},\"detail\":{},\"suggestion\":{}}}",
                    escape_json_str(&d.severity),
                    escape_json_str(&d.code),
                    escape_json_str(&d.target),
                    escape_json_str(&d.detail),
                    escape_json_str(&d.suggestion)
                )
            })
            .collect();
        let disabled_json: Vec<String> = self
            .suggested_disabled_mcpjson_servers
            .iter()
            .map(|s| escape_json_str(s))
            .collect();
        let recs_json: Vec<String> = self
            .recommendations
            .iter()
            .map(|r| escape_json_str(r))
            .collect();

        format!(
            concat!(
                "{{\"schema_version\":\"0.5.0\",\"repo_dir\":{},\"include_global\":{},\"probe_mcp\":{},",
                "\"totals\":{{\"instruction_files\":{},\"instruction_bytes\":{},\"instruction_tokens\":{},",
                "\"mcp_configs\":{},\"mcp_servers\":{},\"enabled_mcp_servers\":{},\"probed_mcp_servers\":{},",
                "\"mcp_tools\":{},\"mcp_schema_chars\":{},\"mcp_schema_tokens\":{},",
                "\"context_tokens\":{},\"pct_of_200k\":{:.2},",
                "\"usd_per_100_turns_sonnet\":{:.4},\"usd_per_100_turns_opus\":{:.4}}},",
                "\"flags\":[{}],\"instruction_bloat\":{},\"mcp_bloat\":{},\"cache_risk\":{},\"cleanup_risk\":{},",
                "\"instructions\":[{}],\"mcp_servers\":[{}],\"cleanup_checks\":[{}],",
                "\"diagnostics\":[{}],\"suggested_disabled_mcpjson_servers\":[{}],\"recommendations\":[{}]}}"
            ),
            escape_json_str(&self.repo_dir),
            self.include_global,
            self.probe_mcp,
            self.total_instruction_files,
            self.total_instruction_bytes,
            self.total_instruction_tokens,
            self.total_mcp_configs,
            self.total_mcp_servers,
            self.enabled_mcp_servers,
            self.probed_mcp_servers,
            self.total_mcp_tools,
            self.total_mcp_schema_chars,
            self.total_mcp_schema_tokens,
            self.total_context_tokens,
            self.pct_of_200k,
            self.usd_per_100_turns_sonnet,
            self.usd_per_100_turns_opus,
            flags_json.join(","),
            self.instruction_bloat,
            self.mcp_bloat,
            self.cache_risk,
            self.cleanup_risk,
            inst_json.join(","),
            mcp_json.join(","),
            cleanup_json.join(","),
            diags_json.join(","),
            disabled_json.join(","),
            recs_json.join(",")
        )
    }
}

fn sonnet_and_opus_100_turn_usd(tokens: u64) -> (f64, f64) {
    let sonnet = pricing_for_model("claude-sonnet-5-6", AgentKind::Claude).input_per_m;
    let opus = pricing_for_model("claude-opus-5-6", AgentKind::Claude).input_per_m;
    let m = tokens as f64 / 1_000_000.0;
    (m * 100.0 * sonnet, m * 100.0 * opus)
}

fn format_display_path(path: &Path, repo_dir: &Path, home: Option<&Path>) -> String {
    if let Some(h) = home {
        if let Ok(rel) = path.strip_prefix(h) {
            let s = rel.to_string_lossy().replace('\\', "/");
            return if s.is_empty() {
                "~".to_string()
            } else {
                format!("~/{s}")
            };
        }
    }
    if let Ok(rel) = path.strip_prefix(repo_dir) {
        let s = rel.to_string_lossy().replace('\\', "/");
        return if s.is_empty() { ".".to_string() } else { s };
    }
    path.to_string_lossy().replace('\\', "/")
}

fn collect_mdc_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_mdc_files(&p, depth + 1, out);
        } else if meta.is_file() {
            let is_mdc = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("mdc"))
                .unwrap_or(false);
            if is_mdc {
                out.push(p);
            }
        }
    }
}

pub fn audit_doctor(options: &DoctorOptions) -> Result<DoctorReport, String> {
    if !options.repo_dir.exists() {
        return Err(format!(
            "audit directory does not exist: {}",
            options.repo_dir.display()
        ));
    }
    if !options.repo_dir.is_dir() {
        return Err(format!(
            "audit path is not a directory: {}",
            options.repo_dir.display()
        ));
    }

    let home = if options.include_global {
        resolve_home_dir()
    } else {
        None
    };

    let mut seen_canon: BTreeSet<PathBuf> = BTreeSet::new();
    let mut instructions: Vec<InstructionAudit> = Vec::new();

    let repo_instruction_rel = [
        "CLAUDE.md",
        ".claude/CLAUDE.md",
        "AGENTS.md",
        "GEMINI.md",
        ".cursorrules",
        ".github/copilot-instructions.md",
        "SKILL.md",
    ];
    for rel in repo_instruction_rel {
        let p = options.repo_dir.join(rel);
        if p.is_file() {
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if seen_canon.insert(canon) {
                if let Ok(content) = fs::read_to_string(&p) {
                    instructions.push(build_instruction_audit(rel, "repo", &content));
                }
            }
        }
    }

    let mut mdc_files = Vec::new();
    collect_mdc_files(
        &options.repo_dir.join(".cursor").join("rules"),
        0,
        &mut mdc_files,
    );
    mdc_files.sort();
    for p in mdc_files {
        let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        if seen_canon.insert(canon) {
            if let Ok(content) = fs::read_to_string(&p) {
                let disp = format_display_path(&p, &options.repo_dir, home.as_deref());
                instructions.push(build_instruction_audit(&disp, "repo", &content));
            }
        }
    }

    if let Some(h) = home.as_deref() {
        let global_instr = [
            (".claude/CLAUDE.md", "~/.claude/CLAUDE.md"),
            (".codex/AGENTS.md", "~/.codex/AGENTS.md"),
            (".gemini/GEMINI.md", "~/.gemini/GEMINI.md"),
            (".alma/CLAUDE.md", "~/.alma/CLAUDE.md"),
            (".herdr/AGENTS.md", "~/.herdr/AGENTS.md"),
        ];
        for (rel, label) in global_instr {
            let p = h.join(rel);
            if p.is_file() {
                let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
                if seen_canon.insert(canon) {
                    if let Ok(content) = fs::read_to_string(&p) {
                        instructions.push(build_instruction_audit(label, "global", &content));
                    }
                }
            }
        }
    }

    // Read Claude settings disabledMcpjsonServers + cleanupPeriodDays
    let mut disabled_mcpjson_names: BTreeSet<String> = BTreeSet::new();
    let mut cleanup_checks: Vec<CleanupAudit> = Vec::new();
    let has_repo_claude =
        options.repo_dir.join(".claude").exists() || options.repo_dir.join("CLAUDE.md").is_file();

    let project_settings_path = options.repo_dir.join(".claude").join("settings.json");
    if project_settings_path.is_file() || has_repo_claude {
        let (days, disabled_list) = read_claude_settings_meta(&project_settings_path);
        for d in disabled_list {
            disabled_mcpjson_names.insert(d);
        }
        let risk = days.map(|d| d <= 30).unwrap_or(true);
        cleanup_checks.push(CleanupAudit {
            path: ".claude/settings.json".to_string(),
            exists: project_settings_path.is_file(),
            cleanup_period_days: days,
            cleanup_risk: risk,
        });
    }

    if let Some(h) = home.as_deref() {
        let global_settings_path = h.join(".claude").join("settings.json");
        let has_global_claude = h.join(".claude").exists()
            || h.join(".claude.json").is_file()
            || global_settings_path.is_file();
        if has_global_claude {
            let (days, disabled_list) = read_claude_settings_meta(&global_settings_path);
            for d in disabled_list {
                disabled_mcpjson_names.insert(d);
            }
            let risk = days.map(|d| d <= 30).unwrap_or(true);
            cleanup_checks.push(CleanupAudit {
                path: "~/.claude/settings.json".to_string(),
                exists: global_settings_path.is_file(),
                cleanup_period_days: days,
                cleanup_risk: risk,
            });
        }
    }

    // Discover MCP configs
    let mut mcp_config_candidates: Vec<(PathBuf, String, String)> = Vec::new();
    for rel in [".mcp.json", "mcp_config.json"] {
        let p = options.repo_dir.join(rel);
        if p.is_file() {
            mcp_config_candidates.push((p, rel.to_string(), "repo".to_string()));
        }
    }
    if let Some(h) = home.as_deref() {
        let global_mcps = [
            (".claude.json", "~/.claude.json"),
            (".claude/settings.json", "~/.claude/settings.json"),
            (".cursor/mcp.json", "~/.cursor/mcp.json"),
            (".codex/config.toml", "~/.codex/config.toml"),
            (".gemini/settings.json", "~/.gemini/settings.json"),
            (
                ".config/opencode/opencode.json",
                "~/.config/opencode/opencode.json",
            ),
            (".opencode/config.json", "~/.opencode/config.json"),
            (".alma/mcp.json", "~/.alma/mcp.json"),
            (".herdr/mcp.json", "~/.herdr/mcp.json"),
        ];
        for (rel, label) in global_mcps {
            let p = h.join(rel);
            if p.is_file() {
                mcp_config_candidates.push((p, label.to_string(), "global".to_string()));
            }
        }
    }

    let mut seen_mcp_files: BTreeSet<PathBuf> = BTreeSet::new();
    let mut mcp_servers: Vec<McpServerAudit> = Vec::new();
    let mut total_mcp_configs = 0usize;

    for (path, label, scope) in mcp_config_candidates {
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen_mcp_files.insert(canon) {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        total_mcp_configs += 1;
        let is_toml = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("toml"))
            .unwrap_or(false);
        let mut parsed_servers = if is_toml {
            parse_codex_toml_mcp_servers(&raw, &label, &scope)
        } else {
            parse_json_mcp_servers(&raw, &label, &scope, Some(&options.repo_dir))
        };
        if scope == "repo" && (label == ".mcp.json" || label == "mcp_config.json") {
            for srv in &mut parsed_servers {
                if disabled_mcpjson_names.contains(&srv.name) {
                    srv.disabled = true;
                }
            }
        }
        mcp_servers.extend(parsed_servers);
    }

    if options.probe_mcp {
        let timeout_ms = options.probe_timeout_ms.max(100);
        for srv in &mut mcp_servers {
            if !srv.disabled && srv.transport == "stdio" && !srv.command.is_empty() {
                probe_stdio_mcp_server(srv, timeout_ms);
            }
        }
    }

    let repo_label = format_display_path(&options.repo_dir, &options.repo_dir, home.as_deref());
    let repo_display = if repo_label == "." {
        options.repo_dir.to_string_lossy().replace('\\', "/")
    } else {
        repo_label
    };

    Ok(finalize_doctor_report(
        repo_display,
        options.include_global,
        options.probe_mcp,
        instructions,
        mcp_servers,
        cleanup_checks,
        total_mcp_configs,
    ))
}

pub fn audit_context_bundle_json(input: &str) -> Result<DoctorReport, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("empty context bundle input".to_string());
    }

    let mut instructions: Vec<InstructionAudit> = Vec::new();
    let mut mcp_servers: Vec<McpServerAudit> = Vec::new();
    let mut cleanup_checks: Vec<CleanupAudit> = Vec::new();
    let mut total_mcp_configs = 0usize;
    let mut orphan_tool_lists: Vec<(String, Vec<McpToolSchemaInfo>, usize, u64)> = Vec::new();

    if trimmed.starts_with('[') {
        let val = parse_json(trimmed).map_err(|e| format!("invalid context bundle JSON: {e}"))?;
        let arr = val
            .as_array()
            .ok_or_else(|| "expected JSON array of {name, content} objects".to_string())?;
        for (idx, item) in arr.iter().enumerate() {
            let name = item
                .get_str("name")
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("item-{idx}"));
            let content = match item.get("content") {
                Some(JsonValue::String(s)) => s.clone(),
                Some(other) => to_json_string(other),
                None => to_json_string(item),
            };
            ingest_bundle_entry(
                &name,
                &content,
                &mut instructions,
                &mut mcp_servers,
                &mut cleanup_checks,
                &mut total_mcp_configs,
                &mut orphan_tool_lists,
            );
        }
    } else if trimmed.starts_with('{') {
        let val = parse_json(trimmed).map_err(|e| format!("invalid JSON input: {e}"))?;
        if extract_tools_list_array(&val).is_some() {
            ingest_bundle_entry(
                "tools-list.json",
                trimmed,
                &mut instructions,
                &mut mcp_servers,
                &mut cleanup_checks,
                &mut total_mcp_configs,
                &mut orphan_tool_lists,
            );
        } else if val.get("mcpServers").is_some()
            || val.get("mcp").is_some()
            || val.get("projects").is_some()
        {
            ingest_bundle_entry(
                ".mcp.json",
                trimmed,
                &mut instructions,
                &mut mcp_servers,
                &mut cleanup_checks,
                &mut total_mcp_configs,
                &mut orphan_tool_lists,
            );
        } else {
            instructions.push(build_instruction_audit("context.json", "memory", trimmed));
        }
    } else if trimmed.contains("[mcp_servers.") {
        total_mcp_configs += 1;
        mcp_servers.extend(parse_codex_toml_mcp_servers(
            trimmed,
            "~/.codex/config.toml",
            "memory",
        ));
    } else {
        instructions.push(build_instruction_audit("CLAUDE.md", "memory", trimmed));
    }

    // Attach any parsed tools/list snapshots onto matching MCP servers or create synthetic server entries
    for (source_name, top_tools, chars, tokens) in orphan_tool_lists {
        let tools_count = top_tools.len();
        let target_hint = infer_server_name_from_label(&source_name);
        let matched = if let Some(hint) = &target_hint {
            mcp_servers
                .iter_mut()
                .find(|s| s.name.eq_ignore_ascii_case(hint))
        } else {
            mcp_servers.iter_mut().find(|s| !s.probed && !s.disabled)
        };
        if let Some(srv) = matched {
            srv.probed = true;
            srv.tools_count = tools_count;
            srv.schema_chars = chars;
            srv.schema_tokens = tokens;
            srv.bloat_flag = tokens > SINGLE_MCP_BLOAT_TOKENS;
            let mut sorted = top_tools;
            sorted.sort_by(|a, b| {
                b.schema_tokens
                    .cmp(&a.schema_tokens)
                    .then_with(|| b.schema_chars.cmp(&a.schema_chars))
                    .then_with(|| a.name.cmp(&b.name))
            });
            sorted.truncate(8);
            srv.top_tools = sorted;
        } else {
            let mut sorted = top_tools;
            sorted.sort_by(|a, b| {
                b.schema_tokens
                    .cmp(&a.schema_tokens)
                    .then_with(|| b.schema_chars.cmp(&a.schema_chars))
                    .then_with(|| a.name.cmp(&b.name))
            });
            sorted.truncate(8);
            mcp_servers.push(McpServerAudit {
                name: target_hint.unwrap_or_else(|| "mcp-tools-list".to_string()),
                source: source_name,
                scope: "memory".to_string(),
                transport: "stdio".to_string(),
                command: "tools/list".to_string(),
                args: Vec::new(),
                disabled: false,
                cache_risk: false,
                cache_risk_reasons: Vec::new(),
                probed: true,
                probe_error: None,
                tools_count,
                schema_chars: chars,
                schema_tokens: tokens,
                top_tools: sorted,
                bloat_flag: tokens > SINGLE_MCP_BLOAT_TOKENS,
                env: BTreeMap::new(),
            });
        }
    }

    if instructions.is_empty() && mcp_servers.is_empty() && cleanup_checks.is_empty() {
        return Err(
            "no instruction files, MCP configs, or tools/list responses found in input".to_string(),
        );
    }

    Ok(finalize_doctor_report(
        "browser://memory".to_string(),
        false,
        mcp_servers.iter().any(|s| s.probed),
        instructions,
        mcp_servers,
        cleanup_checks,
        total_mcp_configs,
    ))
}

fn infer_server_name_from_label(label: &str) -> Option<String> {
    if let Some(rest) = label.strip_prefix("mcp:") {
        let srv = rest.split('/').next().unwrap_or("").trim();
        if !srv.is_empty() {
            return Some(srv.to_string());
        }
    }
    let stem = Path::new(label)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if let Some(srv) = stem.strip_suffix("-tools") {
        if !srv.is_empty() {
            return Some(srv.to_string());
        }
    }
    None
}

fn ingest_bundle_entry(
    name: &str,
    content: &str,
    instructions: &mut Vec<InstructionAudit>,
    mcp_servers: &mut Vec<McpServerAudit>,
    cleanup_checks: &mut Vec<CleanupAudit>,
    total_mcp_configs: &mut usize,
    orphan_tool_lists: &mut Vec<(String, Vec<McpToolSchemaInfo>, usize, u64)>,
) {
    let lower = name.to_ascii_lowercase();
    let scope =
        if lower.starts_with("~/") || lower.contains(".claude.json") || lower.contains(".codex/") {
            "global"
        } else {
            "repo"
        };

    if lower.ends_with(".toml") || content.contains("[mcp_servers.") {
        *total_mcp_configs += 1;
        mcp_servers.extend(parse_codex_toml_mcp_servers(content, name, scope));
        return;
    }

    if let Ok(val) = parse_json(content.trim()) {
        if let Some(tools) = extract_tools_list_array(&val) {
            let (infos, chars, tokens) = summarize_mcp_tools(tools);
            orphan_tool_lists.push((name.to_string(), infos, chars, tokens));
            return;
        }
        if lower.ends_with("settings.json") {
            let days = val.get_u64("cleanupPeriodDays");
            cleanup_checks.push(CleanupAudit {
                path: name.to_string(),
                exists: true,
                cleanup_period_days: days,
                cleanup_risk: days.map(|d| d <= 30).unwrap_or(true),
            });
            if val.get("mcpServers").is_some() {
                *total_mcp_configs += 1;
                mcp_servers.extend(parse_json_mcp_servers(content, name, scope, None));
            }
            return;
        }
        if val.get("mcpServers").is_some()
            || val.get("mcp").is_some()
            || val.get("projects").is_some()
        {
            *total_mcp_configs += 1;
            mcp_servers.extend(parse_json_mcp_servers(content, name, scope, None));
            return;
        }
    }

    instructions.push(build_instruction_audit(name, scope, content));
}

fn build_instruction_audit(path: &str, scope: &str, content: &str) -> InstructionAudit {
    let bytes = content.len();
    let lines = if content.is_empty() {
        0
    } else {
        content.lines().count()
    };
    let est_tokens = estimate_tokens(content) as u64;
    let pct_of_200k = (est_tokens as f64 / DEFAULT_CONTEXT_WINDOW_TOKENS as f64) * 100.0;
    let (usd_sonnet, usd_opus) = sonnet_and_opus_100_turn_usd(est_tokens);
    InstructionAudit {
        path: path.to_string(),
        scope: scope.to_string(),
        bytes,
        lines,
        est_tokens,
        pct_of_200k,
        usd_per_100_turns_sonnet: usd_sonnet,
        usd_per_100_turns_opus: usd_opus,
        bloat_flag: est_tokens > SINGLE_INSTRUCTION_BLOAT_TOKENS,
    }
}

fn read_claude_settings_meta(path: &Path) -> (Option<u64>, Vec<String>) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (None, Vec::new());
    };
    let Ok(val) = parse_json(&raw) else {
        return (None, Vec::new());
    };
    let days = val.get_u64("cleanupPeriodDays");
    let mut disabled = Vec::new();
    if let Some(arr) = val.get("disabledMcpjsonServers").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                disabled.push(s.to_string());
            }
        }
    }
    (days, disabled)
}

fn parse_json_mcp_servers(
    raw: &str,
    source: &str,
    scope: &str,
    repo_dir: Option<&Path>,
) -> Vec<McpServerAudit> {
    let Ok(val) = parse_json(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    if let Some(map) = val.get("mcpServers").and_then(|v| v.as_object()) {
        for (name, cfg) in map {
            out.push(build_mcp_server_from_json(name, cfg, source, scope));
        }
    }
    // OpenCode uses "mcp" object
    if let Some(map) = val.get("mcp").and_then(|v| v.as_object()) {
        for (name, cfg) in map {
            out.push(build_mcp_server_from_json(name, cfg, source, scope));
        }
    }
    // ~/.claude.json per-project mcpServers
    if let Some(projects) = val.get("projects").and_then(|v| v.as_object()) {
        let repo_canon = repo_dir.and_then(|p| fs::canonicalize(p).ok());
        for (proj_path, proj_cfg) in projects {
            let matches_repo = match (repo_dir, &repo_canon) {
                (Some(rd), Some(rc)) => {
                    let p = Path::new(proj_path);
                    p == rd || fs::canonicalize(p).ok().as_ref() == Some(rc)
                }
                (Some(rd), None) => Path::new(proj_path) == rd,
                (None, _) => true,
            };
            if matches_repo {
                if let Some(map) = proj_cfg.get("mcpServers").and_then(|v| v.as_object()) {
                    for (name, cfg) in map {
                        out.push(build_mcp_server_from_json(name, cfg, source, scope));
                    }
                }
            }
        }
    }
    out
}

fn build_mcp_server_from_json(
    name: &str,
    cfg: &JsonValue,
    source: &str,
    scope: &str,
) -> McpServerAudit {
    let mut command = String::new();
    let mut args = Vec::new();

    match cfg.get("command") {
        Some(JsonValue::String(s)) => command = s.clone(),
        Some(JsonValue::Array(arr)) => {
            for (idx, item) in arr.iter().enumerate() {
                if let Some(s) = item.as_str() {
                    if idx == 0 {
                        command = s.to_string();
                    } else {
                        args.push(s.to_string());
                    }
                }
            }
        }
        _ => {}
    }

    if let Some(arr) = cfg.get("args").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(s) = item.as_str() {
                args.push(s.to_string());
            }
        }
    }

    let url = cfg
        .get_str("url")
        .or_else(|| cfg.get_str("serverUrl"))
        .or_else(|| cfg.get_str("httpUrl"))
        .unwrap_or("");
    let raw_type = cfg.get_str("type").or_else(|| cfg.get_str("transport"));
    let transport = match raw_type {
        Some("http") | Some("streamable-http") | Some("remote") => "http".to_string(),
        Some("sse") => "sse".to_string(),
        Some("stdio") | Some("local") => "stdio".to_string(),
        Some(other) => other.to_ascii_lowercase(),
        None => {
            if !url.is_empty() && command.is_empty() {
                if url.contains("/sse") {
                    "sse".to_string()
                } else {
                    "http".to_string()
                }
            } else if !command.is_empty() {
                "stdio".to_string()
            } else {
                "unknown".to_string()
            }
        }
    };

    if command.is_empty() && !url.is_empty() {
        command = url.to_string();
    }

    let disabled =
        cfg.get_bool("disabled").unwrap_or(false) || matches!(cfg.get_bool("enabled"), Some(false));

    let mut env_map = BTreeMap::new();
    for env_key in ["env", "environment"] {
        if let Some(obj) = cfg.get(env_key).and_then(|v| v.as_object()) {
            for (k, v) in obj {
                let val_str = match v {
                    JsonValue::String(s) => s.clone(),
                    other => to_json_string(other),
                };
                env_map.insert(k.clone(), val_str);
            }
        }
    }

    let mut headers_map = BTreeMap::new();
    for hdr_key in ["headers", "http_headers"] {
        if let Some(obj) = cfg.get(hdr_key).and_then(|v| v.as_object()) {
            for (k, v) in obj {
                let val_str = match v {
                    JsonValue::String(s) => s.clone(),
                    other => to_json_string(other),
                };
                headers_map.insert(k.clone(), val_str);
            }
        }
    }

    let cache_risk_reasons = detect_cache_risk_reasons(&env_map, &headers_map, &args, url);

    McpServerAudit {
        name: name.to_string(),
        source: source.to_string(),
        scope: scope.to_string(),
        transport,
        command,
        args,
        disabled,
        cache_risk: !cache_risk_reasons.is_empty(),
        cache_risk_reasons,
        probed: false,
        probe_error: None,
        tools_count: 0,
        schema_chars: 0,
        schema_tokens: 0,
        top_tools: Vec::new(),
        bloat_flag: false,
        env: env_map,
    }
}

fn detect_cache_risk_reasons(
    env_map: &BTreeMap<String, String>,
    headers_map: &BTreeMap<String, String>,
    args: &[String],
    url: &str,
) -> Vec<String> {
    let mut reasons = Vec::new();
    for (k, v) in env_map {
        if is_dynamic_cache_buster(k, v) {
            reasons.push(format!("dynamic env `{k}`"));
        }
    }
    for (k, v) in headers_map {
        if is_dynamic_cache_buster(k, v) {
            reasons.push(format!("dynamic header `{k}`"));
        }
    }
    for arg in args {
        if is_dynamic_value_expr(arg) {
            reasons.push(format!("dynamic arg `{arg}`"));
        }
    }
    if !url.is_empty() && is_dynamic_value_expr(url) {
        reasons.push("dynamic URL query/param".to_string());
    }
    reasons
}

fn is_dynamic_cache_buster(key: &str, val: &str) -> bool {
    let kl = key.to_ascii_lowercase();
    let key_suspicious = [
        "timestamp",
        "nonce",
        "session_id",
        "request_id",
        "trace_id",
        "ephemeral",
        "random",
        "uuid",
        "date_now",
    ]
    .iter()
    .any(|pat| kl.contains(pat));
    key_suspicious || is_dynamic_value_expr(val)
}

fn is_dynamic_value_expr(val: &str) -> bool {
    let vl = val.to_ascii_lowercase();
    [
        "$(",
        "${timestamp",
        "${date",
        "${random",
        "${uuid",
        "${nonce",
        "${session",
        "date.now",
        "uuidgen",
        "crypto.random",
        "{{timestamp",
        "{{uuid",
        "{{now",
        "--timestamp",
        "--session-id",
    ]
    .iter()
    .any(|pat| vl.contains(pat))
}

#[derive(Default)]
struct TomlServerAcc {
    command: String,
    args: Vec<String>,
    url: String,
    transport: String,
    disabled: bool,
    env: BTreeMap<String, String>,
    headers: BTreeMap<String, String>,
}

fn parse_codex_toml_mcp_servers(raw: &str, source: &str, scope: &str) -> Vec<McpServerAudit> {
    let mut servers: BTreeMap<String, TomlServerAcc> = BTreeMap::new();
    let mut current_server: Option<String> = None;
    let mut current_subtable: Option<String> = None;

    let logical_lines = coalesce_toml_multiline_lines(raw);
    for line in logical_lines {
        let trimmed = strip_toml_comment(&line).trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') && !trimmed.starts_with("[[") {
            let section = trimmed[1..trimmed.len() - 1].trim();
            let parts = split_toml_dotted_path(section);
            if parts.len() >= 2 && parts[0] == "mcp_servers" {
                current_server = Some(parts[1].clone());
                current_subtable = parts.get(2).cloned();
                servers.entry(parts[1].clone()).or_default();
            } else {
                current_server = None;
                current_subtable = None;
            }
            continue;
        }

        let Some(srv_name) = current_server.as_ref() else {
            continue;
        };
        let Some((raw_k, raw_v)) = split_toml_kv(&trimmed) else {
            continue;
        };
        let key = unquote_toml_key(raw_k.trim());
        let val = raw_v.trim();
        let entry = servers.entry(srv_name.clone()).or_default();

        match current_subtable.as_deref() {
            Some("env") => {
                if let Some(s) = parse_toml_string(val) {
                    entry.env.insert(key, s);
                }
            }
            Some("headers") | Some("http_headers") => {
                if let Some(s) = parse_toml_string(val) {
                    entry.headers.insert(key, s);
                }
            }
            Some(_) => {}
            None => match key.as_str() {
                "command" => {
                    if let Some(s) = parse_toml_string(val) {
                        entry.command = s;
                    }
                }
                "args" => {
                    entry.args = parse_toml_string_array(val);
                }
                "url" => {
                    if let Some(s) = parse_toml_string(val) {
                        entry.url = s;
                    }
                }
                "type" | "transport" => {
                    if let Some(s) = parse_toml_string(val) {
                        entry.transport = s.to_ascii_lowercase();
                    }
                }
                "disabled" => {
                    if val == "true" {
                        entry.disabled = true;
                    } else if val == "false" {
                        entry.disabled = false;
                    }
                }
                "enabled" => {
                    if val == "false" {
                        entry.disabled = true;
                    } else if val == "true" {
                        entry.disabled = false;
                    }
                }
                "env" => {
                    for (ek, ev) in parse_toml_inline_table(val) {
                        entry.env.insert(ek, ev);
                    }
                }
                "headers" | "http_headers" => {
                    for (hk, hv) in parse_toml_inline_table(val) {
                        entry.headers.insert(hk, hv);
                    }
                }
                _ => {}
            },
        }
    }

    servers
        .into_iter()
        .map(|(name, acc)| {
            let transport = if !acc.transport.is_empty() {
                acc.transport
            } else if !acc.url.is_empty() && acc.command.is_empty() {
                if acc.url.contains("/sse") {
                    "sse".to_string()
                } else {
                    "http".to_string()
                }
            } else if !acc.command.is_empty() {
                "stdio".to_string()
            } else {
                "unknown".to_string()
            };
            let command = if acc.command.is_empty() && !acc.url.is_empty() {
                acc.url.clone()
            } else {
                acc.command
            };
            let cache_risk_reasons =
                detect_cache_risk_reasons(&acc.env, &acc.headers, &acc.args, &acc.url);
            McpServerAudit {
                name,
                source: source.to_string(),
                scope: scope.to_string(),
                transport,
                command,
                args: acc.args,
                disabled: acc.disabled,
                cache_risk: !cache_risk_reasons.is_empty(),
                cache_risk_reasons,
                probed: false,
                probe_error: None,
                tools_count: 0,
                schema_chars: 0,
                schema_tokens: 0,
                top_tools: Vec::new(),
                bloat_flag: false,
                env: acc.env,
            }
        })
        .collect()
}

fn coalesce_toml_multiline_lines(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut acc = String::new();
    let mut bracket_depth: i32 = 0;

    for line in raw.lines() {
        let cleaned = strip_toml_comment(line);
        if bracket_depth > 0 {
            acc.push(' ');
            acc.push_str(cleaned.trim());
        } else {
            acc = cleaned.to_string();
        }
        bracket_depth += count_toml_brackets(&cleaned);
        if bracket_depth <= 0 {
            bracket_depth = 0;
            out.push(std::mem::take(&mut acc));
        }
    }
    if !acc.is_empty() {
        out.push(acc);
    }
    out
}

fn count_toml_brackets(s: &str) -> i32 {
    let mut depth = 0i32;
    let mut in_dq = false;
    let mut in_sq = false;
    let mut escape = false;
    for ch in s.chars() {
        if escape {
            escape = false;
            continue;
        }
        if in_dq {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_dq = false;
            }
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => in_dq = true,
            '\'' => in_sq = true,
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    depth
}

fn strip_toml_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_dq = false;
    let mut in_sq = false;
    let mut escape = false;
    for ch in line.chars() {
        if escape {
            escape = false;
            out.push(ch);
            continue;
        }
        if in_dq {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_dq = false;
            }
            out.push(ch);
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            out.push(ch);
            continue;
        }
        if ch == '#' {
            break;
        }
        if ch == '"' {
            in_dq = true;
        } else if ch == '\'' {
            in_sq = true;
        }
        out.push(ch);
    }
    out
}

fn split_toml_dotted_path(section: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_dq = false;
    let mut in_sq = false;
    for ch in section.chars() {
        if in_dq {
            if ch == '"' {
                in_dq = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            } else {
                cur.push(ch);
            }
            continue;
        }
        match ch {
            '"' => in_dq = true,
            '\'' => in_sq = true,
            '.' => {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    parts.push(t);
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        parts.push(t);
    }
    parts
}

fn split_toml_kv(line: &str) -> Option<(&str, &str)> {
    let mut in_dq = false;
    let mut in_sq = false;
    let mut escape = false;
    for (idx, ch) in line.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if in_dq {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_dq = false;
            }
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => in_dq = true,
            '\'' => in_sq = true,
            '=' => return Some((&line[..idx], &line[idx + 1..])),
            _ => {}
        }
    }
    None
}

fn unquote_toml_key(k: &str) -> String {
    parse_toml_string(k).unwrap_or_else(|| k.to_string())
}

fn parse_toml_string(val: &str) -> Option<String> {
    let t = val.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        if let Ok(JsonValue::String(s)) = parse_json(t) {
            return Some(s);
        }
        return Some(t[1..t.len() - 1].to_string());
    }
    if t.starts_with('\'') && t.ends_with('\'') && t.len() >= 2 {
        return Some(t[1..t.len() - 1].to_string());
    }
    None
}

fn parse_toml_string_array(val: &str) -> Vec<String> {
    let t = val.trim();
    if !(t.starts_with('[') && t.ends_with(']')) {
        return Vec::new();
    }
    let inner = &t[1..t.len() - 1];
    let mut out = Vec::new();
    for item in split_toml_top_level(inner, ',') {
        if let Some(s) = parse_toml_string(item.trim()) {
            out.push(s);
        }
    }
    out
}

fn parse_toml_inline_table(val: &str) -> Vec<(String, String)> {
    let t = val.trim();
    if !(t.starts_with('{') && t.ends_with('}')) {
        return Vec::new();
    }
    let inner = &t[1..t.len() - 1];
    let mut out = Vec::new();
    for item in split_toml_top_level(inner, ',') {
        if let Some((k, v)) = split_toml_kv(item.trim()) {
            let key = unquote_toml_key(k.trim());
            let val_str = parse_toml_string(v).unwrap_or_else(|| v.trim().to_string());
            if !key.is_empty() {
                out.push((key, val_str));
            }
        }
    }
    out
}

fn split_toml_top_level(input: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut in_dq = false;
    let mut in_sq = false;
    let mut escape = false;
    let mut depth = 0i32;

    for (idx, ch) in input.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if in_dq {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_dq = false;
            }
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => in_dq = true,
            '\'' => in_sq = true,
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            c if c == sep && depth == 0 => {
                let slice = input[start..idx].trim();
                if !slice.is_empty() {
                    out.push(slice);
                }
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    let tail = input[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn extract_tools_list_array(val: &JsonValue) -> Option<&[JsonValue]> {
    if let Some(arr) = val
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(|t| t.as_array())
    {
        return Some(arr);
    }
    if let Some(arr) = val.get("tools").and_then(|t| t.as_array()) {
        return Some(arr);
    }
    None
}

fn summarize_mcp_tools(tools: &[JsonValue]) -> (Vec<McpToolSchemaInfo>, usize, u64) {
    let mut infos = Vec::with_capacity(tools.len());
    let mut total_chars = 0usize;
    let mut total_tokens = 0u64;

    for t in tools {
        let name = t.get_str("name").unwrap_or("tool").to_string();
        let serialized = to_json_string(t);
        let chars = serialized.chars().count();
        let tokens = estimate_tokens(&serialized) as u64;
        total_chars += chars;
        total_tokens += tokens;
        infos.push(McpToolSchemaInfo {
            name,
            schema_chars: chars,
            schema_tokens: tokens,
        });
    }
    (infos, total_chars, total_tokens)
}

#[cfg(not(target_arch = "wasm32"))]
fn probe_stdio_mcp_server(srv: &mut McpServerAudit, timeout_ms: u64) {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let mut cmd = Command::new(&srv.command);
    cmd.args(&srv.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    for (k, v) in &srv.env {
        if !is_dynamic_cache_buster(k, v) {
            cmd.env(k, v);
        }
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            srv.probe_error = Some(format!("spawn failed: {e}"));
            return;
        }
    };

    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        srv.probe_error = Some("failed to open child stdin".to_string());
        return;
    };
    let Some(stdout) = child.stdout.take() else {
        drop(stdin);
        let _ = child.kill();
        let _ = child.wait();
        srv.probe_error = Some("failed to open child stdout".to_string());
        return;
    };

    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    let reader_handle = std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            match read_mcp_frame(&mut reader) {
                Ok(Some(msg)) => {
                    if tx.send(Ok(msg)).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    break;
                }
            }
        }
    });

    fn read_mcp_frame<R: BufRead + Read>(reader: &mut R) -> Result<Option<String>, String> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(None);
            }
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.len() >= "content-length:".len()
                && trimmed[.."content-length:".len()].eq_ignore_ascii_case("content-length:")
            {
                let len: usize = trimmed["content-length:".len()..]
                    .trim()
                    .parse()
                    .map_err(|_| "invalid Content-Length header".to_string())?;
                loop {
                    let mut h = String::new();
                    let hn = reader.read_line(&mut h).map_err(|e| e.to_string())?;
                    if hn == 0 || h.trim().is_empty() {
                        break;
                    }
                }
                let mut buf = vec![0u8; len];
                reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
                let body = String::from_utf8(buf).map_err(|e| e.to_string())?;
                return Ok(Some(body));
            }
            return Ok(Some(trimmed.to_string()));
        }
    }

    let init_req = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"thinkxray","version":"0.5.0"}}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#,
        "\n"
    );

    if let Err(e) = stdin
        .write_all(init_req.as_bytes())
        .and_then(|_| stdin.flush())
    {
        drop(stdin);
        let _ = child.kill();
        let _ = child.wait();
        let _ = reader_handle.join();
        srv.probe_error = Some(format!("write failed: {e}"));
        return;
    }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut tools_payload: Option<JsonValue> = None;
    let mut probe_err: Option<String> = None;

    loop {
        let now = Instant::now();
        if now >= deadline {
            probe_err = Some(format!("probe timed out after {timeout_ms}ms"));
            break;
        }
        let rem = deadline.saturating_duration_since(now);
        match rx.recv_timeout(rem) {
            Ok(Ok(msg)) => {
                if let Ok(val) = parse_json(&msg) {
                    let is_id_2 = val.get_u64("id") == Some(2);
                    let is_id_1 = val.get_u64("id") == Some(1);
                    if is_id_1 {
                        if let Some(err) = val.get("error") {
                            probe_err = Some(format!("initialize error: {}", to_json_string(err)));
                            break;
                        }
                    } else if is_id_2 {
                        if let Some(err) = val.get("error") {
                            probe_err = Some(format!("tools/list error: {}", to_json_string(err)));
                        } else {
                            tools_payload = Some(val);
                        }
                        break;
                    }
                }
            }
            Ok(Err(e)) => {
                probe_err = Some(format!("read error: {e}"));
                break;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                probe_err = Some(format!("probe timed out after {timeout_ms}ms"));
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                probe_err = Some("server closed stdout before tools/list response".to_string());
                break;
            }
        }
    }

    drop(stdin);
    let _ = child.kill();
    let _ = child.wait();
    let _ = reader_handle.join();

    if let Some(err) = probe_err {
        srv.probe_error = Some(err);
        return;
    }

    if let Some(payload) = tools_payload {
        if let Some(tools) = extract_tools_list_array(&payload) {
            let (mut infos, chars, tokens) = summarize_mcp_tools(tools);
            srv.probed = true;
            srv.tools_count = infos.len();
            srv.schema_chars = chars;
            srv.schema_tokens = tokens;
            srv.bloat_flag = tokens > SINGLE_MCP_BLOAT_TOKENS;
            infos.sort_by(|a, b| {
                b.schema_tokens
                    .cmp(&a.schema_tokens)
                    .then_with(|| b.schema_chars.cmp(&a.schema_chars))
                    .then_with(|| a.name.cmp(&b.name))
            });
            infos.truncate(8);
            srv.top_tools = infos;
        } else {
            srv.probe_error = Some("tools/list response missing result.tools array".to_string());
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn probe_stdio_mcp_server(srv: &mut McpServerAudit, _timeout_ms: u64) {
    srv.probe_error = Some("stdio MCP probing is unavailable in WASM".to_string());
}

fn finalize_doctor_report(
    repo_dir: String,
    include_global: bool,
    probe_mcp: bool,
    mut instructions: Vec<InstructionAudit>,
    mut mcp_servers: Vec<McpServerAudit>,
    cleanup_checks: Vec<CleanupAudit>,
    total_mcp_configs: usize,
) -> DoctorReport {
    instructions.sort_by(|a, b| {
        b.est_tokens
            .cmp(&a.est_tokens)
            .then_with(|| a.path.cmp(&b.path))
    });
    mcp_servers.sort_by(|a, b| {
        b.schema_tokens
            .cmp(&a.schema_tokens)
            .then_with(|| a.disabled.cmp(&b.disabled))
            .then_with(|| a.name.cmp(&b.name))
    });

    let total_instruction_files = instructions.len();
    let total_instruction_bytes: usize = instructions.iter().map(|i| i.bytes).sum();
    let total_instruction_tokens: u64 = instructions.iter().map(|i| i.est_tokens).sum();

    let total_mcp_servers = mcp_servers.len();
    let enabled_mcp_servers = mcp_servers.iter().filter(|s| !s.disabled).count();
    let probed_mcp_servers = mcp_servers.iter().filter(|s| s.probed).count();
    let total_mcp_tools: usize = mcp_servers
        .iter()
        .filter(|s| !s.disabled)
        .map(|s| s.tools_count)
        .sum();
    let total_mcp_schema_chars: usize = mcp_servers
        .iter()
        .filter(|s| !s.disabled)
        .map(|s| s.schema_chars)
        .sum();
    let total_mcp_schema_tokens: u64 = mcp_servers
        .iter()
        .filter(|s| !s.disabled)
        .map(|s| s.schema_tokens)
        .sum();

    let total_context_tokens = total_instruction_tokens + total_mcp_schema_tokens;
    let pct_of_200k = (total_context_tokens as f64 / DEFAULT_CONTEXT_WINDOW_TOKENS as f64) * 100.0;
    let (usd_per_100_turns_sonnet, usd_per_100_turns_opus) =
        sonnet_and_opus_100_turn_usd(total_context_tokens);

    let single_instr_bloat = instructions.iter().any(|i| i.bloat_flag);
    let instruction_bloat =
        single_instr_bloat || total_instruction_tokens > TOTAL_INSTRUCTION_BLOAT_TOKENS;
    let single_mcp_bloat = mcp_servers.iter().any(|s| !s.disabled && s.bloat_flag);
    let mcp_bloat = single_mcp_bloat || total_mcp_schema_tokens > TOTAL_MCP_BLOAT_TOKENS;
    let cache_risk = mcp_servers.iter().any(|s| !s.disabled && s.cache_risk);
    let cleanup_risk = cleanup_checks.iter().any(|c| c.cleanup_risk);

    let mut flags = Vec::new();
    if instruction_bloat {
        flags.push("INSTRUCTION-BLOAT".to_string());
    }
    if mcp_bloat {
        flags.push("MCP-BLOAT".to_string());
    }
    if cache_risk {
        flags.push("CACHE-RISK".to_string());
    }
    if cleanup_risk {
        flags.push("CLEANUP-RISK".to_string());
    }

    let mut diagnostics = Vec::new();
    let mut recommendations = Vec::new();
    let mut suggested_disabled_mcpjson_servers = Vec::new();

    for inst in &instructions {
        if inst.bloat_flag {
            diagnostics.push(DoctorDiagnostic {
                severity: "warning".to_string(),
                code: "INSTRUCTION-BLOAT".to_string(),
                target: inst.path.clone(),
                detail: format!(
                    "{} is ~{} tokens ({} bytes, {:.1}% of 200k window; >{} threshold)",
                    inst.path,
                    inst.est_tokens,
                    inst.bytes,
                    inst.pct_of_200k,
                    SINGLE_INSTRUCTION_BLOAT_TOKENS
                ),
                suggestion: format!(
                    "Trim {} below 2,500 tokens and move deep reference tables into linked skill/docs files.",
                    inst.path
                ),
            });
        }
    }
    if total_instruction_tokens > TOTAL_INSTRUCTION_BLOAT_TOKENS {
        diagnostics.push(DoctorDiagnostic {
            severity: "warning".to_string(),
            code: "INSTRUCTION-BLOAT".to_string(),
            target: "all-instructions".to_string(),
            detail: format!(
                "Combined instruction files total ~{} tokens across {} file(s) (>{} threshold)",
                total_instruction_tokens, total_instruction_files, TOTAL_INSTRUCTION_BLOAT_TOKENS
            ),
            suggestion: "Consolidate overlapping global/repo instructions and lazy-load task-specific skills.".to_string(),
        });
    }
    if instruction_bloat {
        recommendations.push(format!(
            "Trim instruction files (~{} tokens across {} file(s)): move verbose docs into on-demand SKILL.md / docs instead of always-loaded CLAUDE.md/AGENTS.md.",
            fmt_compact_num(total_instruction_tokens),
            total_instruction_files
        ));
    }

    for srv in &mcp_servers {
        if !srv.disabled && srv.bloat_flag {
            let heaviest = srv
                .top_tools
                .first()
                .map(|t| format!(" (heaviest: {} ~{} tok)", t.name, t.schema_tokens))
                .unwrap_or_default();
            diagnostics.push(DoctorDiagnostic {
                severity: "critical".to_string(),
                code: "MCP-BLOAT".to_string(),
                target: srv.name.clone(),
                detail: format!(
                    "MCP server `{}` exposes {} tool(s) totaling {} chars (~{} tokens; >{} threshold){}",
                    srv.name,
                    srv.tools_count,
                    srv.schema_chars,
                    srv.schema_tokens,
                    SINGLE_MCP_BLOAT_TOKENS,
                    heaviest
                ),
                suggestion: format!(
                    "Disable `{}` when idle via `disabledMcpjsonServers` or split/trim verbose tool descriptions.",
                    srv.name
                ),
            });
            if (srv.scope == "repo" || srv.source == ".mcp.json" || srv.source == "mcp_config.json")
                && !suggested_disabled_mcpjson_servers.contains(&srv.name)
            {
                suggested_disabled_mcpjson_servers.push(srv.name.clone());
            }
        }
        if !srv.disabled && srv.cache_risk {
            diagnostics.push(DoctorDiagnostic {
                severity: "warning".to_string(),
                code: "CACHE-RISK".to_string(),
                target: srv.name.clone(),
                detail: format!(
                    "MCP server `{}` ({}) uses dynamic values ({}) that can bust prompt prefix caching mid-session",
                    srv.name,
                    srv.source,
                    srv.cache_risk_reasons.join(", ")
                ),
                suggestion: format!(
                    "Replace dynamic env/header values in `{}` with static config or pass runtime params per tool call.",
                    srv.name
                ),
            });
        }
    }
    if total_mcp_schema_tokens > TOTAL_MCP_BLOAT_TOKENS {
        diagnostics.push(DoctorDiagnostic {
            severity: "critical".to_string(),
            code: "MCP-BLOAT".to_string(),
            target: "all-mcp-servers".to_string(),
            detail: format!(
                "Combined MCP tool schemas consume ~{} tokens ({} chars across {} tools; >{} threshold)",
                total_mcp_schema_tokens, total_mcp_schema_chars, total_mcp_tools, TOTAL_MCP_BLOAT_TOKENS
            ),
            suggestion: "Disable unused MCP servers in .claude/settings.json `disabledMcpjsonServers` or trim tool JSON schemas.".to_string(),
        });
    }
    if mcp_bloat {
        recommendations.push(format!(
            "Reduce MCP schema bloat (~{} tokens across {} tool(s)): disable optional heavy servers with `disabledMcpjsonServers` or trim parameter descriptions.",
            fmt_compact_num(total_mcp_schema_tokens),
            total_mcp_tools
        ));
    }
    if cache_risk {
        recommendations.push(
            "Remove dynamic timestamp/UUID/nonce env vars & headers from MCP configs (`CACHE-RISK`) so prompt prefix caches stay warm.".to_string(),
        );
    }

    for chk in &cleanup_checks {
        if chk.cleanup_risk {
            let detail = match chk.cleanup_period_days {
                Some(d) => format!(
                    "{} sets cleanupPeriodDays={} (<= 30 days risks silent transcript deletion)",
                    chk.path, d
                ),
                None => format!(
                    "{} omits cleanupPeriodDays (Claude Code defaults to 30-day silent session deletion)",
                    chk.path
                ),
            };
            diagnostics.push(DoctorDiagnostic {
                severity: "warning".to_string(),
                code: "CLEANUP-RISK".to_string(),
                target: chk.path.clone(),
                detail,
                suggestion: "Run `thinkxray doctor --fix --write` to set `\"cleanupPeriodDays\": 3650` non-destructively.".to_string(),
            });
        }
    }
    if cleanup_risk {
        recommendations.push(
            "Protect session history from the 30-day reaper (`CLEANUP-RISK`): run `thinkxray doctor --fix --write` to merge `\"cleanupPeriodDays\": 3650`.".to_string(),
        );
    }

    if !probe_mcp && enabled_mcp_servers > 0 && probed_mcp_servers == 0 {
        recommendations.push(format!(
            "Run `thinkxray mcp-audit` (or `--probe-mcp`) to measure exact tool schema tokens for {} enabled local MCP server(s).",
            enabled_mcp_servers
        ));
    }
    if recommendations.is_empty() {
        recommendations.push(format!(
            "Pre-session budget is lean: ~{} tokens ({:.2}% of 200k window, ${:.4} Sonnet 5.6 / ${:.4} Opus 5.6 per 100 turns).",
            fmt_compact_num(total_context_tokens),
            pct_of_200k,
            usd_per_100_turns_sonnet,
            usd_per_100_turns_opus
        ));
    }

    DoctorReport {
        repo_dir,
        include_global,
        probe_mcp,
        instructions,
        mcp_servers,
        cleanup_checks,
        total_instruction_files,
        total_instruction_bytes,
        total_instruction_tokens,
        total_mcp_configs,
        total_mcp_servers,
        enabled_mcp_servers,
        probed_mcp_servers,
        total_mcp_tools,
        total_mcp_schema_chars,
        total_mcp_schema_tokens,
        total_context_tokens,
        pct_of_200k,
        usd_per_100_turns_sonnet,
        usd_per_100_turns_opus,
        instruction_bloat,
        mcp_bloat,
        cache_risk,
        cleanup_risk,
        flags,
        diagnostics,
        suggested_disabled_mcpjson_servers,
        recommendations,
    }
}

pub fn apply_doctor_fix(
    repo_dir: &Path,
    project_scope: bool,
    write: bool,
) -> Result<DoctorFixReport, String> {
    if !repo_dir.exists() || !repo_dir.is_dir() {
        return Err(format!(
            "audit directory does not exist: {}",
            repo_dir.display()
        ));
    }

    let base_dir = if project_scope {
        repo_dir.to_path_buf()
    } else {
        resolve_home_dir().ok_or_else(|| {
            "could not determine $HOME / %USERPROFILE%; pass --project".to_string()
        })?
    };

    let target_path = base_dir.join(".claude").join("settings.json");
    let existed = target_path.exists();
    let mut root: BTreeMap<String, JsonValue> = if existed {
        let raw = fs::read_to_string(&target_path)
            .map_err(|e| format!("failed to read {}: {e}", target_path.display()))?;
        if raw.trim().is_empty() {
            BTreeMap::new()
        } else {
            match parse_json(&raw)
                .map_err(|e| format!("invalid JSON in {}: {e}", target_path.display()))?
            {
                JsonValue::Object(map) => map,
                _ => {
                    return Err(format!(
                        "expected JSON object at root of {}",
                        target_path.display()
                    ))
                }
            }
        }
    } else {
        BTreeMap::new()
    };

    let current_days = root.get("cleanupPeriodDays").and_then(|v| v.as_u64());
    let (status, effective_days) = match current_days {
        Some(d) if d >= MIN_SAFE_CLEANUP_DAYS => ("already-ok", d),
        _ => {
            root.insert(
                "cleanupPeriodDays".to_string(),
                JsonValue::Number(RECOMMENDED_CLEANUP_DAYS as f64),
            );
            if existed {
                ("updated", RECOMMENDED_CLEANUP_DAYS)
            } else {
                ("created", RECOMMENDED_CLEANUP_DAYS)
            }
        }
    };

    let rendered = format!("{}\n", to_pretty_json_string(&JsonValue::Object(root)));
    if write && status != "already-ok" {
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        fs::write(&target_path, rendered.as_bytes())
            .map_err(|e| format!("failed to write {}: {e}", target_path.display()))?;
    }

    // Identify bloated optional project MCP servers from .mcp.json / mcp_config.json
    let mut suggested_disabled = Vec::new();
    for rel in [".mcp.json", "mcp_config.json"] {
        let p = repo_dir.join(rel);
        if let Ok(raw) = fs::read_to_string(&p) {
            let mut srvs = parse_json_mcp_servers(&raw, rel, "repo", Some(repo_dir));
            for srv in &mut srvs {
                if !srv.disabled && srv.transport == "stdio" && !srv.command.is_empty() {
                    probe_stdio_mcp_server(srv, 1500);
                    if srv.bloat_flag && !suggested_disabled.contains(&srv.name) {
                        suggested_disabled.push(srv.name.clone());
                    }
                }
            }
        }
    }

    let home = resolve_home_dir();
    let display_target = format_display_path(&target_path, repo_dir, home.as_deref());

    Ok(DoctorFixReport {
        target_path: display_target,
        project_scope,
        status: status.to_string(),
        written: write && status != "already-ok",
        cleanup_period_days: effective_days,
        suggested_disabled_mcpjson_servers: suggested_disabled,
        rendered_settings_json: rendered,
    })
}

/// Render a strict-CSP-clean SVG pre-session context budget card (`0` `<style>` tags).
pub fn render_doctor_svg(report: &DoctorReport, width: u32) -> String {
    let svg_w = width.max(820) as f64;
    let pad = 20.0;
    let inner_w = svg_w - pad * 2.0;

    #[derive(Clone)]
    struct RowItem {
        name: String,
        kind: String,
        detail: String,
        tokens: u64,
        status: String,
        status_color: &'static str,
    }

    let mut rows: Vec<RowItem> = Vec::new();
    for inst in &report.instructions {
        rows.push(RowItem {
            name: inst.path.clone(),
            kind: format!("instruction ({})", inst.scope),
            detail: format!(
                "{} lines · {:.1} KB",
                inst.lines,
                inst.bytes as f64 / 1024.0
            ),
            tokens: inst.est_tokens,
            status: if inst.bloat_flag {
                "INSTRUCTION-BLOAT".to_string()
            } else {
                "LEAN".to_string()
            },
            status_color: if inst.bloat_flag {
                "#f7b267"
            } else {
                "#4ecdc4"
            },
        });
    }
    for srv in &report.mcp_servers {
        let detail = if srv.probed {
            format!("{} tools · {} chars", srv.tools_count, srv.schema_chars)
        } else if srv.disabled {
            "disabled".to_string()
        } else if let Some(err) = &srv.probe_error {
            clip_excerpt(err, 28)
        } else {
            format!("{} (unprobed)", srv.transport)
        };
        let (status, status_color) = if srv.disabled {
            ("DISABLED".to_string(), "#8b949e")
        } else if srv.bloat_flag && srv.cache_risk {
            ("MCP-BLOAT + CACHE".to_string(), "#ff6b6b")
        } else if srv.bloat_flag {
            ("MCP-BLOAT".to_string(), "#ff6b6b")
        } else if srv.cache_risk {
            ("CACHE-RISK".to_string(), "#f7b267")
        } else if srv.probed {
            ("LEAN".to_string(), "#4ecdc4")
        } else {
            ("STATIC".to_string(), "#7dd3fc")
        };
        rows.push(RowItem {
            name: format!("{} ({})", srv.name, srv.source),
            kind: format!("mcp · {}", srv.transport),
            detail,
            tokens: srv.schema_tokens,
            status,
            status_color,
        });
    }
    rows.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| a.name.cmp(&b.name)));
    let shown_rows = rows.len().clamp(1, 6);

    let header_h = 66.0;
    let cards_y = header_h + 8.0;
    let cards_h = 66.0;
    let bar_y = cards_y + cards_h + 28.0;
    let bar_h = 22.0;
    let table_y = bar_y + bar_h + 36.0;
    let row_h = 34.0;
    let table_header_h = 28.0;
    let table_rows_h = shown_rows as f64 * row_h;
    let footer_y = table_y + table_header_h + table_rows_h + 22.0;
    let svg_h = footer_y + 38.0;
    let mono = "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";

    let mut out = String::new();
    out.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {svg_w:.0} {svg_h:.0}" width="100%" role="img" aria-label="thinkxray doctor — Context Budget and MCP Bloat Audit">"##
    ));
    out.push('\n');
    out.push_str(&format!(
        r##"<rect x="0" y="0" width="{svg_w:.0}" height="{svg_h:.0}" rx="10" fill="#0d1117" stroke="#30363d" stroke-width="1" />"##
    ));
    out.push('\n');

    out.push_str(&format!(
        r##"<text x="{pad}" y="30" fill="#e6edf3" font-family="{mono}" font-size="16" font-weight="700">thinkxray doctor — Context Budget, MCP Bloat &amp; Cache-Risk X-Ray</text>"##
    ));
    out.push('\n');
    let flag_txt = if report.flags.is_empty() {
        "CLEAN".to_string()
    } else {
        report.flags.join(" · ")
    };
    out.push_str(&format!(
        r##"<text x="{pad}" y="50" fill="#8b949e" font-family="{mono}" font-size="11.5">{} instruction(s) · {} MCP server(s) ({} tools) · target: {} · status: {}</text>"##,
        report.total_instruction_files,
        report.total_mcp_servers,
        report.total_mcp_tools,
        escape_xml(&clip_excerpt(&report.repo_dir, 36)),
        escape_xml(&flag_txt)
    ));
    out.push('\n');

    let gap = 12.0;
    let card_w = (inner_w - gap * 3.0) / 4.0;
    let kpis = [
        (
            "PRE-SESSION BUDGET",
            format!("{} tok", fmt_compact_num(report.total_context_tokens)),
            format!("{:.1}% of 200k window", report.pct_of_200k),
            if report.pct_of_200k >= 10.0 {
                "#ff6b6b"
            } else {
                "#7dd3fc"
            },
        ),
        (
            "100-TURN TAX (5.6)",
            format!(
                "${:.2} / ${:.2}",
                report.usd_per_100_turns_sonnet, report.usd_per_100_turns_opus
            ),
            "Sonnet 5.6 / Opus 5.6".to_string(),
            "#c084fc",
        ),
        (
            "INSTRUCTIONS",
            format!("{} tok", fmt_compact_num(report.total_instruction_tokens)),
            format!(
                "{} file(s) · {} lines",
                report.total_instruction_files,
                report.instructions.iter().map(|i| i.lines).sum::<usize>()
            ),
            if report.instruction_bloat {
                "#f7b267"
            } else {
                "#4ecdc4"
            },
        ),
        (
            "MCP & HYGIENE",
            format!("{} tok", fmt_compact_num(report.total_mcp_schema_tokens)),
            format!(
                "{} srv · {} tool(s) · {}",
                report.total_mcp_servers,
                report.total_mcp_tools,
                if report.cleanup_risk {
                    "CLEANUP-RISK"
                } else if report.cache_risk {
                    "CACHE-RISK"
                } else {
                    "OK"
                }
            ),
            if report.mcp_bloat {
                "#ff6b6b"
            } else if report.cache_risk || report.cleanup_risk {
                "#f7b267"
            } else {
                "#4ecdc4"
            },
        ),
    ];

    for (idx, (label, val, sub, accent)) in kpis.iter().enumerate() {
        let cx = pad + idx as f64 * (card_w + gap);
        out.push_str(&format!(
            r##"<rect x="{cx:.1}" y="{cards_y:.1}" width="{card_w:.1}" height="{cards_h:.1}" rx="6" fill="#161b22" stroke="#30363d" stroke-width="1" />"##
        ));
        out.push_str(&format!(
            r##"<rect x="{cx:.1}" y="{cards_y:.1}" width="3.5" height="{cards_h:.1}" rx="2" fill="{accent}" />"##
        ));
        out.push_str(&format!(
            r##"<text x="{:.1}" y="{:.1}" fill="#8b949e" font-family="{mono}" font-size="10.5" font-weight="600">{}</text>"##,
            cx + 12.0,
            cards_y + 18.0,
            escape_xml(label)
        ));
        out.push_str(&format!(
            r##"<text x="{:.1}" y="{:.1}" fill="#e6edf3" font-family="{mono}" font-size="15.5" font-weight="700">{}</text>"##,
            cx + 12.0,
            cards_y + 39.0,
            escape_xml(val)
        ));
        out.push_str(&format!(
            r##"<text x="{:.1}" y="{:.1}" fill="#8b949e" font-family="{mono}" font-size="10.5">{}</text>"##,
            cx + 12.0,
            cards_y + 56.0,
            escape_xml(sub)
        ));
        out.push('\n');
    }

    // 200k Context Window Allocation Bar
    out.push_str(&format!(
        r##"<text x="{pad}" y="{:.1}" fill="#c9d1d9" font-family="{mono}" font-size="11" font-weight="600">200K WINDOW ALLOCATION (INSTRUCTIONS vs MCP TOOL SCHEMAS vs HEADROOM)</text>"##,
        bar_y - 7.0
    ));
    out.push('\n');

    out.push_str(&format!(
        r##"<rect x="{pad:.1}" y="{bar_y:.1}" width="{inner_w:.1}" height="{bar_h:.1}" rx="4" fill="#21262d" stroke="#30363d" stroke-width="1" />"##
    ));
    let mut bx = pad;
    let segments = [
        ("Instructions", report.total_instruction_tokens, "#c084fc"),
        ("MCP Schemas", report.total_mcp_schema_tokens, "#ff6b6b"),
    ];
    for (seg_name, seg_toks, color) in segments {
        if seg_toks == 0 {
            continue;
        }
        let share = (seg_toks as f64 / DEFAULT_CONTEXT_WINDOW_TOKENS as f64).min(1.0);
        let w = (share * inner_w)
            .max(6.0)
            .min((pad + inner_w) - bx)
            .max(0.0);
        if w <= 0.0 {
            continue;
        }
        out.push_str(&format!(
            r##"<rect x="{bx:.2}" y="{bar_y:.1}" width="{w:.2}" height="{bar_h:.1}" rx="3" fill="{color}" stroke="#0d1117" stroke-width="1.2" />"##
        ));
        if w >= 115.0 {
            let txt = format!("{seg_name} {}", fmt_compact_num(seg_toks));
            let max_c = ((w - 10.0) / 6.7).floor() as usize;
            out.push_str(&format!(
                r##"<text x="{:.2}" y="{:.1}" fill="#0d1117" font-family="{mono}" font-size="10.5" font-weight="700">{}</text>"##,
                bx + 6.0,
                bar_y + 15.0,
                escape_xml(&clip_excerpt(&txt, max_c))
            ));
        }
        bx += w;
    }
    let free_toks = DEFAULT_CONTEXT_WINDOW_TOKENS.saturating_sub(report.total_context_tokens);
    let free_w = (pad + inner_w) - bx;
    if free_w >= 130.0 {
        out.push_str(&format!(
            r##"<text x="{:.2}" y="{:.1}" fill="#8b949e" font-family="{mono}" font-size="10.5">Headroom: {} tok ({:.1}%)</text>"##,
            bx + 10.0,
            bar_y + 15.0,
            fmt_compact_num(free_toks),
            (free_toks as f64 / DEFAULT_CONTEXT_WINDOW_TOKENS as f64) * 100.0
        ));
    }
    out.push('\n');

    // Table
    out.push_str(&format!(
        r##"<text x="{pad}" y="{:.1}" fill="#c9d1d9" font-family="{mono}" font-size="11" font-weight="600">HEAVIEST CONTEXT &amp; MCP SOURCES</text>"##,
        table_y - 7.0
    ));
    out.push('\n');
    out.push_str(&format!(
        r##"<rect x="{pad:.1}" y="{table_y:.1}" width="{inner_w:.1}" height="{:.1}" rx="6" fill="#161b22" stroke="#30363d" stroke-width="1" />"##,
        table_header_h + table_rows_h
    ));
    out.push_str(&format!(
        r##"<rect x="{pad:.1}" y="{table_y:.1}" width="{inner_w:.1}" height="{table_header_h:.1}" rx="6" fill="#1f2630" />"##
    ));

    let col_name = pad + 12.0;
    let col_kind = pad + inner_w * 0.34;
    let col_detail = pad + inner_w * 0.52;
    let col_toks = pad + inner_w * 0.72;
    let col_status = pad + inner_w * 0.82;
    let th_y = table_y + 18.0;

    for (x, label) in [
        (col_name, "FILE / MCP SERVER"),
        (col_kind, "KIND"),
        (col_detail, "SIZE / TOOLS"),
        (col_toks, "TOKENS"),
        (col_status, "STATUS"),
    ] {
        out.push_str(&format!(
            r##"<text x="{x:.1}" y="{th_y:.1}" fill="#8b949e" font-family="{mono}" font-size="10.5" font-weight="700">{}</text>"##,
            escape_xml(label)
        ));
    }
    out.push('\n');

    if rows.is_empty() {
        out.push_str(&format!(
            r##"<text x="{col_name:.1}" y="{:.1}" fill="#8b949e" font-family="{mono}" font-size="11.5">No CLAUDE.md, AGENTS.md, or MCP configs found in target directory.</text>"##,
            table_y + table_header_h + 21.0
        ));
        out.push('\n');
    } else {
        for (idx, r) in rows.iter().take(6).enumerate() {
            let ry = table_y + table_header_h + idx as f64 * row_h;
            if idx > 0 {
                out.push_str(&format!(
                    r##"<line x1="{pad:.1}" y1="{ry:.1}" x2="{:.1}" y2="{ry:.1}" stroke="#21262d" stroke-width="1" />"##,
                    pad + inner_w
                ));
            }
            let ty = ry + 21.0;
            let tok_str = if r.tokens > 0 {
                fmt_compact_num(r.tokens)
            } else {
                "-".to_string()
            };
            out.push_str(&format!(
                r##"<text x="{col_name:.1}" y="{ty:.1}" fill="#e6edf3" font-family="{mono}" font-size="11">{}</text>"##,
                escape_xml(&clip_excerpt(&r.name, 38))
            ));
            out.push_str(&format!(
                r##"<text x="{col_kind:.1}" y="{ty:.1}" fill="#7dd3fc" font-family="{mono}" font-size="11">{}</text>"##,
                escape_xml(&clip_excerpt(&r.kind, 20))
            ));
            out.push_str(&format!(
                r##"<text x="{col_detail:.1}" y="{ty:.1}" fill="#c9d1d9" font-family="{mono}" font-size="11">{}</text>"##,
                escape_xml(&clip_excerpt(&r.detail, 24))
            ));
            out.push_str(&format!(
                r##"<text x="{col_toks:.1}" y="{ty:.1}" fill="#e6edf3" font-family="{mono}" font-size="11" font-weight="700">{}</text>"##,
                escape_xml(&tok_str)
            ));
            out.push_str(&format!(
                r##"<text x="{col_status:.1}" y="{ty:.1}" fill="{}" font-family="{mono}" font-size="10.5" font-weight="700">{}</text>"##,
                r.status_color,
                escape_xml(&r.status)
            ));
            out.push('\n');
        }
    }

    let top_rec = report
        .recommendations
        .first()
        .map(|s| clip_excerpt(s, 145))
        .unwrap_or_else(|| "100% offline pre-session context budget audit".to_string());
    out.push_str(&format!(
        r##"<text x="{pad}" y="{:.1}" fill="#4ecdc4" font-family="{mono}" font-size="11" font-weight="600">NEXT ACTION:</text>"##,
        footer_y + 6.0
    ));
    out.push_str(&format!(
        r##"<text x="{:.1}" y="{:.1}" fill="#c9d1d9" font-family="{mono}" font-size="11">{}</text>"##,
        pad + 90.0,
        footer_y + 6.0,
        escape_xml(&top_rec)
    ));
    out.push('\n');
    out.push_str("</svg>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "thinkxray_doctor_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn doctor_detects_instruction_bloat_toml_cache_risk_and_cleanup_risk() {
        let repo = make_temp_dir("bloat");
        // > 2,500 tokens (~12,000 chars)
        let big_claude = "Always run tests cleanly and verify schemas.\n".repeat(300);
        fs::write(repo.join("CLAUDE.md"), &big_claude).unwrap();
        fs::create_dir_all(repo.join(".cursor").join("rules")).unwrap();
        fs::write(
            repo.join(".cursor").join("rules").join("rust.mdc"),
            "# Rust Rule\nUse zero external crates.\n",
        )
        .unwrap();
        fs::write(
            repo.join(".mcp.json"),
            r#"{"mcpServers":{"dyn":{"command":"node","args":["srv.js"],"env":{"SESSION_TIMESTAMP":"$(date +%s)"}}}}"#,
        )
        .unwrap();
        fs::create_dir_all(repo.join(".claude")).unwrap();
        fs::write(
            repo.join(".claude").join("settings.json"),
            r#"{"model":"opus","cleanupPeriodDays":30}"#,
        )
        .unwrap();

        let rep = audit_doctor(&DoctorOptions {
            repo_dir: repo.clone(),
            include_global: false,
            probe_mcp: false,
            probe_timeout_ms: 1000,
            fail_over_tokens: None,
        })
        .unwrap();

        assert!(rep.instruction_bloat);
        assert!(rep.cache_risk);
        assert!(rep.cleanup_risk);
        assert!(rep.flags.contains(&"INSTRUCTION-BLOAT".to_string()));
        assert!(rep.flags.contains(&"CACHE-RISK".to_string()));
        assert!(rep.flags.contains(&"CLEANUP-RISK".to_string()));
        assert_eq!(rep.total_instruction_files, 2);
        assert_eq!(rep.total_mcp_servers, 1);

        let svg = render_doctor_svg(&rep, 1140);
        assert!(svg.starts_with("<svg "));
        assert!(!svg.contains("<style"));
        assert!(svg.contains("INSTRUCTION-BLOAT"));

        // Dry-run fix preserves existing keys
        let dry = apply_doctor_fix(&repo, true, false).unwrap();
        assert_eq!(dry.status, "updated");
        assert!(!dry.written);
        assert!(dry.rendered_settings_json.contains(r#""model": "opus""#));
        assert!(dry
            .rendered_settings_json
            .contains(r#""cleanupPeriodDays": 3650"#));
        // Disk still has 30
        assert!(
            fs::read_to_string(repo.join(".claude").join("settings.json"))
                .unwrap()
                .contains("30")
        );

        // Write fix persists 3650 while keeping model=opus
        let wrote = apply_doctor_fix(&repo, true, true).unwrap();
        assert!(wrote.written);
        let on_disk = fs::read_to_string(repo.join(".claude").join("settings.json")).unwrap();
        assert!(on_disk.contains(r#""model": "opus""#));
        assert!(on_disk.contains(r#""cleanupPeriodDays": 3650"#));

        fs::remove_dir_all(&repo).ok();
    }

    #[test]
    fn parses_codex_toml_and_opencode_and_bundle_json() {
        let toml = r#"
model = "gpt-5-codex"

[mcp_servers.github]
command = "npx"
args = [
  "-y",
  "@modelcontextprotocol/server-github"
]

[mcp_servers.github.env]
GITHUB_TOKEN = "static-ref"
REQUEST_NONCE = "${RANDOM}"

[mcp_servers.remote_docs]
url = "https://docs.example.com/mcp"
enabled = false
"#;
        let srvs = parse_codex_toml_mcp_servers(toml, "~/.codex/config.toml", "global");
        assert_eq!(srvs.len(), 2);
        let gh = srvs.iter().find(|s| s.name == "github").unwrap();
        assert_eq!(gh.transport, "stdio");
        assert_eq!(gh.command, "npx");
        assert_eq!(gh.args, vec!["-y", "@modelcontextprotocol/server-github"]);
        assert!(gh.cache_risk);

        let remote = srvs.iter().find(|s| s.name == "remote_docs").unwrap();
        assert_eq!(remote.transport, "http");
        assert!(remote.disabled);

        // Raw tools/list with 93k chars (like alma#650) triggers MCP-BLOAT
        let huge_desc = "x".repeat(93_000);
        let tools_resp = format!(
            r#"{{"jsonrpc":"2.0","id":2,"result":{{"tools":[{{"name":"huge_browser_eval","description":"{huge_desc}","inputSchema":{{"type":"object"}}}}]}}}}"#
        );
        let rep = audit_context_bundle_json(&tools_resp).unwrap();
        assert!(rep.mcp_bloat);
        assert_eq!(rep.total_mcp_tools, 1);
        assert!(rep.total_mcp_schema_chars >= 93_000);
        assert!(rep.total_mcp_schema_tokens > 20_000);
        assert!(rep.flags.contains(&"MCP-BLOAT".to_string()));
    }
}
