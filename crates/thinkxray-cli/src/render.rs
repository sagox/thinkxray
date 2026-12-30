use thinkxray_core::doctor::{DoctorFixReport, DoctorReport};
use thinkxray_core::local_scan::{fmt_compact_num, ScanReport};
use thinkxray_core::model::{AnalysisReport, DiffReport};

pub fn render_scan_text(report: &ScanReport) -> String {
    let mut out = String::new();
    let waste_pct = if report.total_estimated_cost_usd > 0.0 {
        ((report.total_wasted_cost_usd / report.total_estimated_cost_usd) * 100.0).min(100.0)
    } else {
        0.0
    };

    out.push_str(&format!(
        "thinkxray scan — {} session(s) | est_cost: ${:.4} | avoidable_waste: ${:.4} ({:.1}%, ~{} tok) | dup_reads: {} | cache_drops: {} | loops: {}\n",
        report.sessions_scanned,
        report.total_estimated_cost_usd,
        report.total_wasted_cost_usd,
        waste_pct,
        fmt_compact_num(report.total_wasted_tokens),
        report.total_duplicate_reads,
        report.sessions_with_cache_collapse,
        report.sessions_with_loops
    ));
    out.push_str(&format!(
        "Tokens: total={} (in={} | out={} | cache_read={} | cache_write={} | thinking={} [{:.1}% share, {:.1}% cache hit])\n",
        fmt_compact_num(report.total_tokens),
        fmt_compact_num(report.total_input_tokens),
        fmt_compact_num(report.total_output_tokens),
        fmt_compact_num(report.total_cache_read_tokens),
        fmt_compact_num(report.total_cache_write_tokens),
        fmt_compact_num(report.total_thinking_tokens),
        report.avg_thinking_share_pct,
        report.avg_cache_hit_pct
    ));
    if !report.scanned_roots.is_empty() {
        out.push_str(&format!(
            "Scanned roots ({}): {}\n",
            report.agent_filter.as_str(),
            report.scanned_roots.join(", ")
        ));
    }

    if !report.by_agent.is_empty() {
        out.push_str("\nBy Agent:\n");
        for ab in &report.by_agent {
            out.push_str(&format!(
                "  {:<20} sessions={:<3} tokens={:<8} think={:<7} cost=${:<7.4} waste=${:<7.4} dups={} cache_drops={} loops={}\n",
                ab.agent.display_name(),
                ab.sessions,
                fmt_compact_num(ab.total_tokens),
                fmt_compact_num(ab.thinking_tokens),
                ab.estimated_cost_usd,
                ab.estimated_wasted_cost_usd,
                ab.duplicate_reads,
                ab.cache_collapse_sessions,
                ab.loop_sessions
            ));
        }
    }

    if !report.top_sessions.is_empty() {
        out.push_str("\nTop Token-Burning & Wasteful Sessions:\n");
        for (idx, s) in report.top_sessions.iter().enumerate() {
            let flags = if s.waste_flags.is_empty() {
                "CLEAN".to_string()
            } else {
                s.waste_flags.join(" ")
            };
            out.push_str(&format!(
                "  #{:<2} [{}] {}/{} | {} | {} tok (think {:.1}%) | cache {:.0}% | dup_reads={} | tax={:.1}% | ${:.4} (waste ${:.4}) | {}\n",
                idx + 1,
                s.agent.as_str(),
                s.project,
                s.session_id,
                s.model,
                fmt_compact_num(s.total_tokens),
                s.thinking_share_pct,
                s.cache_hit_pct,
                s.duplicate_reads_count,
                s.overthinking_tax_pct,
                s.estimated_cost_usd,
                s.estimated_wasted_cost_usd,
                flags
            ));
        }
    }

    if !report.duplicate_read_hotspots.is_empty() {
        out.push_str(
            "\nBlind / Duplicate File Read Hotspots (re-read without intervening edit):\n",
        );
        for h in &report.duplicate_read_hotspots {
            out.push_str(&format!(
                "  - {} ({}x extra reads, ~{} wasted tokens)\n",
                h.path,
                h.extra_reads,
                fmt_compact_num(h.est_tokens)
            ));
        }
    }

    if !report.recommendations.is_empty() {
        out.push_str("\nRecommendations:\n");
        for r in &report.recommendations {
            out.push_str(&format!("  - {r}\n"));
        }
    }
    out
}

pub fn render_scan_markdown(report: &ScanReport) -> String {
    let mut out = String::new();
    let waste_pct = if report.total_estimated_cost_usd > 0.0 {
        ((report.total_wasted_cost_usd / report.total_estimated_cost_usd) * 100.0).min(100.0)
    } else {
        0.0
    };

    out.push_str("## thinkxray scan — Local Coding-Agent X-Ray\n\n");
    out.push_str("| Metric | Value |\n|---|---|\n");
    out.push_str(&format!(
        "| Sessions Scanned | {} (filter: `{}`) |\n",
        report.sessions_scanned,
        report.agent_filter.as_str()
    ));
    out.push_str(&format!(
        "| Total Tokens | {} (`in`: {}, `out`: {}, `cache_read`: {}, `thinking`: {} [{:.1}%]) |\n",
        fmt_compact_num(report.total_tokens),
        fmt_compact_num(report.total_input_tokens),
        fmt_compact_num(report.total_output_tokens),
        fmt_compact_num(report.total_cache_read_tokens),
        fmt_compact_num(report.total_thinking_tokens),
        report.avg_thinking_share_pct
    ));
    out.push_str(&format!(
        "| Estimated API Cost | **${:.4}** |\n",
        report.total_estimated_cost_usd
    ));
    out.push_str(&format!(
        "| Avoidable Waste | **${:.4}** ({:.1}%, ~{} tokens) |\n",
        report.total_wasted_cost_usd,
        waste_pct,
        fmt_compact_num(report.total_wasted_tokens)
    ));
    out.push_str(&format!(
        "| Blind Duplicate File Reads | {} |\n",
        report.total_duplicate_reads
    ));
    out.push_str(&format!(
        "| Prefix-Cache Collapses | {} session(s) (~{} re-prefill tokens) |\n",
        report.sessions_with_cache_collapse,
        fmt_compact_num(report.total_cache_collapse_tokens)
    ));
    out.push_str(&format!(
        "| Sessions with Loops / Grounding Issues | {} loops / {} grounding |\n\n",
        report.sessions_with_loops, report.sessions_with_grounding_mismatches
    ));

    if !report.by_agent.is_empty() {
        out.push_str("### By Agent\n\n");
        out.push_str("| Agent | Sessions | Tokens | Thinking | Est. Cost | Waste | Dup Reads | Loops |\n|---|---:|---:|---:|---:|---:|---:|---:|\n");
        for ab in &report.by_agent {
            out.push_str(&format!(
                "| {} | {} | {} | {} | ${:.4} | ${:.4} | {} | {} |\n",
                ab.agent.display_name(),
                ab.sessions,
                fmt_compact_num(ab.total_tokens),
                fmt_compact_num(ab.thinking_tokens),
                ab.estimated_cost_usd,
                ab.estimated_wasted_cost_usd,
                ab.duplicate_reads,
                ab.loop_sessions
            ));
        }
        out.push('\n');
    }

    if !report.top_sessions.is_empty() {
        out.push_str("### Top Token-Burning & Wasteful Sessions\n\n");
        out.push_str("| # | Agent | Project / Session | Model | Tokens (Think%) | Dup Reads | Est. Cost | Flags |\n|---:|---|---|---|---:|---:|---:|---|\n");
        for (idx, s) in report.top_sessions.iter().enumerate() {
            let flags = if s.waste_flags.is_empty() {
                "CLEAN".to_string()
            } else {
                s.waste_flags.join(", ")
            };
            out.push_str(&format!(
                "| {} | {} | `{}/{}` | `{}` | {} ({:.1}%) | {} | ${:.4} | {} |\n",
                idx + 1,
                s.agent.as_str(),
                s.project,
                s.session_id,
                s.model,
                fmt_compact_num(s.total_tokens),
                s.thinking_share_pct,
                s.duplicate_reads_count,
                s.estimated_cost_usd,
                flags
            ));
        }
        out.push('\n');
    }

    if !report.duplicate_read_hotspots.is_empty() {
        out.push_str("### Blind / Duplicate File Read Hotspots\n\n");
        for h in &report.duplicate_read_hotspots {
            out.push_str(&format!(
                "- `{}`: {}x extra reads (~{} wasted tokens)\n",
                h.path,
                h.extra_reads,
                fmt_compact_num(h.est_tokens)
            ));
        }
        out.push('\n');
    }

    if !report.recommendations.is_empty() {
        out.push_str("### Recommendations\n\n");
        for r in &report.recommendations {
            out.push_str(&format!("- {r}\n"));
        }
    }
    out
}

pub fn render_analysis_text(report: &AnalysisReport, share_url: Option<&str>) -> String {
    let mut out = String::new();
    let conv = match report.first_convergence_step {
        Some(idx) => format!("step {}/{}", idx + 1, report.step_count),
        None => "n/a".to_string(),
    };
    out.push_str(&format!(
        "thinkxray — {} | est_think_tokens: {} | overthinking_tax: {:.1}% (~{} wasted) | backtracks: {} | loop: {}\n",
        report.format.display_name(),
        report.est_think_tokens,
        report.overthinking_tax_pct,
        report.wasted_tokens,
        report.backtrack_count,
        if report.loop_detected {
            format!("YES ({}x)", report.max_loop_repeats)
        } else {
            "no".to_string()
        }
    ));
    out.push_str(&format!(
        "Answer est_tokens: {} | First convergence: {} | Tool calls/results: {}/{} | Grounding mismatches: {}\n",
        report.est_answer_tokens,
        conv,
        report.tool_calls_count,
        report.tool_results_count,
        report.grounding_mismatches_count
    ));
    out.push_str(&format!(
        "Phase Mix (est tokens): Hypothesis={} | Verification={} | Backtrack={} | Oscillation={} | Synthesis={}\n",
        report.phases.hypothesis_tokens,
        report.phases.verification_tokens,
        report.phases.backtrack_tokens,
        report.phases.oscillation_tokens,
        report.phases.synthesis_tokens
    ));

    if !report.steps.is_empty() {
        out.push_str("\nSteps:\n");
        for step in &report.steps {
            let markers = if step.markers.is_empty() {
                String::new()
            } else {
                format!(" [{}]", step.markers.join(", "))
            };
            let conv_tag = if report.first_convergence_step == Some(step.index) {
                " *CONVERGED*"
            } else if step.is_post_convergence {
                " ~post-conv~"
            } else {
                ""
            };
            out.push_str(&format!(
                "  #{:<2} {:<12} ~{:>4} tok  {}{}{}\n",
                step.index + 1,
                step.phase.label(),
                step.est_tokens,
                step.excerpt,
                markers,
                conv_tag
            ));
        }
    }

    if !report.loops.is_empty() {
        out.push_str("\nDetected Loops:\n");
        for l in &report.loops {
            let steps: Vec<String> = l
                .step_indices
                .iter()
                .map(|i| format!("#{}", i + 1))
                .collect();
            out.push_str(&format!(
                "  - {}x repeats across [{}] (~{} wasted tokens): \"{}\"\n",
                l.repeats,
                steps.join(", "),
                l.wasted_tokens,
                l.pattern
            ));
        }
    }

    if !report.grounding_mismatches.is_empty() {
        out.push_str("\nTool-Output Grounding Mismatches:\n");
        for g in &report.grounding_mismatches {
            out.push_str(&format!(
                "  [{}] {}: {}\n    Evidence: {}\n",
                g.severity.as_str().to_uppercase(),
                g.kind,
                g.detail,
                g.evidence
            ));
        }
    }

    if !report.diagnostics.is_empty() {
        out.push_str("\nDiagnostics:\n");
        for d in &report.diagnostics {
            out.push_str(&format!(
                "  [{}] {}\n",
                d.severity.as_str().to_uppercase(),
                d.title
            ));
            out.push_str(&format!("         {}\n", d.detail));
            if let Some(sug) = &d.suggestion {
                out.push_str(&format!("         Fix: {sug}\n"));
            }
        }
    }

    if let Some(url) = share_url {
        out.push_str(&format!("\nShareable #trace= URL:\n  {url}\n"));
    }
    out
}

pub fn render_analysis_markdown(report: &AnalysisReport, share_url: Option<&str>) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "### thinkxray Report ({})\n\n",
        report.format.display_name()
    ));
    out.push_str("| Metric | Value |\n|---|---|\n");
    out.push_str(&format!(
        "| Est. Think Tokens | {} |\n",
        report.est_think_tokens
    ));
    out.push_str(&format!(
        "| Overthinking Tax | {:.1}% (~{} wasted tokens) |\n",
        report.overthinking_tax_pct, report.wasted_tokens
    ));
    out.push_str(&format!("| Backtracks | {} |\n", report.backtrack_count));
    out.push_str(&format!(
        "| Loop Detected | {} |\n",
        if report.loop_detected {
            format!("YES ({}x repeats)", report.max_loop_repeats)
        } else {
            "No".to_string()
        }
    ));
    out.push_str(&format!(
        "| Tool Grounding Mismatches | {} |\n",
        report.grounding_mismatches_count
    ));
    out.push_str(&format!(
        "| Unclosed `<think>` | {} |\n\n",
        if report.unclosed_think { "Yes" } else { "No" }
    ));

    if !report.grounding_mismatches.is_empty() {
        out.push_str("#### Tool-Output Grounding Mismatches\n\n");
        for g in &report.grounding_mismatches {
            out.push_str(&format!(
                "- **[{}]** `{}`: {} (`{}`)\n",
                g.severity.as_str().to_uppercase(),
                g.kind,
                g.detail,
                g.evidence
            ));
        }
        out.push('\n');
    }

    if !report.diagnostics.is_empty() {
        out.push_str("#### Diagnostics\n\n");
        for d in &report.diagnostics {
            out.push_str(&format!(
                "- **[{}]** {} — {}\n",
                d.severity.as_str().to_uppercase(),
                d.title,
                d.detail
            ));
        }
        out.push('\n');
    }

    if let Some(url) = share_url {
        out.push_str(&format!("[Open zero-upload trace timeline]({url})\n"));
    }
    out
}

pub fn render_diff_text(diff: &DiffReport, share_url: Option<&str>) -> String {
    let mut out = String::new();
    out.push_str(&format!("thinkxray diff — {}\n", diff.summary));
    out.push_str(&format!(
        "  Est Think Tokens : {} -> {} ({:+} / {:+.1}%)\n",
        diff.before_est_think_tokens,
        diff.after_est_think_tokens,
        diff.token_delta,
        diff.token_delta_pct
    ));
    out.push_str(&format!(
        "  Overthinking Tax : {:.1}% -> {:.1}% ({:+.1} pp)\n",
        diff.before_tax_pct, diff.after_tax_pct, diff.tax_delta_pct
    ));
    out.push_str(&format!(
        "  Backtracks       : {} -> {} ({:+})\n",
        diff.before_backtracks, diff.after_backtracks, diff.backtrack_delta
    ));
    out.push_str(&format!(
        "  Loop Detected    : {} -> {}\n",
        diff.before_loop_detected, diff.after_loop_detected
    ));
    out.push_str(&format!(
        "  Grounding Issues : {} -> {} ({:+})\n",
        diff.before_grounding_mismatches, diff.after_grounding_mismatches, diff.grounding_delta
    ));
    if let Some(url) = share_url {
        out.push_str(&format!("\nShareable #trace= URL (after):\n  {url}\n"));
    }
    out
}

pub fn render_diff_markdown(diff: &DiffReport, share_url: Option<&str>) -> String {
    let mut out = String::new();
    out.push_str(&format!("### thinkxray Diff — {}\n\n", diff.summary));
    out.push_str("| Metric | Before | After | Delta |\n|---|---|---|---|\n");
    out.push_str(&format!(
        "| Est. Think Tokens | {} | {} | {:+} ({:+.1}%) |\n",
        diff.before_est_think_tokens,
        diff.after_est_think_tokens,
        diff.token_delta,
        diff.token_delta_pct
    ));
    out.push_str(&format!(
        "| Overthinking Tax | {:.1}% | {:.1}% | {:+.1} pp |\n",
        diff.before_tax_pct, diff.after_tax_pct, diff.tax_delta_pct
    ));
    out.push_str(&format!(
        "| Backtracks | {} | {} | {:+} |\n",
        diff.before_backtracks, diff.after_backtracks, diff.backtrack_delta
    ));
    out.push_str(&format!(
        "| Loop Detected | {} | {} | - |\n",
        diff.before_loop_detected, diff.after_loop_detected
    ));
    out.push_str(&format!(
        "| Grounding Mismatches | {} | {} | {:+} |\n\n",
        diff.before_grounding_mismatches, diff.after_grounding_mismatches, diff.grounding_delta
    ));
    if let Some(url) = share_url {
        out.push_str(&format!("[Open zero-upload trace timeline]({url})\n"));
    }
    out
}

pub fn render_doctor_text(report: &DoctorReport, fix: Option<&DoctorFixReport>) -> String {
    let mut out = String::new();
    let flag_str = if report.flags.is_empty() {
        "CLEAN".to_string()
    } else {
        report.flags.join(" ")
    };

    out.push_str(&format!(
        "thinkxray doctor — {} | context: {} tok ({:.2}% of 200k) | 100-turn cost: ${:.4} Sonnet 5.6 / ${:.4} Opus 5.6 | {}\n",
        report.repo_dir,
        fmt_compact_num(report.total_context_tokens),
        report.pct_of_200k,
        report.usd_per_100_turns_sonnet,
        report.usd_per_100_turns_opus,
        flag_str
    ));
    out.push_str(&format!(
        "Instructions: {} file(s), {} bytes, {} est tokens | MCP: {} config(s), {} server(s) ({} enabled, {} probed, {} tools, {} schema tokens)\n",
        report.total_instruction_files,
        report.total_instruction_bytes,
        fmt_compact_num(report.total_instruction_tokens),
        report.total_mcp_configs,
        report.total_mcp_servers,
        report.enabled_mcp_servers,
        report.probed_mcp_servers,
        report.total_mcp_tools,
        fmt_compact_num(report.total_mcp_schema_tokens)
    ));

    if !report.instructions.is_empty() {
        out.push_str("\nInstruction Files:\n");
        for inst in &report.instructions {
            let tag = if inst.bloat_flag {
                " [INSTRUCTION-BLOAT]"
            } else {
                ""
            };
            out.push_str(&format!(
                "  {:<32} [{:<6}] {:>6} B | {:>4} lines | {:>6} tok ({:.2}% 200k) | ${:.4}/100t Sonnet / ${:.4} Opus{}\n",
                inst.path,
                inst.scope,
                inst.bytes,
                inst.lines,
                fmt_compact_num(inst.est_tokens),
                inst.pct_of_200k,
                inst.usd_per_100_turns_sonnet,
                inst.usd_per_100_turns_opus,
                tag
            ));
        }
    }

    if !report.mcp_servers.is_empty() {
        out.push_str("\nMCP Servers:\n");
        for srv in &report.mcp_servers {
            let mut tags = Vec::new();
            if srv.disabled {
                tags.push("DISABLED");
            }
            if srv.bloat_flag {
                tags.push("MCP-BLOAT");
            }
            if srv.cache_risk {
                tags.push("CACHE-RISK");
            }
            let tag_txt = if tags.is_empty() {
                String::new()
            } else {
                format!(" [{}]", tags.join(", "))
            };
            let schema_txt = if srv.probed {
                format!(
                    "{} tools, {} chars, {} tok",
                    srv.tools_count,
                    srv.schema_chars,
                    fmt_compact_num(srv.schema_tokens)
                )
            } else if let Some(err) = &srv.probe_error {
                format!("probe error: {err}")
            } else {
                "unprobed (pass --probe-mcp)".to_string()
            };
            out.push_str(&format!(
                "  {:<20} ({:<24}) {:<5} | {}{}\n",
                srv.name, srv.source, srv.transport, schema_txt, tag_txt
            ));
            for tool in srv.top_tools.iter().take(4) {
                out.push_str(&format!(
                    "      - {:<28} {} chars (~{} tok)\n",
                    tool.name, tool.schema_chars, tool.schema_tokens
                ));
            }
        }
    }

    if !report.cleanup_checks.is_empty() {
        out.push_str("\nClaude Session Retention (cleanupPeriodDays):\n");
        for chk in &report.cleanup_checks {
            let val = match chk.cleanup_period_days {
                Some(d) => format!("{d} days"),
                None => "missing (defaults to 30 days)".to_string(),
            };
            let risk = if chk.cleanup_risk {
                " [CLEANUP-RISK]"
            } else {
                " [OK]"
            };
            out.push_str(&format!("  {:<28} {}{}\n", chk.path, val, risk));
        }
    }

    if !report.diagnostics.is_empty() {
        out.push_str("\nDiagnostics:\n");
        for d in &report.diagnostics {
            out.push_str(&format!(
                "  [{}] {} ({}) — {}\n      Fix: {}\n",
                d.severity.to_uppercase(),
                d.code,
                d.target,
                d.detail,
                d.suggestion
            ));
        }
    }

    if !report.recommendations.is_empty() {
        out.push_str("\nRecommendations:\n");
        for r in &report.recommendations {
            out.push_str(&format!("  - {r}\n"));
        }
    }

    if let Some(f) = fix {
        out.push_str(&format!(
            "\nFix ({}): {} -> {} (written={})\n",
            if f.project_scope { "project" } else { "global" },
            f.target_path,
            f.status,
            f.written
        ));
        if !f.suggested_disabled_mcpjson_servers.is_empty() {
            out.push_str(&format!(
                "  Suggested disabledMcpjsonServers: [{}]\n",
                f.suggested_disabled_mcpjson_servers.join(", ")
            ));
        }
        out.push_str(&format!("{}\n", f.rendered_settings_json.trim_end()));
    }
    out
}

pub fn render_doctor_markdown(report: &DoctorReport, fix: Option<&DoctorFixReport>) -> String {
    let mut out = String::new();
    let flag_str = if report.flags.is_empty() {
        "CLEAN".to_string()
    } else {
        report.flags.join(", ")
    };

    out.push_str("## thinkxray doctor — Pre-Session Context & MCP Audit\n\n");
    out.push_str("| Metric | Value |\n|---|---|\n");
    out.push_str(&format!("| Target | `{}` |\n", report.repo_dir));
    out.push_str(&format!(
        "| Pre-Session Context Tokens | **{}** ({:.2}% of 200k window) |\n",
        fmt_compact_num(report.total_context_tokens),
        report.pct_of_200k
    ));
    out.push_str(&format!(
        "| Overhead / 100 Turns | **${:.4}** (Sonnet 5.6) · **${:.4}** (Opus 5.6) |\n",
        report.usd_per_100_turns_sonnet, report.usd_per_100_turns_opus
    ));
    out.push_str(&format!(
        "| Instruction Files | {} file(s) · {} bytes · {} est tokens |\n",
        report.total_instruction_files,
        report.total_instruction_bytes,
        fmt_compact_num(report.total_instruction_tokens)
    ));
    out.push_str(&format!(
        "| MCP Servers & Tools | {} server(s) ({} enabled, {} probed) · {} tools · {} schema tokens |\n",
        report.total_mcp_servers,
        report.enabled_mcp_servers,
        report.probed_mcp_servers,
        report.total_mcp_tools,
        fmt_compact_num(report.total_mcp_schema_tokens)
    ));
    out.push_str(&format!("| Status Flags | `{flag_str}` |\n\n"));

    if !report.instructions.is_empty() {
        out.push_str("### Instruction Files\n\n");
        out.push_str("| File | Scope | Bytes | Lines | Est. Tokens | % 200k | $/100t Sonnet | Status |\n|---|---|---:|---:|---:|---:|---:|---|\n");
        for inst in &report.instructions {
            out.push_str(&format!(
                "| `{}` | {} | {} | {} | {} | {:.2}% | ${:.4} | {} |\n",
                inst.path,
                inst.scope,
                inst.bytes,
                inst.lines,
                fmt_compact_num(inst.est_tokens),
                inst.pct_of_200k,
                inst.usd_per_100_turns_sonnet,
                if inst.bloat_flag {
                    "INSTRUCTION-BLOAT"
                } else {
                    "LEAN"
                }
            ));
        }
        out.push('\n');
    }

    if !report.mcp_servers.is_empty() {
        out.push_str("### MCP Servers\n\n");
        out.push_str("| Server | Source | Transport | Tools | Schema Tokens | Status |\n|---|---|---|---:|---:|---|\n");
        for srv in &report.mcp_servers {
            let mut st = Vec::new();
            if srv.disabled {
                st.push("DISABLED");
            }
            if srv.bloat_flag {
                st.push("MCP-BLOAT");
            }
            if srv.cache_risk {
                st.push("CACHE-RISK");
            }
            if st.is_empty() {
                st.push(if srv.probed { "LEAN" } else { "STATIC" });
            }
            out.push_str(&format!(
                "| `{}` | `{}` | {} | {} | {} | {} |\n",
                srv.name,
                srv.source,
                srv.transport,
                srv.tools_count,
                fmt_compact_num(srv.schema_tokens),
                st.join(", ")
            ));
        }
        out.push('\n');
    }

    if !report.diagnostics.is_empty() {
        out.push_str("### Diagnostics\n\n");
        for d in &report.diagnostics {
            out.push_str(&format!(
                "- **[{}] `{}` ({})**: {} — *Fix:* {}\n",
                d.severity.to_uppercase(),
                d.code,
                d.target,
                d.detail,
                d.suggestion
            ));
        }
        out.push('\n');
    }

    if !report.recommendations.is_empty() {
        out.push_str("### Recommendations\n\n");
        for r in &report.recommendations {
            out.push_str(&format!("- {r}\n"));
        }
    }

    if let Some(f) = fix {
        out.push_str(&format!(
            "\n### Doctor Fix (`{}` · {})\n\n```json\n{}\n```\n",
            f.target_path,
            f.status,
            f.rendered_settings_json.trim_end()
        ));
    }
    out
}
