//! The parity gate: the five release metrics for both runners, the
//! gate evaluation that names the owning task on every miss, and the
//! markdown comparison the owner signs off on before the cutover.

use std::fmt::Write as _;
use std::path::Path;

use crate::extract::Finding;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ParityMetrics {
    #[serde(default)]
    pub m1_false_blockers: Option<f32>,
    #[serde(default)]
    pub m2_idempotent: Option<bool>,
    #[serde(default)]
    pub m2_verdict_equivalence: Option<f32>,
    pub m3_rounds_to_zero: Option<u32>,
    pub m4_recall: Option<f32>,
    #[serde(default)]
    pub m4_run1_recall: Option<f32>,
    pub m5_wall_secs: u64,
    pub m5_tokens: Option<u64>,
    #[serde(default)]
    pub m5_wall_budget_secs: Option<u64>,
    #[serde(default)]
    pub m5_token_budget: Option<u64>,
}

const M2_TARGET: f32 = 0.95;

#[derive(Debug)]
pub struct GateMiss {
    pub metric: &'static str,
    pub detail: String,
    pub owning_task: &'static str,
}

impl GateMiss {
    fn new(metric: &'static str, detail: String, owning_task: &'static str) -> Self {
        Self {
            metric,
            detail,
            owning_task,
        }
    }
}

#[must_use]
pub fn evaluate_gates(v1: &ParityMetrics, current: &ParityMetrics) -> Vec<GateMiss> {
    let mut misses = Vec::new();
    match current.m1_false_blockers {
        Some(rate) if rate < 0.05 => {}
        Some(rate) => misses.push(GateMiss::new(
            "M1",
            format!(
                "false blockers {:.1}% (target <5%) — seed the refuted findings",
                rate * 100.0
            ),
            "suppression seeds (owner) + judge pass",
        )),
        None => misses.push(GateMiss::new(
            "M1",
            "unmeasured — no blocking finding is labeled; populate eval/seed-false-positives.md"
                .to_owned(),
            "suppression seeds (owner)",
        )),
    }
    match current.m2_verdict_equivalence {
        Some(rate) if rate >= M2_TARGET => {}
        Some(rate) => misses.push(GateMiss::new(
            "M2",
            format!(
                "verdict-equivalent runs in {:.1}% of cases (target ≥{:.0}%): two runs on identical inputs blocked differently",
                rate * 100.0,
                M2_TARGET * 100.0
            ),
            "reconcile purity",
        )),
        None => misses.push(GateMiss::new(
            "M2",
            "unmeasured — run the corpus twice (--twice); the harness reports the share of verdict-equivalent cases"
                .to_owned(),
            "reconcile purity (owner-gated spend run)",
        )),
    }
    match current.m3_rounds_to_zero {
        Some(rounds) if rounds <= 3 => {}
        Some(rounds) => misses.push(GateMiss::new(
            "M3",
            format!("rounds to zero new findings: {rounds} (target ≤3)"),
            "state core convergence",
        )),
        None => misses.push(GateMiss::new(
            "M3",
            "unmeasured — needs repeated rounds over a standing branch".to_owned(),
            "state core convergence (owner-gated spend run)",
        )),
    }
    match current.m4_recall {
        Some(recall) if recall >= 0.60 => {}
        Some(recall) => misses.push(GateMiss::new(
            "M4",
            format!(
                "mutation recall {:.1}% counting a hit in either of two runs (target ≥60% at N=3)",
                recall * 100.0
            ),
            "judge recall (aspects × panel × passes)",
        )),
        None => misses.push(GateMiss::new(
            "M4",
            "unmeasured — run the mutation corpus with the panel".to_owned(),
            "judge recall (owner-gated spend run)",
        )),
    }
    if v1.m5_wall_secs == 0 || current.m5_wall_secs == 0 {
        misses.push(GateMiss::new(
            "M5",
            "a wall-time side is absent (0s) — cost cannot be compared".to_owned(),
            "cost accounting (both runners must report wall time)",
        ));
    } else {
        match (current.m5_wall_budget_secs, current.m5_token_budget) {
            (None, None) => misses.push(GateMiss::new(
                "M5",
                "unmeasured — no cost budget is set (m5_wall_budget_secs / m5_token_budget)"
                    .to_owned(),
                "cost budgets (lanes, region caps)",
            )),
            (wall, tokens) => {
                if let Some(budget) = wall.filter(|budget| current.m5_wall_secs > *budget) {
                    misses.push(GateMiss::new(
                        "M5",
                        format!(
                            "wall time {}s over the {}s budget",
                            current.m5_wall_secs, budget
                        ),
                        "cost budgets (lanes, region caps)",
                    ));
                }
                match (tokens, current.m5_tokens) {
                    (Some(budget), Some(spent)) if spent > budget => misses.push(GateMiss::new(
                        "M5",
                        format!("{spent} tokens over the {budget} budget"),
                        "cost budgets (lanes, region caps)",
                    )),
                    (Some(_), None) => misses.push(GateMiss::new(
                        "M5",
                        "tokens unmeasured — the token budget cannot be checked".to_owned(),
                        "cost accounting (both runners must report tokens)",
                    )),
                    _ => {}
                }
            }
        }
    }
    misses
}

#[must_use]
pub fn render_parity(v1: &ParityMetrics, current: &ParityMetrics) -> String {
    let misses = evaluate_gates(v1, current);
    let pct = |value: Option<f32>| {
        value.map_or_else(|| "unmeasured".to_owned(), |v| format!("{:.1}%", v * 100.0))
    };
    let strict = |value: Option<bool>| match value {
        Some(true) => "pass",
        Some(false) => "FAIL",
        None => "unmeasured",
    };
    let rounds =
        |value: Option<u32>| value.map_or_else(|| "never/unmeasured".to_owned(), |n| n.to_string());
    let budget = |value: Option<u64>| value.map_or_else(|| "unset".to_owned(), |b| b.to_string());
    let budget_secs =
        |value: Option<u64>| value.map_or_else(|| "unset".to_owned(), |b| format!("{b}s"));
    let mut out = String::new();
    let _unused = writeln!(
        out,
        "# current vs v1 parity report\n\n| metric | v1 baseline | current | target | gate |"
    );
    let _unused = writeln!(out, "|---|---|---|---|---|");
    let _unused = writeln!(
        out,
        "| M1 false blockers | {} | {} | <5% of labeled blocking findings | {} |",
        pct(v1.m1_false_blockers),
        pct(current.m1_false_blockers),
        verdict(&misses, "M1")
    );
    let _unused = writeln!(
        out,
        "| M2 verdict equivalence | {} (strict structural: {}) | {} (strict: {}) | ≥95% of twice-run cases block the same way | {} |",
        pct(v1.m2_verdict_equivalence),
        strict(v1.m2_idempotent),
        pct(current.m2_verdict_equivalence),
        strict(current.m2_idempotent),
        verdict(&misses, "M2")
    );
    let _unused = writeln!(
        out,
        "| M3 convergence | {} | {} | ≤3 rounds | {} |",
        rounds(v1.m3_rounds_to_zero),
        rounds(current.m3_rounds_to_zero),
        verdict(&misses, "M3")
    );
    let _unused = writeln!(
        out,
        "| M4 mutation recall | {} (run 1 only: {}) | {} (run 1 only: {}) | ≥60% at N=3, hit in either of two runs | {} |",
        pct(v1.m4_recall),
        pct(v1.m4_run1_recall),
        pct(current.m4_recall),
        pct(current.m4_run1_recall),
        verdict(&misses, "M4")
    );
    let _unused = writeln!(
        out,
        "| M5 cost per measured pass | {}s | {}s | budget: {} · {} tokens | {} |",
        v1.m5_wall_secs,
        current.m5_wall_secs,
        budget_secs(current.m5_wall_budget_secs),
        budget(current.m5_token_budget),
        verdict(&misses, "M5")
    );
    out.push_str("\n## gate misses\n\n");
    if misses.is_empty() {
        out.push_str("none — all five gates green.\n");
    } else {
        for miss in &misses {
            let _unused = writeln!(
                out,
                "- **{}**: {} — owning: {}",
                miss.metric, miss.detail, miss.owning_task
            );
        }
        out.push_str(
            "\nAny miss goes back to the owning task, not \"tuned\" here; the owner may waive a gate in writing.\n",
        );
    }
    out
}

fn verdict(misses: &[GateMiss], metric: &str) -> &'static str {
    if misses.iter().any(|miss| miss.metric == metric) {
        "MISS"
    } else {
        "pass"
    }
}

pub fn parse_current_report(text: &str) -> Result<Vec<Finding>, String> {
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|err| format!("the current report is not JSON: {err}"))?;
    let mut findings = Vec::new();
    for bucket in ["confirmed", "solo"] {
        let Some(entries) = value.get(bucket).and_then(|list| list.as_array()) else {
            continue;
        };
        for entry in entries {
            let Some(finding) = entry.get("finding") else {
                continue;
            };
            let Some(title) = finding.get("title").and_then(|t| t.as_str()) else {
                continue;
            };
            let evidence = finding
                .get("evidence")
                .and_then(|list| list.as_array())
                .map_or_else(Vec::new, std::clone::Clone::clone);
            let anchor = evidence.first();
            let file = anchor
                .and_then(|cite| cite.get("file"))
                .and_then(|f| f.as_str())
                .unwrap_or("(workspace)");
            let line = anchor
                .and_then(|cite| cite.get("line"))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            findings.push(Finding {
                file: file.to_owned(),
                line,
                title: title.to_owned(),
                severity: severity_of(finding),
                confirmed: bucket == "confirmed",
            });
        }
    }
    Ok(findings)
}

pub fn findings_from_new_reports(
    dir: &Path,
    before: &[String],
    label: &str,
) -> Result<Vec<crate::extract::Finding>, crate::error::DtError> {
    let mut findings = Vec::new();
    let entries = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok());
    for name in entries {
        if before.contains(&name)
            || !name.ends_with(".report.json")
            || !name.starts_with(&format!("{label}-"))
        {
            continue;
        }
        let text = std::fs::read_to_string(dir.join(&name)).map_err(crate::error::DtError::Io)?;
        match parse_current_report(&text) {
            Ok(parsed) => findings.extend(parsed),
            Err(err) => eprintln!("eval-run: skipping {name}: {err}"),
        }
    }
    Ok(findings)
}

fn severity_of(finding: &serde_json::Value) -> crate::extract::Severity {
    use crate::extract::Severity;
    match finding.get("severity").and_then(|s| s.as_str()) {
        Some("critical") => Severity::Critical,
        Some("warning") => Severity::Warning,
        Some("suggestion") => Severity::Suggestion,
        _ => Severity::Nitpick,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn green() -> ParityMetrics {
        ParityMetrics {
            m1_false_blockers: Some(0.01),
            m2_idempotent: Some(false),
            m2_verdict_equivalence: Some(0.97),
            m3_rounds_to_zero: Some(2),
            m4_recall: Some(0.7),
            m4_run1_recall: Some(0.6),
            m5_wall_secs: 100,
            m5_tokens: None,
            m5_wall_budget_secs: Some(100),
            m5_token_budget: None,
        }
    }

    fn v1() -> ParityMetrics {
        ParityMetrics {
            m1_false_blockers: Some(0.0),
            m2_idempotent: Some(false),
            m2_verdict_equivalence: None,
            m3_rounds_to_zero: None,
            m4_recall: Some(0.5),
            m4_run1_recall: None,
            m5_wall_secs: 300,
            m5_tokens: None,
            m5_wall_budget_secs: None,
            m5_token_budget: None,
        }
    }

    #[test]
    fn the_parity_report_renders_all_five_metrics_with_both_runners() {
        let text = render_parity(&v1(), &green());
        for row in [
            "M1 false blockers",
            "M2 verdict equivalence",
            "M3 convergence",
            "M4 mutation recall",
            "M5 cost per measured pass",
        ] {
            assert!(text.contains(row), "the {row} row is present:\n{text}");
        }
        assert!(text.contains("70.0%"), "the current recall renders: {text}");
        assert!(
            text.contains("50.0% (run 1 only: unmeasured)"),
            "v1's measured recall renders instead of a hardcoded note: {text}"
        );
        assert!(
            text.contains("300s") && text.contains("100s"),
            "both walls render"
        );
        assert!(
            text.contains("all five gates green"),
            "a fully green current run says so: {text}"
        );
    }

    #[test]
    fn a_metric_miss_fails_the_report_with_the_owning_task_named() {
        let mut weak = green();
        weak.m4_recall = Some(0.4);
        weak.m2_verdict_equivalence = None;
        let misses = evaluate_gates(&v1(), &weak);
        assert_eq!(misses.len(), 2, "two gates miss: {:?}", misses.len());
        assert!(
            misses
                .iter()
                .any(|miss| miss.metric == "M4" && miss.owning_task.contains("judge recall")),
            "M4 names the owning task: {misses:?}"
        );
        assert!(
            misses
                .iter()
                .any(|miss| miss.metric == "M2" && miss.detail.contains("unmeasured")),
            "an unmeasured metric fails closed: {misses:?}"
        );
        let text = render_parity(&v1(), &weak);
        assert!(text.contains("MISS"));
        assert!(text.contains("owning: judge recall (aspects"));
    }

    #[test]
    fn unmeasured_metrics_fail_closed_instead_of_reading_green() {
        let unmeasured = ParityMetrics {
            m1_false_blockers: None,
            m2_idempotent: None,
            m2_verdict_equivalence: None,
            m3_rounds_to_zero: None,
            m4_recall: None,
            m4_run1_recall: None,
            m5_wall_secs: 0,
            m5_tokens: None,
            m5_wall_budget_secs: None,
            m5_token_budget: None,
        };
        let misses = evaluate_gates(&v1(), &unmeasured);
        assert_eq!(misses.len(), 5, "M1–M5 all miss: {misses:?}");
        assert!(
            misses.iter().all(|miss| {
                miss.detail.contains("unmeasured") || miss.detail.contains("absent")
            }),
            "every miss explains what measurement is missing: {misses:?}"
        );
        assert!(
            misses.iter().any(|miss| miss.metric == "M1"
                && miss.detail.contains("no blocking finding is labeled")),
            "an unlabeled M1 is unmeasured, never 0%: {misses:?}"
        );
    }

    #[test]
    fn the_cost_gate_reads_the_owners_budget_not_a_ratio_to_v1() {
        let mut costly = green();
        costly.m5_wall_secs = 101;
        assert!(
            evaluate_gates(&v1(), &costly)
                .iter()
                .any(|miss| miss.metric == "M5" && miss.detail.contains("over the 100s budget")),
            "one second over the budget misses"
        );
        costly.m5_wall_secs = 100;
        assert!(
            !evaluate_gates(&v1(), &costly)
                .iter()
                .any(|miss| miss.metric == "M5"),
            "exactly the budget passes"
        );
        costly.m5_wall_budget_secs = None;
        assert!(
            evaluate_gates(&v1(), &costly)
                .iter()
                .any(|miss| miss.metric == "M5" && miss.detail.contains("no cost budget")),
            "without a budget the gate is unmeasured, not green"
        );
        let mut tokens = green();
        tokens.m5_token_budget = Some(1000);
        assert!(
            evaluate_gates(&v1(), &tokens)
                .iter()
                .any(|miss| miss.metric == "M5" && miss.detail.contains("tokens unmeasured")),
            "a token budget without a token count cannot be checked"
        );
        tokens.m5_tokens = Some(1001);
        assert!(
            evaluate_gates(&v1(), &tokens)
                .iter()
                .any(|miss| miss.metric == "M5" && miss.detail.contains("1001 tokens over")),
            "one token over the budget misses"
        );
    }

    #[test]
    fn verdict_equivalence_is_the_m2_gate_and_the_strict_reading_stays_beside_it() {
        let mut wobbly = green();
        wobbly.m2_verdict_equivalence = Some(0.90);
        assert!(
            evaluate_gates(&v1(), &wobbly)
                .iter()
                .any(|miss| miss.metric == "M2" && miss.detail.contains("90.0% of cases")),
            "below the 95% share the gate misses with the share named"
        );
        assert!(
            !evaluate_gates(&v1(), &green())
                .iter()
                .any(|miss| miss.metric == "M2"),
            "a strict structural FAIL beside a 97% share does not miss"
        );
        let text = render_parity(&v1(), &green());
        assert!(
            text.contains("97.0% (strict: FAIL)"),
            "the table shows the share and the strict reading: {text}"
        );
    }

    #[test]
    fn the_current_harvest_takes_only_new_reports() -> Result<(), Box<dyn std::error::Error>> {
        let dir =
            std::env::temp_dir().join(format!("difftrace-eval-harvest-{}", std::process::id()));
        let _unused = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("seen-1.report.json"),
            "{\"confirmed\":[],\"solo\":[]}",
        )?;
        std::fs::write(
            dir.join("w-1.log"),
            "a v1-era transcript the current runner ignores",
        )?;
        std::fs::write(
            dir.join("w-2.report.json"),
            "{\"confirmed\":[{\"finding\":{\"title\":\"Found it\",\"severity\":\"warning\",\"evidence\":[{\"file\":\"src/a.rs\",\"line\":3}]}}],\"solo\":[]}",
        )?;
        std::fs::write(dir.join("w-3.report.json"), "not json")?;
        std::fs::write(
            dir.join("loopctl-1799999999-0123456789abcdef0123456789abcdef01234567.report.json"),
            "{\"confirmed\":[{\"finding\":{\"title\":\"A user's own run\",\"severity\":\"warning\",\"evidence\":[{\"file\":\"src/x.rs\",\"line\":1}]}}],\"solo\":[]}",
        )?;
        let before = vec!["seen-1.report.json".to_owned()];
        let findings = findings_from_new_reports(&dir, &before, "w")?;
        assert_eq!(
            findings.len(),
            1,
            "only the new parseable report of this checkout yields findings; a user's run on another checkout stays out: {findings:?}"
        );
        assert_eq!(
            findings.first().map(|f| f.title.clone()),
            Some("Found it".to_owned())
        );
        let _unused = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn current_reports_ingest_confirmed_and_solo_by_their_first_cite() {
        let text = r#"{
            "confirmed": [
                { "finding": { "title": "Lock dropped early", "severity": "warning",
                  "evidence": [ { "file": "src/a.rs", "line": 42 } ] } }
            ],
            "solo": [
                { "finding": { "title": "Unconfirmed hunch", "severity": "suggestion",
                  "evidence": [ { "file": "src/b.rs", "line": 7 } ] } }
            ],
            "weak": [
                { "finding": { "title": "Evidence shape failed", "severity": "warning",
                  "evidence": [ { "file": "src/c.rs", "line": 3 } ] } }
            ]
        }"#;
        let findings = parse_current_report(text).unwrap_or_default();
        assert_eq!(
            findings.len(),
            2,
            "weak leads stay out of the recall signal: {findings:?}"
        );
        let fallback = Finding {
            file: String::new(),
            line: 0,
            title: String::new(),
            severity: crate::extract::Severity::Nitpick,
            confirmed: false,
        };
        let first = findings.first().cloned().unwrap_or(fallback);
        assert_eq!(first.file, "src/a.rs");
        assert_eq!(first.line, 42);
        assert_eq!(first.title, "Lock dropped early");
        assert!(matches!(first.severity, crate::extract::Severity::Warning));
        assert!(
            parse_current_report("not json").is_err(),
            "a malformed report errors instead of reading clean"
        );
    }
}
