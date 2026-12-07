//! The data spine: every pipeline stage communicates only through
//! these types — coverage plans, judge reports, findings, verdicts,
//! and the cross-round state they update.

use std::collections::BTreeMap;

use crate::error::{DtError, JudgeId};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PinnedRange {
    pub base_sha: String,
    pub head_sha: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DiffSource {
    Unified(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FileSnapshot {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SearchHit {
    pub file: String,
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CheckRun {
    pub name: String,
    pub conclusion: String,
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<ToolFinding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Side {
    Right,
    Left,
}

impl Side {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Right => "RIGHT",
            Self::Left => "LEFT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReviewEvent {
    #[serde(rename = "APPROVE")]
    Approved,
    #[serde(rename = "REQUEST_CHANGES")]
    ChangesRequested,
    #[serde(rename = "COMMENT")]
    Comment,
}

impl ReviewEvent {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approved => "APPROVE",
            Self::ChangesRequested => "REQUEST_CHANGES",
            Self::Comment => "COMMENT",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct InlineComment {
    pub path: String,
    pub line: u32,
    pub side: Side,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReviewSubmission {
    pub head_sha: String,
    pub event: ReviewEvent,
    pub body: String,
    pub comments: Vec<InlineComment>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Thread {
    pub id: String,
    pub path: String,
    pub line: u32,
    pub original_line: Option<u32>,
    pub comment_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FlowMap {
    pub defines: Vec<String>,
    pub callers: Vec<SearchHit>,
    pub callees: Vec<String>,
    pub triggers: Vec<SearchHit>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct RegionId(pub usize);

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct AspectId(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RegionKind {
    Added,
    Hunk,
    File,
    Repo,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Region {
    pub file: String,
    pub start: u32,
    pub end: u32,
    pub kind: RegionKind,
}

pub type Cell = (RegionId, AspectId);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoveragePlan {
    pub range: PinnedRange,
    pub regions: Vec<Region>,
    pub cells: Vec<Cell>,
    pub narrowed: bool,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    Nitpick,
    Suggestion,
    Warning,
    Critical,
}

impl std::str::FromStr for Severity {
    type Err = String;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_lowercase().as_str() {
            "nitpick" => Ok(Self::Nitpick),
            "suggestion" => Ok(Self::Suggestion),
            "warning" => Ok(Self::Warning),
            "critical" => Ok(Self::Critical),
            other => Err(format!(
                "unknown severity {other:?}; expected nitpick, suggestion, warning, or critical"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClaimType {
    InDiff,
    AdjacentPreexisting,
    NeedsExecution,
    ExternalAssumption,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cite {
    pub file: String,
    pub line: u32,
}

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct FindingId(pub String);

#[must_use]
pub fn normalize_title(title: &str) -> String {
    let folded = title.to_lowercase();
    let mut out = String::new();
    for word in folded.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(word);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Finding {
    pub id: FindingId,
    pub region: RegionId,
    pub aspect: AspectId,
    pub title: String,
    pub mechanism: String,
    pub claim: ClaimType,
    pub evidence: Vec<Cite>,
    pub severity: Severity,
    pub fix_hint: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub discarded_cites: usize,
}

fn is_default<T: PartialEq + Default>(value: &T) -> bool {
    *value == T::default()
}

fn fnv1a64(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub struct FindingDraft {
    pub region: RegionId,
    pub aspect: AspectId,
    pub title: String,
    pub mechanism: String,
    pub claim: ClaimType,
    pub evidence: Vec<Cite>,
    pub severity: Severity,
    pub fix_hint: Option<String>,
}

impl Finding {
    #[must_use]
    pub fn new(draft: FindingDraft) -> Self {
        let mut slug = normalize_title(&draft.title);
        if slug.is_empty() {
            slug = format!("raw:{:016x}", fnv1a64(&draft.title));
        }
        let id = FindingId(format!("{}/{}/{}", draft.region.0, draft.aspect.0, slug));
        Self {
            id,
            region: draft.region,
            aspect: draft.aspect,
            title: draft.title,
            mechanism: draft.mechanism,
            claim: draft.claim,
            evidence: draft.evidence,
            severity: draft.severity,
            fix_hint: draft.fix_hint,
            discarded_cites: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "verdict", rename_all = "kebab-case")]
pub enum CellVerdict {
    Clean,
    Defect(Finding),
    OutOfScope,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RegionReport {
    pub region: RegionId,
    pub note: String,
    pub cells: Vec<(AspectId, CellVerdict)>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RegionStats {
    pub judge: JudgeId,
    pub region: RegionId,
    pub file: String,
    pub attempts: u8,
    pub judged: bool,
    pub secs: u64,
    pub turns: usize,
    pub tool_calls: usize,
    pub input_tokens: u64,
    pub output_tokens: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub run_secs: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct JudgeReport {
    pub judge: JudgeId,
    pub regions: Vec<RegionReport>,
    #[serde(default)]
    pub failed: Vec<RegionId>,
    #[serde(default)]
    pub stats: Vec<RegionStats>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ToolFinding {
    pub tool: String,
    pub file: String,
    pub line: u32,
    pub severity: Severity,
    pub message: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolEvidence {
    pub findings: Vec<ToolFinding>,
    pub unavailable: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Reconciled {
    pub finding: Finding,
    pub votes: Vec<JudgeId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub families: Vec<String>,
    pub severity: Severity,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OracleVerdict {
    Confirmed,
    Refuted { command: String },
    Inconclusive,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct OracleResults {
    pub verdicts: BTreeMap<FindingId, OracleVerdict>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct FileCoverage {
    pub cells: usize,
    pub judged: usize,
    pub clean: usize,
    pub defect: usize,
    #[serde(default, skip_serializing_if = "is_default")]
    pub short: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CoverageSummary {
    pub cells_total: usize,
    pub cells_judged: usize,
    pub cells_clean: usize,
    pub cells_defect: usize,
    pub judged_by_judge: BTreeMap<JudgeId, usize>,
    #[serde(default)]
    pub regions: usize,
    #[serde(default)]
    pub per_file: BTreeMap<String, FileCoverage>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub cells_short: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IssueIdentity {
    pub file: String,
    pub line: u32,
    pub title_tokens: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum IssueStatus {
    Open,
    Retired { round: u32, sha: String },
    Rejected { id: String },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Issue {
    pub identity: IssueIdentity,
    pub first_seen: String,
    pub last_seen: String,
    pub status: IssueStatus,
    #[serde(default)]
    pub misses: u32,
    #[serde(default)]
    pub votes_seen: Vec<(u32, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Suppression {
    pub id: String,
    pub theme: String,
    pub file_glob: String,
    pub reason: String,
    pub created: String,
    pub hits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RoundState {
    pub checkout: String,
    pub round: u32,
    pub issues: Vec<Issue>,
    pub suppressions: Vec<Suppression>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RoundVerdict {
    pub range: PinnedRange,
    pub coverage: CoverageSummary,
    pub tool_findings: Vec<ToolFinding>,
    pub confirmed: Vec<Reconciled>,
    pub solo: Vec<Reconciled>,
    #[serde(default)]
    pub weak: Vec<WeakLead>,
    pub refuted: Vec<Reconciled>,
    pub suppressed: Vec<Reconciled>,
    #[serde(default)]
    pub dropped: Vec<Dropped>,
    pub absent_judges: Vec<JudgeId>,
    #[serde(default)]
    pub incomplete: Vec<JudgeId>,
    #[serde(default)]
    pub tools_unavailable: Vec<String>,
    #[serde(default)]
    pub stats: Vec<RegionStats>,
    #[serde(default)]
    pub lead_verdicts: std::collections::BTreeMap<String, crate::contracts::OracleVerdict>,
    pub state: RoundState,
}

impl RoundVerdict {
    #[must_use]
    pub fn blocking_count(&self) -> usize {
        let confirmed = self
            .confirmed
            .iter()
            .filter(|entry| {
                entry.severity >= Severity::Warning
                    && entry.finding.claim != ClaimType::AdjacentPreexisting
            })
            .count();
        let tools = self
            .tool_findings
            .iter()
            .filter(|finding| finding.severity >= Severity::Warning)
            .count();
        confirmed.saturating_add(tools)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    Clean,
    BlockingFindings,
    InfrastructureFailure,
    PartialRound,
}

impl RunOutcome {
    #[must_use]
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Clean => 0,
            Self::BlockingFindings => 1,
            Self::InfrastructureFailure => 2,
            Self::PartialRound => 3,
        }
    }
}

impl From<DtError> for RunOutcome {
    fn from(err: DtError) -> Self {
        match err {
            DtError::PartialRound { .. } => Self::PartialRound,
            _ => Self::InfrastructureFailure,
        }
    }
}

#[must_use]
pub fn equivalent(a: &RoundVerdict, b: &RoundVerdict) -> bool {
    if a.range != b.range
        || a.coverage != b.coverage
        || a.tool_findings != b.tool_findings
        || a.state != b.state
    {
        return false;
    }
    lists_equivalent(&a.confirmed, &b.confirmed)
        && lists_equivalent(&a.solo, &b.solo)
        && lists_equivalent(&a.refuted, &b.refuted)
        && lists_equivalent(&a.suppressed, &b.suppressed)
        && weak_equivalent(&a.weak, &b.weak)
        && dropped_equivalent(&a.dropped, &b.dropped)
        && sorted(&a.absent_judges) == sorted(&b.absent_judges)
        && sorted(&a.incomplete) == sorted(&b.incomplete)
        && sorted(&a.tools_unavailable) == sorted(&b.tools_unavailable)
        && a.lead_verdicts == b.lead_verdicts
}

fn dropped_equivalent(a: &[Dropped], b: &[Dropped]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut left: Vec<&Dropped> = a.iter().collect();
    let mut right: Vec<&Dropped> = b.iter().collect();
    left.sort_by_key(|entry| entry.finding.id.clone());
    right.sort_by_key(|entry| entry.finding.id.clone());
    left.iter()
        .zip(right.iter())
        .all(|(x, y)| x.finding == y.finding && x.reason == y.reason)
}

fn weak_equivalent(a: &[WeakLead], b: &[WeakLead]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut left: Vec<&WeakLead> = a.iter().collect();
    let mut right: Vec<&WeakLead> = b.iter().collect();
    left.sort_by_key(|entry| (entry.judge.clone(), entry.finding.id.clone(), entry.reason));
    right.sort_by_key(|entry| (entry.judge.clone(), entry.finding.id.clone(), entry.reason));
    left.iter()
        .zip(right.iter())
        .all(|(x, y)| x.judge == y.judge && x.finding == y.finding && x.reason == y.reason)
}

fn sorted(judges: &[JudgeId]) -> Vec<&JudgeId> {
    let mut copy: Vec<&JudgeId> = judges.iter().collect();
    copy.sort();
    copy
}

fn lists_equivalent(a: &[Reconciled], b: &[Reconciled]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut left: Vec<&Reconciled> = a.iter().collect();
    let mut right: Vec<&Reconciled> = b.iter().collect();
    left.sort_by_key(|entry| entry.finding.id.clone());
    right.sort_by_key(|entry| entry.finding.id.clone());
    left.iter().zip(right.iter()).all(|(x, y)| {
        x.finding == y.finding && sorted(&x.votes) == sorted(&y.votes) && x.severity == y.severity
    })
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum DropReason {
    CiteOutsideMaterials,
    UnparseableEvidence,
    MechanismCitesNoRegionLine,
    AssumptionNotCapped,
    SeverityAboveAspectCeiling,
    MalformedTitle,
    NeedsRepair,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WeakLead {
    pub judge: JudgeId,
    pub finding: Finding,
    pub reason: DropReason,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repaired: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also_at: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Dropped {
    #[serde(default)]
    pub judge: JudgeId,
    pub finding: Finding,
    pub reason: DropReason,
}

pub const MAX_TITLE_CHARS: usize = 80;

pub type ServedReads = BTreeMap<String, Vec<(u32, u32)>>;

pub struct CiteAuthority<'a> {
    pub index: &'a crate::diff::DiffIndex,
    pub snapshots: &'a BTreeMap<String, crate::judges::prompt::SnapshotWindow>,
    pub served: &'a ServedReads,
}

impl CiteAuthority<'_> {
    #[must_use]
    pub fn admits(&self, region: &Region, cite: &Cite) -> bool {
        if self.index.resolve(cite) {
            return true;
        }
        if self.served_admits(&cite.file, cite.line) {
            return true;
        }
        matches!(region.kind, RegionKind::File | RegionKind::Repo)
            && cite.file == region.file
            && self
                .snapshots
                .get(&cite.file)
                .is_some_and(|window| crate::judges::prompt::snapshot_admits(*window, cite.line))
    }

    #[must_use]
    pub fn served_admits(&self, file: &str, line: u32) -> bool {
        self.served
            .get(file)
            .is_some_and(|windows| windows.iter().any(|(lo, hi)| line >= *lo && line <= *hi))
    }
}

pub fn repaired_title(finding: &Finding) -> Option<String> {
    let clause = finding
        .mechanism
        .split([';', '\n'])
        .flat_map(|segment| segment.split(". "))
        .map(str::trim)
        .find(|clause| clause.chars().any(char::is_alphanumeric))?;
    let mut kept = String::new();
    if let Some(class) = class_prefix(&finding.title, clause) {
        kept.push_str(class);
        kept.push_str(": ");
    }
    for ch in clause.chars() {
        if kept.chars().count() >= MAX_TITLE_CHARS.saturating_sub(1) {
            break;
        }
        kept.push(ch);
    }
    let trimmed = kept.trim_end();
    let mut title = trimmed.to_owned();
    if title.chars().count() >= MAX_TITLE_CHARS.saturating_sub(1) {
        title.push('…');
    }
    (!title.is_empty()).then_some(title)
}

fn class_prefix<'a>(title: &'a str, clause: &str) -> Option<&'a str> {
    let (head, _) = title.split_once(": ")?;
    let plain = head
        .chars()
        .all(|c| c.is_alphabetic() || c == ' ' || c == '-');
    let short = head.chars().count() <= 30;
    let leading = head.chars().next().is_some_and(char::is_uppercase);
    let repeated = clause.to_lowercase().starts_with(&head.to_lowercase());
    (plain && short && leading && !repeated).then_some(head)
}

pub fn validate_finding(
    finding: &Finding,
    region: &Region,
    authority: &CiteAuthority<'_>,
    aspects: &crate::aspects::AspectRegistry,
) -> Result<(), FindingFailure> {
    if finding.title.trim().is_empty() || finding.title.chars().count() > MAX_TITLE_CHARS {
        return Err(FindingFailure::Drop(DropReason::MalformedTitle));
    }
    if finding.claim == ClaimType::ExternalAssumption && finding.severity > Severity::Suggestion {
        return Err(FindingFailure::Drop(DropReason::AssumptionNotCapped));
    }
    if finding.severity > aspects.ceiling(&finding.aspect) {
        return Err(FindingFailure::Drop(DropReason::SeverityAboveAspectCeiling));
    }
    if finding.evidence.is_empty() {
        return Err(FindingFailure::Weaken(if finding.discarded_cites > 0 {
            DropReason::UnparseableEvidence
        } else {
            DropReason::CiteOutsideMaterials
        }));
    }
    for cite in &finding.evidence {
        if !authority.admits(region, cite) {
            return Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials));
        }
    }
    if !mechanism_cites_region(&finding.mechanism, region, authority)
        && !evidence_cites_region(finding, region)
    {
        return Err(FindingFailure::Weaken(
            DropReason::MechanismCitesNoRegionLine,
        ));
    }
    Ok(())
}

fn evidence_cites_region(finding: &Finding, region: &Region) -> bool {
    finding.evidence.iter().any(|cite| {
        cite.file == region.file && cite.line >= region.start && cite.line <= region.end
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingFailure {
    Weaken(DropReason),
    Drop(DropReason),
}

fn mechanism_cites_region(mechanism: &str, region: &Region, authority: &CiteAuthority<'_>) -> bool {
    region_spans(mechanism, region)
        .iter()
        .any(|span| span_anchors(span, region, authority))
}

fn span_anchors(span: &Span, region: &Region, authority: &CiteAuthority<'_>) -> bool {
    if span.file != region.file {
        return false;
    }
    let served = authority.served.get(&span.file).is_some_and(|windows| {
        windows
            .iter()
            .any(|(lo, hi)| *lo <= span.hi && *hi >= span.lo)
    });
    if served {
        return true;
    }
    let lo = span.lo.max(region.start);
    let hi = span.hi.min(region.end);
    if lo > hi {
        return false;
    }
    if authority.index.admits_span(&span.file, lo, hi) {
        return true;
    }
    matches!(region.kind, RegionKind::File | RegionKind::Repo)
        && authority.snapshots.get(&span.file).is_some_and(|window| {
            (lo <= window.head && hi >= 1) || (lo <= window.total && hi > window.tail_start)
        })
}

#[derive(Default)]
struct Scan {
    paths: Vec<PathCite>,
    bares: Vec<BareCite>,
}

struct PathCite {
    path: String,
    lo: u32,
    hi: Option<u32>,
}

struct BareCite {
    file: Option<String>,
    lo: u32,
    hi: Option<u32>,
}

const LINE_KEYWORDS: [&str; 3] = ["lines", "line", "at"];

fn is_path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-' | '\\' | ':')
}

fn is_path_like(path: &str) -> bool {
    path.contains('.') || path.contains('/')
}

fn digit_at(chars: &[char], k: usize) -> bool {
    chars.get(k).is_some_and(char::is_ascii_digit)
}

fn word_before(chars: &[char], k: usize) -> bool {
    k > 0
        && chars
            .get(k.saturating_sub(1))
            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
}

fn line_ref_at(chars: &[char], k: &mut usize) -> bool {
    while matches!(chars.get(*k), Some('~' | '≈')) {
        *k = k.saturating_add(1);
    }
    if matches!(chars.get(*k), Some('L' | 'l')) && digit_at(chars, k.saturating_add(1)) {
        *k = k.saturating_add(1);
    }
    digit_at(chars, *k)
}

fn skip_spaces(chars: &[char], k: &mut usize) {
    while chars.get(*k).is_some_and(|c| c.is_whitespace()) {
        *k = k.saturating_add(1);
    }
}

fn parse_digits(chars: &[char], k: &mut usize) -> Option<u32> {
    let start = *k;
    while digit_at(chars, *k) {
        *k = k.saturating_add(1);
    }
    if *k == start {
        return None;
    }
    chars
        .get(start..*k)
        .unwrap_or_default()
        .iter()
        .collect::<String>()
        .parse()
        .ok()
}

fn parse_span(chars: &[char]) -> Option<(u32, Option<u32>, usize)> {
    let mut k = 0;
    let lo = parse_digits(chars, &mut k)?;
    let mut hi = None;
    if matches!(chars.get(k), Some('-' | '–')) {
        let mut after = k.saturating_add(1);
        if digit_at(chars, after) {
            let parsed = parse_digits(chars, &mut after)?;
            if parsed < lo {
                return None;
            }
            hi = Some(parsed);
            k = after;
        }
    }
    if chars
        .get(k)
        .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    {
        return None;
    }
    Some((lo, hi, k))
}

#[must_use]
pub fn parse_line_span(raw: &str) -> Option<(u32, Option<u32>)> {
    let chars: Vec<char> = raw.trim().chars().collect();
    let (lo, hi, used) = parse_span(&chars)?;
    (used == chars.len()).then_some((lo, hi))
}

fn path_start(chars: &[char], colon: usize) -> usize {
    let mut start = colon;
    while start > 0
        && chars
            .get(start.saturating_sub(1))
            .is_some_and(|c| is_path_char(*c))
    {
        start = start.saturating_sub(1);
    }
    start
}

fn keyword_at(chars: &[char], k: usize) -> Option<usize> {
    if word_before(chars, k) {
        return None;
    }
    LINE_KEYWORDS.iter().find_map(|keyword| {
        let fits = keyword.chars().enumerate().all(|(offset, expected)| {
            chars
                .get(k.saturating_add(offset))
                .is_some_and(|found| found.eq_ignore_ascii_case(&expected))
        });
        fits.then(|| k.saturating_add(keyword.len()))
            .filter(|after| chars.get(*after).is_some_and(|c| c.is_whitespace()))
    })
}

fn is_and(chars: &[char], k: usize) -> bool {
    ['a', 'n', 'd']
        .iter()
        .enumerate()
        .all(|(offset, expected)| chars.get(k.saturating_add(offset)) == Some(expected))
        && chars
            .get(k.saturating_add(3))
            .is_some_and(|c| c.is_whitespace())
}

fn parse_bare_list(chars: &[char], mut k: usize, file: Option<&str>, scan: &mut Scan) -> usize {
    while let Some((lo, hi, used)) = parse_span(chars.get(k..).unwrap_or_default()) {
        scan.bares.push(BareCite {
            file: file.map(str::to_owned),
            lo,
            hi,
        });
        k = k.saturating_add(used);
        let mut next = k;
        skip_spaces(chars, &mut next);
        let step = if chars.get(next) == Some(&',') {
            1
        } else if is_and(chars, next) {
            3
        } else {
            break;
        };
        next = next.saturating_add(step);
        skip_spaces(chars, &mut next);
        if !digit_at(chars, next) {
            break;
        }
        k = next;
    }
    k
}

fn opens_call(chars: &[char], k: usize) -> bool {
    k > 0
        && chars
            .get(k.saturating_sub(1))
            .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == ')')
}

fn path_cite_at(
    chars: &[char],
    colon: usize,
    exact: Option<&str>,
) -> Option<(String, u32, Option<u32>, usize)> {
    let (lo, hi, used) = parse_span(chars.get(colon.saturating_add(1)..).unwrap_or_default())?;
    let start = path_start(chars, colon);
    let path: String = chars.get(start..colon).unwrap_or_default().iter().collect();
    let names_region_file =
        exact.is_some_and(|exact| path == exact || exact.rsplit('/').next() == Some(path.as_str()));
    (is_path_like(&path) || names_region_file).then_some((path, lo, hi, used))
}

fn scan(mechanism: &str, exact: Option<&str>) -> Scan {
    let chars: Vec<char> = mechanism.chars().collect();
    let mut scan = Scan::default();
    let mut parens: Vec<(bool, Option<String>)> = Vec::new();
    let mut last_path: Option<(String, usize)> = None;
    let mut k = 0;
    while let Some(c) = chars.get(k).copied() {
        if c == '(' {
            let call = opens_call(&chars, k);
            parens.push((call, None));
            if !call {
                let mut next = k.saturating_add(1);
                skip_spaces(&chars, &mut next);
                if line_ref_at(&chars, &mut next) {
                    k = parse_bare_list(&chars, next, None, &mut scan);
                    continue;
                }
            }
            k = k.saturating_add(1);
            continue;
        }
        if c == ')' {
            parens.pop();
            k = k.saturating_add(1);
            continue;
        }
        if c == ':' {
            if let Some((path, lo, hi, used)) = path_cite_at(&chars, k, exact) {
                if let Some(top) = parens.last_mut() {
                    top.1 = Some(path.clone());
                }
                scan.paths.push(PathCite {
                    path: path.clone(),
                    lo,
                    hi,
                });
                k = k.saturating_add(1).saturating_add(used);
                last_path = Some((path, k));
                continue;
            }
            if path_start(&chars, k) == k {
                let next = k.saturating_add(1);
                if digit_at(&chars, next) {
                    k = parse_bare_list(&chars, next, None, &mut scan);
                    continue;
                }
            }
            k = k.saturating_add(1);
            continue;
        }
        if c == ',' {
            let innermost = parens.last();
            let inherited: Option<String> = match innermost {
                Some((_, top)) => top.clone(),
                None => last_path
                    .as_ref()
                    .filter(|(_, end)| {
                        let mut cursor = *end;
                        skip_spaces(&chars, &mut cursor);
                        cursor == k
                    })
                    .map(|(path, _)| path.clone()),
            };
            let continues = match innermost {
                Some((call, _)) => !*call || inherited.is_some(),
                None => inherited.is_some(),
            };
            if continues {
                let mut next = k.saturating_add(1);
                skip_spaces(&chars, &mut next);
                if line_ref_at(&chars, &mut next) {
                    k = parse_bare_list(&chars, next, inherited.as_deref(), &mut scan);
                    continue;
                }
            }
            k = k.saturating_add(1);
            continue;
        }
        if matches!(c, '~' | '≈') && !word_before(&chars, k) {
            let mut next = k;
            if line_ref_at(&chars, &mut next) {
                k = parse_bare_list(&chars, next, None, &mut scan);
                continue;
            }
        }
        if let Some(after) = keyword_at(&chars, k) {
            let mut next = after;
            skip_spaces(&chars, &mut next);
            if line_ref_at(&chars, &mut next) {
                k = parse_bare_list(&chars, next, None, &mut scan);
                continue;
            }
        }
        k = k.saturating_add(1);
    }
    scan
}

fn push_unique(out: &mut Vec<Cite>, cite: Cite) {
    if !out.contains(&cite) {
        out.push(cite);
    }
}

fn resolve_path(path: &str, region: &Region) -> Option<String> {
    if path == region.file || path.contains('/') {
        return Some(path.to_owned());
    }
    region
        .file
        .ends_with(&format!("/{path}"))
        .then(|| region.file.clone())
}

#[derive(PartialEq, Eq)]
struct Span {
    file: String,
    lo: u32,
    hi: u32,
}

fn push_span(spans: &mut Vec<Span>, file: &str, lo: u32, hi: Option<u32>) {
    let span = Span {
        file: file.to_owned(),
        lo,
        hi: hi.unwrap_or(lo),
    };
    if !spans.contains(&span) {
        spans.push(span);
    }
}

fn file_cites(file: &str, lo: u32, hi: Option<u32>, out: &mut Vec<Cite>) {
    push_unique(
        out,
        Cite {
            file: file.to_owned(),
            line: lo,
        },
    );
    if let Some(hi) = hi {
        push_unique(
            out,
            Cite {
                file: file.to_owned(),
                line: hi,
            },
        );
    }
}

#[must_use]
pub fn mine_cites(mechanism: &str) -> Vec<Cite> {
    let mut out = Vec::new();
    for found in scan(mechanism, None).paths {
        file_cites(&found.path, found.lo, found.hi, &mut out);
    }
    out
}

#[must_use]
pub fn mine_region_cites(mechanism: &str, region: &Region) -> Vec<Cite> {
    let mut out = Vec::new();
    for span in region_spans(mechanism, region) {
        file_cites(&span.file, span.lo, Some(span.hi), &mut out);
    }
    out
}

fn region_spans(mechanism: &str, region: &Region) -> Vec<Span> {
    let scanned = scan(mechanism, Some(region.file.as_str()));
    let mut spans = Vec::new();
    for found in scanned.paths {
        if let Some(file) = resolve_path(&found.path, region) {
            push_span(&mut spans, &file, found.lo, found.hi);
        }
    }
    for found in scanned.bares {
        if found.file.is_none()
            && let Some(hi) = found.hi
            && (found.lo < region.start || hi > region.end)
        {
            continue;
        }
        let file = match &found.file {
            Some(path) => resolve_path(path, region),
            None => Some(region.file.clone()),
        };
        if let Some(file) = file {
            push_span(&mut spans, &file, found.lo, found.hi);
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legacy_check_run_without_findings_parses_empty() -> Result<(), Box<dyn std::error::Error>>
    {
        let run: CheckRun =
            serde_json::from_str(r#"{"name":"ci","conclusion":"success","summary":""}"#)?;
        assert_eq!(run.findings, Vec::new());
        Ok(())
    }

    #[test]
    fn a_review_submission_round_trips_with_its_inline_comments()
    -> Result<(), Box<dyn std::error::Error>> {
        let submission = ReviewSubmission {
            head_sha: "abc123".to_owned(),
            event: ReviewEvent::ChangesRequested,
            body: "difftrace reviewed abc123.".to_owned(),
            comments: vec![InlineComment {
                path: "src/a.rs".to_owned(),
                line: 10,
                side: Side::Right,
                body: "finding body".to_owned(),
            }],
        };
        let text = serde_json::to_string(&submission)?;
        assert!(
            text.contains(r#""event":"REQUEST_CHANGES""#),
            "the serde spelling matches the wire event: {text}"
        );
        let back: ReviewSubmission = serde_json::from_str(&text)?;
        assert_eq!(back, submission);
        assert_eq!(ReviewEvent::Approved.as_str(), "APPROVE");
        Ok(())
    }

    fn sample_finding(title: &str, region: usize) -> Finding {
        Finding::new(FindingDraft {
            region: RegionId(region),
            aspect: AspectId("concurrency".to_owned()),
            title: title.to_owned(),
            mechanism: "path → line → failure".to_owned(),
            claim: ClaimType::InDiff,
            evidence: vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 10,
            }],
            severity: Severity::Warning,
            fix_hint: None,
        })
    }

    #[test]
    fn a_legacy_judge_report_without_failed_or_incomplete_parses() {
        let report: JudgeReport =
            serde_json::from_str(r#"{"judge":"a","regions":[{"region":0,"note":"n","cells":[]}]}"#)
                .unwrap_or(JudgeReport {
                    judge: "parse failed".to_owned(),
                    regions: Vec::new(),
                    failed: Vec::new(),
                    stats: Vec::new(),
                });
        assert_eq!(report.judge, "a");
        assert!(report.failed.is_empty(), "absent keys default to empty");
        assert!(report.stats.is_empty(), "absent stats default to empty");
    }

    fn sample_verdict(vote_order: [&str; 2]) -> RoundVerdict {
        let finding = sample_finding("Lock is dropped too early", 0);
        let reconciled = |votes: Vec<JudgeId>| Reconciled {
            finding: finding.clone(),
            votes,
            families: Vec::new(),
            severity: Severity::Warning,
        };
        RoundVerdict {
            weak: Vec::new(),
            range: PinnedRange {
                base_sha: "base".to_owned(),
                head_sha: "head".to_owned(),
            },
            coverage: CoverageSummary {
                cells_total: 4,
                cells_judged: 4,
                cells_clean: 3,
                cells_defect: 1,
                judged_by_judge: BTreeMap::from([
                    (vote_order[0].to_owned(), 4),
                    (vote_order[1].to_owned(), 4),
                ]),
                regions: 2,
                per_file: BTreeMap::from([(
                    "src/a.rs".to_owned(),
                    FileCoverage {
                        cells: 4,
                        judged: 4,
                        clean: 3,
                        defect: 1,
                        short: 0,
                    },
                )]),
                cells_short: 0,
            },
            tool_findings: Vec::new(),
            confirmed: vec![reconciled(vec![
                vote_order[0].to_owned(),
                vote_order[1].to_owned(),
            ])],
            solo: Vec::new(),
            refuted: Vec::new(),
            suppressed: Vec::new(),
            dropped: Vec::new(),
            absent_judges: Vec::new(),
            incomplete: Vec::new(),
            tools_unavailable: Vec::new(),
            stats: Vec::new(),
            lead_verdicts: std::collections::BTreeMap::new(),
            state: RoundState {
                checkout: "trunk".to_owned(),
                round: 1,
                issues: Vec::new(),
                suppressions: Vec::new(),
            },
        }
    }

    #[test]
    fn finding_id_is_stable_across_construction_order() {
        let first = sample_finding("Lock is dropped too early", 0);
        let second = sample_finding("Lock is dropped too early", 0);
        assert_eq!(first.id, second.id);
        assert_ne!(
            sample_finding("Lock is dropped too early", 1).id,
            first.id,
            "a different region is a different issue"
        );
        assert_ne!(
            sample_finding("Buffer grows unbounded", 0).id,
            first.id,
            "a different title is a different issue"
        );
    }

    #[test]
    fn punctuation_only_titles_still_get_distinct_ids() {
        let bangs = sample_finding("!!!", 0);
        let marks = sample_finding("???", 0);
        assert_ne!(bangs.id, marks.id, "the raw digest keeps them distinct");
        assert!(bangs.id.0.contains("raw:"), "the digest slug is present");
    }

    #[test]
    fn a_finding_id_normalizes_titles() {
        assert_eq!(
            sample_finding("Lock IS Dropped  too---early!", 0).id,
            sample_finding("lock is dropped too early", 0).id,
            "case, spacing, and punctuation fold away"
        );
        assert_eq!(normalize_title("— (…)"), "");
    }

    #[test]
    fn round_verdict_serializes_for_json_output() {
        let verdict = sample_verdict(["zai:glm-5.3", "local"]);
        let json = serde_json::to_string(&verdict).unwrap_or_default();
        let back: RoundVerdict =
            serde_json::from_str(&json).unwrap_or_else(|_| sample_verdict(["x", "y"]));
        assert_eq!(back, verdict, "the verdict round-trips");
        let reserialized = serde_json::to_string(&back).unwrap_or_default();
        assert_eq!(
            json, reserialized,
            "re-serializing the parsed verdict reproduces the same bytes"
        );
        assert!(
            json.contains("\"severity\":\"warning\"") && json.contains("\"round\":1"),
            "the wire spelling is pinned: {json}"
        );
    }

    #[test]
    fn cell_verdicts_round_trip_over_the_wire() -> Result<(), Box<dyn std::error::Error>> {
        let finding = sample_finding("Lock is dropped too early", 0);
        for (verdict, tag) in [
            (CellVerdict::Clean, "clean"),
            (CellVerdict::Defect(finding.clone()), "defect"),
            (CellVerdict::OutOfScope, "out-of-scope"),
        ] {
            let report = RegionReport {
                region: RegionId(0),
                note: "traced the guard through both drops".to_owned(),
                cells: vec![(AspectId("concurrency".to_owned()), verdict)],
            };
            let wire = serde_json::to_string(&report).unwrap_or_default();
            assert!(
                wire.contains(&format!("\"verdict\":\"{tag}\"")),
                "the verdict tag spelling is pinned: {wire}"
            );
            let back: RegionReport =
                serde_json::from_str(&wire).map_err(|err| format!("wire {wire}: {err}"))?;
            assert_eq!(
                serde_json::to_string(&back).unwrap_or_default(),
                wire,
                "the report re-serializes identically"
            );
        }
        let defect_wire = serde_json::to_string(&CellVerdict::Defect(finding)).unwrap_or_default();
        assert!(
            defect_wire.contains("\"claim\":\"in-diff\""),
            "claim types spell kebab-case on the wire: {defect_wire}"
        );
        Ok(())
    }

    #[test]
    fn equivalent_normalizes_judge_order_and_nothing_else() {
        let a = sample_verdict(["zai:glm-5.3", "local"]);
        let b = sample_verdict(["local", "zai:glm-5.3"]);
        assert!(
            equivalent(&a, &b),
            "reordered judges and votes are the same run"
        );
        let mut different = sample_verdict(["zai:glm-5.3", "local"]);
        different.coverage.cells_clean = 2;
        different.coverage.cells_defect = 2;
        assert!(
            !equivalent(&a, &different),
            "different coverage is different"
        );
        let mut extra_absent = sample_verdict(["zai:glm-5.3", "local"]);
        extra_absent.absent_judges = vec!["zai:glm-5.3-flash".to_owned()];
        assert!(!equivalent(&a, &extra_absent));
        let mut more_incomplete = sample_verdict(["zai:glm-5.3", "local"]);
        more_incomplete.incomplete = vec!["zai:glm-5.3-flash".to_owned()];
        assert!(
            !equivalent(&a, &more_incomplete),
            "a run with an incomplete judge is not equivalent to a complete one"
        );
        let mut skipped_tools = sample_verdict(["zai:glm-5.3", "local"]);
        skipped_tools.tools_unavailable = vec!["clippy head side: tree differs".to_owned()];
        assert!(
            !equivalent(&a, &skipped_tools),
            "a run whose deterministic layer skipped is not equivalent to one that ran"
        );
        let mut reordered = sample_verdict(["zai:glm-5.3", "local"]);
        reordered.tools_unavailable = vec!["b skipped".to_owned(), "a skipped".to_owned()];
        let mut reordered_other = sample_verdict(["zai:glm-5.3", "local"]);
        reordered_other.tools_unavailable = vec!["a skipped".to_owned(), "b skipped".to_owned()];
        assert!(
            equivalent(&reordered, &reordered_other),
            "skip lists compare order-insensitively"
        );
        let mut confirmed_lead = sample_verdict(["zai:glm-5.3", "local"]);
        confirmed_lead
            .lead_verdicts
            .insert("0/error-paths/lead".to_owned(), OracleVerdict::Confirmed);
        assert!(
            !equivalent(&a, &confirmed_lead),
            "a lead the oracle confirmed distinguishes runs"
        );
    }

    #[test]
    fn equivalent_ignores_dropped_order_and_respects_content() {
        let entry = |title: &str, reason: DropReason| Dropped {
            judge: "zai:glm-5.3".to_owned(),
            finding: sample_finding(title, 0),
            reason,
        };
        let mut first = sample_verdict(["zai:glm-5.3", "local"]);
        first.dropped = vec![
            entry(
                "Lock is dropped too early",
                DropReason::CiteOutsideMaterials,
            ),
            entry("Buffer grows unbounded", DropReason::MalformedTitle),
        ];
        let mut second = sample_verdict(["zai:glm-5.3", "local"]);
        second.dropped = vec![
            entry("Buffer grows unbounded", DropReason::MalformedTitle),
            entry(
                "Lock is dropped too early",
                DropReason::CiteOutsideMaterials,
            ),
        ];
        assert!(
            equivalent(&first, &second),
            "a pure reordering of dropped entries is the same run"
        );
        second.dropped = vec![
            entry("Buffer grows unbounded", DropReason::MalformedTitle),
            entry("Lock is dropped too early", DropReason::MalformedTitle),
        ];
        assert!(
            !equivalent(&first, &second),
            "a different drop reason is a different run"
        );
        second.dropped.pop();
        assert!(
            !equivalent(&first, &second),
            "a missing dropped entry is a different run"
        );
    }

    #[test]
    fn equivalent_respects_weak_leads_and_ignores_their_order() {
        let lead = |title: &str, reason: DropReason| WeakLead {
            judge: "zai:glm-5.3".to_owned(),
            finding: sample_finding(title, 0),
            reason,
            repaired: None,
            also_at: Vec::new(),
        };
        let mut first = sample_verdict(["zai:glm-5.3", "local"]);
        first.weak = vec![
            lead(
                "Lock is dropped too early",
                DropReason::CiteOutsideMaterials,
            ),
            lead("Buffer grows unbounded", DropReason::UnparseableEvidence),
        ];
        let mut reordered = sample_verdict(["zai:glm-5.3", "local"]);
        reordered.weak = vec![
            lead("Buffer grows unbounded", DropReason::UnparseableEvidence),
            lead(
                "Lock is dropped too early",
                DropReason::CiteOutsideMaterials,
            ),
        ];
        assert!(
            equivalent(&first, &reordered),
            "a pure reordering of weak leads is the same run"
        );
        let mut drained = sample_verdict(["zai:glm-5.3", "local"]);
        drained.weak = vec![lead(
            "Buffer grows unbounded",
            DropReason::UnparseableEvidence,
        )];
        assert!(
            !equivalent(&first, &drained),
            "a weak lead one run raised and the other lost is drift, not equivalence"
        );
        let mut changed_reason = sample_verdict(["zai:glm-5.3", "local"]);
        changed_reason.weak = vec![
            lead(
                "Lock is dropped too early",
                DropReason::CiteOutsideMaterials,
            ),
            lead("Buffer grows unbounded", DropReason::CiteOutsideMaterials),
        ];
        assert!(
            !equivalent(&first, &changed_reason),
            "a different weaken reason is a different run"
        );
    }

    #[test]
    fn oracle_and_dropped_surfaces_round_trip_with_pinned_spellings() {
        let oracle = OracleResults {
            verdicts: BTreeMap::from([
                (
                    FindingId("0/error-paths/lock".to_owned()),
                    OracleVerdict::Confirmed,
                ),
                (
                    FindingId("0/docs/buffer".to_owned()),
                    OracleVerdict::Refuted {
                        command: "cargo test -p dt".to_owned(),
                    },
                ),
            ]),
        };
        let oracle_json = serde_json::to_string(&oracle).unwrap_or_default();
        let oracle_back: OracleResults = serde_json::from_str(&oracle_json).unwrap_or_default();
        assert_eq!(oracle_back, oracle, "the oracle results round-trip");
        assert!(
            oracle_json.contains("\"confirmed\"")
                && oracle_json.contains("\"refuted\"")
                && oracle_json.contains("\"command\""),
            "the oracle wire spellings are pinned: {oracle_json}"
        );
        let mut verdict = sample_verdict(["zai:glm-5.3", "local"]);
        verdict.dropped = vec![
            Dropped {
                judge: "zai:glm-5.3".to_owned(),
                finding: sample_finding("Cite hangs outside the materials", 0),
                reason: DropReason::CiteOutsideMaterials,
            },
            Dropped {
                judge: "local".to_owned(),
                finding: sample_finding("Evidence never parsed", 0),
                reason: DropReason::UnparseableEvidence,
            },
        ];
        let json = serde_json::to_string(&verdict).unwrap_or_default();
        let back: RoundVerdict =
            serde_json::from_str(&json).unwrap_or_else(|_| sample_verdict(["x", "y"]));
        assert_eq!(back, verdict, "a verdict with dropped entries round-trips");
        assert!(
            json.contains("\"cite-outside-materials\"")
                && json.contains("\"unparseable-evidence\""),
            "the drop reason spellings are pinned: {json}"
        );
    }

    #[test]
    fn a_verdict_without_regions_and_per_file_parses_with_defaults() -> Result<(), serde_json::Error>
    {
        let verdict = sample_verdict(["zai:glm-5.3", "local"]);
        let mut value = serde_json::to_value(&verdict)?;
        if let Some(serde_json::Value::Object(coverage)) = value.get_mut("coverage") {
            coverage.remove("regions");
            coverage.remove("per_file");
        }
        if let serde_json::Value::Object(root) = &mut value {
            root.remove("tools_unavailable");
        }
        let legacy = serde_json::to_string(&value)?;
        let back: RoundVerdict = serde_json::from_str(&legacy)?;
        assert_eq!(
            back.coverage.regions, 0,
            "a legacy verdict without the new fields parses to the default"
        );
        assert!(back.coverage.per_file.is_empty());
        assert!(
            back.tools_unavailable.is_empty(),
            "a legacy verdict without the skip list parses to no skips"
        );
        assert_eq!(back.coverage.cells_total, verdict.coverage.cells_total);
        Ok(())
    }

    #[test]
    fn a_finding_without_discarded_cites_omits_the_field_and_legacy_parses_zero()
    -> Result<(), Box<dyn std::error::Error>> {
        let finding = sample_finding("Lock is dropped too early", 0);
        let json = serde_json::to_string(&finding)?;
        assert!(
            !json.contains("discarded_cites"),
            "the clean path serializes no skip counter: {json}"
        );
        let legacy = r#"{"id":"0/concurrency/lock","region":0,"aspect":"concurrency","title":"Lock is dropped too early","mechanism":"m","claim":"in-diff","evidence":[],"severity":"warning","fix_hint":null}"#;
        let back: Finding = serde_json::from_str(legacy)?;
        assert_eq!(back.discarded_cites, 0, "legacy findings default to zero");
        Ok(())
    }
}

#[cfg(test)]
mod validation_tests {
    use super::*;
    use crate::aspects::AspectRegistry;
    use crate::diff::DiffIndex;

    const DIFF: &str =
        "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,4 +1,5 @@\n ctx\n+new\n ctx\n ctx\n ctx\n";

    static SERVED: std::sync::LazyLock<ServedReads> = std::sync::LazyLock::new(ServedReads::new);

    fn setup() -> (DiffIndex, Region, AspectRegistry) {
        let index = DiffIndex::parse(DIFF).unwrap_or_default();
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 5,
            kind: RegionKind::Added,
        };
        (index, region, crate::aspects::AspectRegistry::new())
    }

    fn no_head_lines() -> BTreeMap<String, crate::judges::prompt::SnapshotWindow> {
        BTreeMap::new()
    }

    fn draft() -> FindingDraft {
        FindingDraft {
            region: RegionId(0),
            aspect: AspectId("concurrency".to_owned()),
            title: "Lock is dropped too early".to_owned(),
            mechanism: "src/a.rs:2 releases before the read at src/a.rs:4 completes".to_owned(),
            claim: ClaimType::InDiff,
            evidence: vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 2,
            }],
            severity: Severity::Warning,
            fix_hint: None,
        }
    }

    fn with(mut d: FindingDraft, f: impl FnOnce(&mut FindingDraft)) -> Finding {
        f(&mut d);
        Finding::new(d)
    }

    #[test]
    fn a_finding_whose_cite_lies_outside_the_materials_is_dropped() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 99,
            }];
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials))
        );
        let bare = with(draft(), |d| {
            d.evidence = Vec::new();
        });
        assert_eq!(
            validate_finding(&bare, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials)),
            "a finding with no evidence grounds nothing"
        );
    }

    #[test]
    fn a_mechanism_without_a_region_line_needs_its_evidence_to_anchor_one() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.mechanism = "the code is generally racy".to_owned();
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Ok(()),
            "the structured evidence cites src/a.rs:2, a line of the region"
        );
        let narrow = Region {
            file: "src/a.rs".to_owned(),
            start: 3,
            end: 3,
            kind: RegionKind::Added,
        };
        assert_eq!(
            validate_finding(&finding, &narrow, &authority, &aspects),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine,
            )),
            "line 2 is admitted but lies outside a region that spans only line 3"
        );
        let outside = with(draft(), |d| {
            d.mechanism = "src/other.rs:3 shows the bug".to_owned();
        });
        assert_eq!(
            validate_finding(&outside, &narrow, &authority, &aspects),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine,
            ))
        );
    }

    #[test]
    fn a_repaired_title_keeps_the_defect_class() {
        let mechanism = "pending.tick() drops the future; nothing awaits it".to_owned();
        let mut finding = with(draft(), |d| {
            d.title =
                "Dropped await: a title that ran well past the limit the contract sets".to_owned();
            d.mechanism = mechanism.clone();
        });
        assert_eq!(
            repaired_title(&finding).as_deref(),
            Some("Dropped await: pending.tick() drops the future")
        );
        finding.title = "in test_notified_after_reset, line 253 changes".to_owned();
        assert_eq!(
            repaired_title(&finding).as_deref(),
            Some("pending.tick() drops the future"),
            "a title without a class prefix gains none"
        );
    }

    const DIFF_SPAN: &str = "--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,4 +1,7 @@\n ctx\n+new one\n+new two\n+new three\n ctx\n ctx\n ctx\n";

    fn setup_span() -> (DiffIndex, Region, AspectRegistry) {
        let index = DiffIndex::parse(DIFF_SPAN).unwrap_or_default();
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 7,
            kind: RegionKind::File,
        };
        (index, region, AspectRegistry::new())
    }

    fn cite(file: &str, line: u32) -> Cite {
        Cite {
            file: file.to_owned(),
            line,
        }
    }

    fn anchored(
        mechanism: &str,
        index: &DiffIndex,
        region: &Region,
        served: &ServedReads,
    ) -> Result<(), FindingFailure> {
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index,
            snapshots: &snapshots,
            served,
        };
        if mechanism_cites_region(mechanism, region, &authority) {
            Ok(())
        } else {
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine,
            ))
        }
    }

    #[test]
    fn every_prose_cite_form_anchors_a_finding_to_the_region() {
        let (index, region, _) = setup_span();
        assert_eq!(
            index.added_lines("src/a.rs"),
            vec![2, 3, 4],
            "the fixture adds exactly lines 2-4"
        );
        for mechanism in [
            "src/a.rs:3-4 swaps the order",
            "a.rs:3-4 swaps the order",
            "the read at a.rs:3 precedes the write",
            "the write (a.rs:3). lands first",
            "a.rs:3–4 swaps the order",
            "the read (3) precedes the write",
            "run()'s doc (2-4) promises ordering",
            "the write at line 3 lands first",
            "the write at Line 3 lands first",
            "lines 3-4 swap the order",
            "at 3 the write lands first",
            "the reads (3, 4) race",
            "the reads (2, 4-5) race",
            "the reads (a.rs:3, 4) race",
            "the reads (a.rs:3-4, 2) race",
            "lines 3 and 4 race",
            "the reads (~3-4) race",
            "about ~3 the write lands",
            "line ~3 is the bug",
            "the flush (L3) awaits the guard",
            "the flush at L3 awaits the guard",
            "the flush (l4) awaits the guard",
            "(≈3) races",
            "the reads ( 3 ) race",
            "src/a.rs:3 precedes the write",
            "a.rs:6-9 span the hunks",
            "a.rs:3 and a.rs:3 repeat",
            "the reads (a.rs:3, 6-9) race",
            "f(a.rs:3, 4) races",
            "the diff adds a blank doc line at :3",
            "src/other.rs:9 is context; a.rs:4 is the bug",
        ] {
            assert_eq!(
                anchored(mechanism, &index, &region, &SERVED),
                Ok(()),
                "this prose anchors to the region: {mechanism:?}"
            );
        }
    }

    #[test]
    fn prose_without_a_region_line_still_fails_the_gate() {
        let (index, region, _) = setup_span();
        for mechanism in [
            "the code is generally racy",
            "src/other.rs:3 shows the bug",
            "3 retries over 2 judges after 80 chars",
            "shipped (2019-2024) and still wrong",
            "renders at 80x24 where the composer breaks",
            "with_capacity(3) is too small",
            "（3） is a full-width cite",
            "foo:12 is a ratio",
            "a.rs:5-3 is inverted",
            "deadline 3 is too tight",
            "#7 and PR #12 are the issues",
            "ratio 2:3 is kept",
            "time 12:30 is pinned",
            "xL3 is a label",
            "L3 flush=None and the guard is Some",
            "L1 cache and L2 norm are unchanged",
            "the pause is ~20ms",
            "at large the buffer grows",
            "the reads (6-9) race",
            "saturating_sub(1, 3) underflows",
            "a.rs:3-99999999999 overflows",
        ] {
            assert_eq!(
                anchored(mechanism, &index, &region, &SERVED),
                Err(FindingFailure::Weaken(
                    DropReason::MechanismCitesNoRegionLine
                )),
                "this prose anchors nothing: {mechanism:?}"
            );
        }
    }

    #[test]
    fn a_cite_inside_the_span_but_outside_the_materials_does_not_anchor() {
        let (index, _, aspects) = setup_span();
        let region = Region {
            file: "README.md".to_owned(),
            start: 1,
            end: u32::MAX,
            kind: RegionKind::Repo,
        };
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.mechanism = "README.md:5 is the bug".to_owned();
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            ))
        );
    }

    #[test]
    fn a_served_window_admits_a_mechanism_cite_outside_the_span() {
        let (index, region, _) = setup_span();
        let served: ServedReads = BTreeMap::from([("src/a.rs".to_owned(), vec![(10, 20)])]);
        assert_eq!(
            anchored("a.rs:12 is the bug", &index, &region, &served),
            Ok(())
        );
        assert_eq!(
            anchored("a.rs:21 is the bug", &index, &region, &served),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            ))
        );
    }

    #[test]
    fn a_range_anchors_by_overlapping_the_region_even_when_both_ends_sit_outside() {
        let (index, _, _) = setup_span();
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 3,
            end: 4,
            kind: RegionKind::Added,
        };
        assert_eq!(
            anchored("a.rs:2-5 covers the guard", &index, &region, &SERVED),
            Ok(()),
            "the added lines inside the straddling range anchor it"
        );
        assert_eq!(
            anchored("a.rs:6-9 misses the guard", &index, &region, &SERVED),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            )),
            "a range that never reaches the region anchors nothing"
        );
        let served: ServedReads = BTreeMap::from([("src/a.rs".to_owned(), vec![(10, 20)])]);
        assert_eq!(
            anchored("a.rs:9-12 leaks", &index, &region, &served),
            Ok(()),
            "a served window that overlaps the range anchors it outside the region"
        );
        assert_eq!(
            anchored("a.rs:21-22 leaks", &index, &region, &served),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            )),
            "a range past every served window anchors nothing"
        );
    }

    #[test]
    fn interval_anchoring_agrees_with_line_by_line_admission() {
        let (index, _, _) = setup_span();
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 2,
            end: 6,
            kind: RegionKind::File,
        };
        let served: ServedReads = BTreeMap::from([("src/a.rs".to_owned(), vec![(10, 20)])]);
        let snapshots: BTreeMap<String, crate::judges::prompt::SnapshotWindow> =
            BTreeMap::from([(
                "src/a.rs".to_owned(),
                crate::judges::prompt::SnapshotWindow::line_window(1000),
            )]);
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &served,
        };
        for lo in 0..=30u32 {
            for hi in lo..=30u32 {
                let span = Span {
                    file: "src/a.rs".to_owned(),
                    lo,
                    hi,
                };
                let oracle = (lo..=hi).any(|line| {
                    let cite = Cite {
                        file: "src/a.rs".to_owned(),
                        line,
                    };
                    (line >= region.start && line <= region.end && authority.admits(&region, &cite))
                        || authority.served_admits(&cite.file, cite.line)
                });
                assert_eq!(
                    span_anchors(&span, &region, &authority),
                    oracle,
                    "span {lo}-{hi}"
                );
            }
        }
        let other = Span {
            file: "src/other.rs".to_owned(),
            lo: 2,
            hi: 4,
        };
        assert!(
            !span_anchors(&other, &region, &authority),
            "a span in another file never anchors"
        );
    }

    #[test]
    fn a_cite_spanning_the_whole_line_space_anchors_without_a_visit_per_line() {
        let (index, _, aspects) = setup_span();
        let region = Region {
            file: "README.md".to_owned(),
            start: 1,
            end: u32::MAX,
            kind: RegionKind::Repo,
        };
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.mechanism = "README.md:1-4294967295 covers it".to_owned();
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            )),
            "nothing of README.md is admitted, so the span anchors nothing — promptly"
        );
        let with_readme =
            DiffIndex::parse("--- a/README.md\n+++ b/README.md\n@@ -0,0 +1,1 @@\n+title\n")
                .unwrap_or_default();
        let authority = CiteAuthority {
            index: &with_readme,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.mechanism = "README.md:1-4294967295 covers it".to_owned();
            d.evidence = vec![cite("README.md", 1)];
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Ok(()),
            "one admitted line anywhere inside the span anchors it — promptly"
        );
    }

    #[test]
    fn the_mechanism_gate_runs_after_the_title_and_evidence_gates() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let long = with(draft(), |d| {
            d.title = "x".repeat(MAX_TITLE_CHARS + 1);
            d.mechanism = "the code is generally racy".to_owned();
        });
        assert_eq!(
            validate_finding(&long, &region, &authority, &aspects),
            Err(FindingFailure::Drop(DropReason::MalformedTitle))
        );
        let bare = with(draft(), |d| {
            d.evidence = Vec::new();
            d.mechanism = "the code is generally racy".to_owned();
        });
        assert_eq!(
            validate_finding(&bare, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials))
        );
    }

    #[test]
    fn mine_cites_expands_ranges_keeps_paths_verbatim_and_skips_garbage() {
        assert_eq!(
            mine_cites("a.rs:3-4 and src/b.rs:7 and b.rs:9-9"),
            vec![
                cite("a.rs", 3),
                cite("a.rs", 4),
                cite("src/b.rs", 7),
                cite("b.rs", 9)
            ]
        );
        assert_eq!(
            mine_cites("see a.rs:3, b.rs:4"),
            vec![cite("a.rs", 3), cite("b.rs", 4)]
        );
        assert_eq!(
            mine_cites("the write (a.rs:3). lands"),
            vec![cite("a.rs", 3)]
        );
        assert_eq!(mine_cites("export.rs:114)."), vec![cite("export.rs", 114)]);
        assert_eq!(mine_cites("a.rs:5-3 is inverted"), Vec::new());
        assert_eq!(mine_cites("foo:12 and a.rs:3x"), Vec::new());
        assert_eq!(
            mine_cites("a.rs:3 and a.rs:3 repeat"),
            vec![cite("a.rs", 3)]
        );
        assert_eq!(
            mine_cites("C:\\repo\\src\\guard.rs:12 leaks"),
            vec![cite("C:\\repo\\src\\guard.rs", 12)]
        );
        assert_eq!(mine_cites("a.rs:3-99999999999 overflows"), Vec::new());
        assert_eq!(
            mine_cites("a.rs:3-token stays a line"),
            vec![cite("a.rs", 3)]
        );
        assert_eq!(
            mine_cites("about ~3 the write lands and (4) and at 2"),
            Vec::new(),
            "bare references are resolved against a region, never mined raw"
        );
    }

    #[test]
    fn mine_region_cites_resolves_only_against_the_region() {
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 7,
            kind: RegionKind::File,
        };
        assert_eq!(
            mine_region_cites("b.rs:3 and a.rs:4", &region),
            vec![cite("src/a.rs", 4)]
        );
        assert_eq!(
            mine_region_cites("src/other.rs:9, 10", &region),
            vec![cite("src/other.rs", 9), cite("src/other.rs", 10)]
        );
        assert_eq!(
            mine_region_cites("lines 3 and 4 race", &region),
            vec![cite("src/a.rs", 3), cite("src/a.rs", 4)]
        );
        assert_eq!(mine_region_cites("(2019-2024)", &region), Vec::new());
        assert_eq!(
            mine_region_cites("(6-9)", &region),
            Vec::new(),
            "a bare range must lie wholly inside the span"
        );
        assert_eq!(
            mine_region_cites("a.rs:6-9", &region),
            vec![cite("src/a.rs", 6), cite("src/a.rs", 9)],
            "a path range keeps both endpoints; admission decides"
        );
        assert_eq!(
            mine_region_cites("(a.rs:3, 6-9)", &region),
            vec![
                cite("src/a.rs", 3),
                cite("src/a.rs", 6),
                cite("src/a.rs", 9)
            ],
            "a continuation range with an explicit file is not bound to the region span"
        );
        assert_eq!(
            mine_region_cites("a.rs:2 , 3 race", &region),
            vec![cite("src/a.rs", 2), cite("src/a.rs", 3)],
            "spaces before the comma keep the file context for the continuation"
        );
        assert_eq!(
            mine_region_cites("a.rs:2 x, 3 race", &region),
            vec![cite("src/a.rs", 2)],
            "a word between the cite and the comma breaks the continuation"
        );
        assert_eq!(
            mine_region_cites("(src/other.rs:9, 10-12)", &region),
            vec![
                cite("src/other.rs", 9),
                cite("src/other.rs", 10),
                cite("src/other.rs", 12)
            ]
        );
        assert_eq!(
            mine_region_cites("f(a.rs:3, 4)", &region),
            vec![cite("src/a.rs", 3), cite("src/a.rs", 4)],
            "a call's comma continues a list only when a path was cited inside it"
        );
        assert_eq!(
            mine_region_cites("saturating_sub(1, 3)", &region),
            Vec::new(),
            "a call's numeric argument is not a line reference"
        );
        let wide = Region {
            file: "src/a.rs".to_owned(),
            start: 2600,
            end: 2700,
            kind: RegionKind::File,
        };
        assert_eq!(
            mine_region_cites("at lines 2640-2643 fails", &wide),
            vec![cite("src/a.rs", 2640), cite("src/a.rs", 2643)]
        );
        let bare = Region {
            file: "Cargo.toml".to_owned(),
            start: 1,
            end: 20,
            kind: RegionKind::File,
        };
        assert_eq!(
            mine_region_cites("Cargo.toml:14 and (15)", &bare),
            vec![cite("Cargo.toml", 14), cite("Cargo.toml", 15)]
        );
    }

    #[test]
    fn a_region_file_without_punctuation_is_recognized_by_its_exact_name_or_basename() {
        let (index, _, _) = setup_span();
        let makefile = Region {
            file: "build/Makefile".to_owned(),
            start: 1,
            end: 7,
            kind: RegionKind::File,
        };
        let served: ServedReads = BTreeMap::from([("build/Makefile".to_owned(), vec![(10, 20)])]);
        assert_eq!(
            anchored("Makefile:12 runs cargo", &index, &makefile, &served),
            Ok(())
        );
        assert_eq!(
            anchored("foo:12 is a ratio", &index, &makefile, &served),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            ))
        );
        assert_eq!(
            mine_region_cites("Makefile:12 runs cargo", &makefile),
            vec![cite("build/Makefile", 12)],
            "the basename resolves to the region file's full path"
        );
        assert_eq!(
            mine_cites("Makefile:12 runs cargo"),
            Vec::new(),
            "the raw miner keeps its punctuation rule"
        );
        let source = Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 7,
            kind: RegionKind::File,
        };
        assert_eq!(
            mine_region_cites("Makefile:220 and foo:12", &source),
            Vec::new(),
            "an exact name never resolves for a different region"
        );
        assert_eq!(
            mine_region_cites("build/Makefile:12", &makefile),
            vec![cite("build/Makefile", 12)],
            "the full path still resolves"
        );
    }

    #[test]
    fn parse_line_span_reads_a_whole_line_or_range_and_nothing_else() {
        assert_eq!(parse_line_span("12"), Some((12, None)));
        assert_eq!(parse_line_span(" 3-4 "), Some((3, Some(4))));
        assert_eq!(parse_line_span("6–7"), Some((6, Some(7))));
        assert_eq!(parse_line_span("5-3"), None);
        assert_eq!(parse_line_span("x-y"), None);
        assert_eq!(parse_line_span("3x"), None);
        assert_eq!(parse_line_span("3-99999999999"), None);
        assert_eq!(parse_line_span(""), None);
    }

    #[test]
    fn full_width_parentheses_and_non_ascii_prose_are_read_but_never_count_as_bare_cites() {
        let (index, region, _) = setup_span();
        assert_eq!(
            anchored("（3） et «une chaîne»", &index, &region, &SERVED),
            Err(FindingFailure::Weaken(
                DropReason::MechanismCitesNoRegionLine
            ))
        );
        assert_eq!(
            anchored(
                "l'écriture à a.rs:4 précède la lecture",
                &index,
                &region,
                &SERVED
            ),
            Ok(())
        );
    }

    #[test]
    fn the_scanner_never_panics_on_arbitrary_prose() {
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 7,
            kind: RegionKind::File,
        };
        let alphabet: Vec<char> = "a./:-()3 4x,'\"()\u{2013}line at".chars().collect();
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..1000 {
            let len = (seed % 200) as usize;
            let text: String = (0..len)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    alphabet
                        .get((seed >> 33) as usize % alphabet.len())
                        .copied()
                        .unwrap_or('a')
                })
                .collect();
            for found in mine_cites(&text)
                .into_iter()
                .chain(mine_region_cites(&text, &region))
            {
                assert!(!found.file.is_empty(), "a cite never has an empty path");
            }
        }
    }

    #[test]
    fn an_assumption_above_suggestion_is_dropped() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.claim = ClaimType::ExternalAssumption;
            d.severity = Severity::Warning;
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Drop(DropReason::AssumptionNotCapped))
        );
        let capped = with(draft(), |d| {
            d.claim = ClaimType::ExternalAssumption;
            d.severity = Severity::Suggestion;
        });
        assert_eq!(
            validate_finding(&capped, &region, &authority, &aspects),
            Ok(())
        );
    }

    #[test]
    fn a_finding_above_the_aspect_ceiling_is_dropped() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.aspect = AspectId("docs".to_owned());
            d.mechanism = "src/a.rs:2 contradicts the doc at src/a.rs:3".to_owned();
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Drop(DropReason::SeverityAboveAspectCeiling))
        );
        let tests_aspect = with(draft(), |d| {
            d.aspect = AspectId("tests".to_owned());
        });
        assert_eq!(
            validate_finding(&tests_aspect, &region, &authority, &aspects),
            Ok(()),
            "warning sits at the tests ceiling"
        );
    }

    #[test]
    fn a_malformed_title_is_dropped() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let empty = with(draft(), |d| d.title = "   ".to_owned());
        assert_eq!(
            validate_finding(&empty, &region, &authority, &aspects),
            Err(FindingFailure::Drop(DropReason::MalformedTitle))
        );
        let long = with(draft(), |d| {
            d.title = "x".repeat(81);
        });
        assert_eq!(
            validate_finding(&long, &region, &authority, &aspects),
            Err(FindingFailure::Drop(DropReason::MalformedTitle))
        );
    }

    #[test]
    fn a_valid_finding_passes_all_five() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = Finding::new(draft());
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Ok(())
        );
    }

    #[test]
    fn an_unknown_aspect_fails_closed() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.aspect = AspectId("vibes".to_owned());
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Drop(DropReason::SeverityAboveAspectCeiling)),
            "an unregistered aspect has a nitpick ceiling"
        );
    }

    fn file_region() -> Region {
        Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 40,
            kind: RegionKind::File,
        }
    }

    #[test]
    fn a_file_region_admits_a_cite_outside_the_hunks_inside_the_file() {
        let (index, _, aspects) = setup();
        let snapshots = BTreeMap::from([(
            "src/a.rs".to_owned(),
            crate::judges::prompt::SnapshotWindow::line_window(40),
        )]);
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 12,
            }];
            d.mechanism =
                "src/a.rs:12 releases before the read at src/a.rs:14 completes".to_owned();
        });
        assert_eq!(
            validate_finding(&finding, &file_region(), &authority, &aspects),
            Ok(()),
            "deep and full scope regions were given the whole head snapshot, so its lines admit"
        );
    }

    #[test]
    fn an_added_region_never_admits_a_line_outside_the_hunks() {
        let (index, region, aspects) = setup();
        let snapshots = BTreeMap::from([(
            "src/a.rs".to_owned(),
            crate::judges::prompt::SnapshotWindow::line_window(40),
        )]);
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let finding = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 12,
            }];
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials)),
            "the diff scope's hunk-only authority is unchanged by head snapshots"
        );
    }

    #[test]
    fn a_file_region_still_drops_cites_beyond_the_file_or_without_a_snapshot() {
        let (index, _, aspects) = setup();
        let snapshots = BTreeMap::from([(
            "src/a.rs".to_owned(),
            crate::judges::prompt::SnapshotWindow::line_window(40),
        )]);
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let beyond = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 41,
            }];
            d.mechanism = "src/a.rs:41 ends past the snapshot".to_owned();
        });
        assert_eq!(
            validate_finding(&beyond, &file_region(), &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials)),
            "a cite past the head file's last line grounds nothing"
        );
        let snapshots = no_head_lines();
        let bare_authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let in_file = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 12,
            }];
            d.mechanism = "src/a.rs:12 releases before the read".to_owned();
        });
        assert_eq!(
            validate_finding(&in_file, &file_region(), &bare_authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials)),
            "without a recorded snapshot length the file falls back to diff-only authority"
        );
    }

    #[test]
    fn a_tool_served_line_admits_a_cite_any_region_kind() {
        let (index, region, aspects) = setup();
        let mut served = ServedReads::new();
        served.insert("src/a.rs".to_owned(), vec![(800, 1200)]);
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &served,
        };
        let finding = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 950,
            }];
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Ok(()),
            "a cite into a window the judge's own tool served is grounded in any scope"
        );
    }

    #[test]
    fn a_mechanism_citing_a_served_line_of_the_region_file_passes() {
        let (index, region, aspects) = setup();
        let mut served = ServedReads::new();
        served.insert("src/a.rs".to_owned(), vec![(40, 60)]);
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &served,
        };
        let finding = with(draft(), |d| {
            d.mechanism = "src/a.rs:52 breaks the contract the region changes".to_owned();
        });
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Ok(()),
            "a mechanism walking to a served line of the region's file is a walk the judge saw"
        );
    }

    #[test]
    fn a_file_region_admits_only_the_snapshot_window_for_long_files() {
        let (index, _, aspects) = setup();
        let snapshots = BTreeMap::from([(
            "src/a.rs".to_owned(),
            crate::judges::prompt::SnapshotWindow::line_window(1000),
        )]);
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let region = Region {
            file: "src/a.rs".to_owned(),
            start: 1,
            end: 1000,
            kind: RegionKind::File,
        };
        let tail = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 950,
            }];
            d.mechanism = "src/a.rs:950 sits in the tail the judge did see".to_owned();
        });
        assert_eq!(
            validate_finding(&tail, &region, &authority, &aspects),
            Ok(()),
            "a cite inside the truncated snapshot's tail window grounds"
        );
        let middle = with(draft(), |d| {
            d.evidence = vec![Cite {
                file: "src/a.rs".to_owned(),
                line: 500,
            }];
            d.mechanism = "src/a.rs:500 hides in the truncated middle".to_owned();
        });
        assert_eq!(
            validate_finding(&middle, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials)),
            "a cite into lines the judge's materials never contained weakens, not validates"
        );
    }

    #[test]
    fn evidence_that_never_parses_drops_as_unparseable_not_outside_materials() {
        let (index, region, aspects) = setup();
        let snapshots = no_head_lines();
        let authority = CiteAuthority {
            index: &index,
            snapshots: &snapshots,
            served: &SERVED,
        };
        let mut finding = Finding::new(draft());
        finding.evidence = Vec::new();
        finding.discarded_cites = 2;
        assert_eq!(
            validate_finding(&finding, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::UnparseableEvidence)),
            "the model misused the file:line contract, which is not the same as citing nothing"
        );
        let mut untouched = Finding::new(draft());
        untouched.evidence = Vec::new();
        assert_eq!(
            validate_finding(&untouched, &region, &authority, &aspects),
            Err(FindingFailure::Weaken(DropReason::CiteOutsideMaterials)),
            "a finding that sent no evidence at all keeps its old bucket"
        );
    }
}
