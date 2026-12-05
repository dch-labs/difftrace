//! A real dch finding that the cite scanner demoted as
//! mechanism-cites-no-region-line validates against its own region; the
//! same region still rejects a hand-waving mechanism.

use std::collections::BTreeMap;
use std::error::Error;

use difftrace::aspects::AspectRegistry;
use difftrace::contracts::{
    AspectId, Cite, CiteAuthority, ClaimType, DropReason, Finding, FindingDraft, FindingFailure,
    Region, RegionId, ServedReads, Severity, mine_region_cites, validate_finding,
};
use difftrace::diff::DiffIndex;
use difftrace::diff::regions::file_spans;

const DIFF: &str = include_str!("fixtures/dch-otlp-headers/full.diff");
const FINDING: &str = include_str!("fixtures/dch-otlp-headers/finding.json");
const REGION_FILE: &str = "crates/dch-telemetry/src/config.rs";

#[derive(serde::Deserialize)]
struct Recorded {
    mechanism: String,
    evidence: Vec<Cite>,
    title: String,
    severity: Severity,
    aspect: String,
    claim: ClaimType,
}

fn recorded() -> Result<Recorded, serde_json::Error> {
    serde_json::from_str(FINDING)
}

fn region(index: &DiffIndex) -> Result<Region, String> {
    file_spans(index)
        .into_iter()
        .find(|region| region.file == REGION_FILE)
        .ok_or_else(|| format!("the recorded diff carries no {REGION_FILE} region"))
}

type Validated = (Result<(), FindingFailure>, Vec<Cite>);

fn validate(mechanism: &str) -> Result<Validated, Box<dyn Error>> {
    let recorded = recorded()?;
    let index = DiffIndex::parse(DIFF)?;
    let region = region(&index)?;
    let snapshots = BTreeMap::new();
    let served = ServedReads::new();
    let authority = CiteAuthority {
        index: &index,
        snapshots: &snapshots,
        served: &served,
    };
    for cite in &recorded.evidence {
        assert!(
            authority.admits(&region, cite),
            "recorded evidence {}:{} is an added line of the diff",
            cite.file,
            cite.line
        );
    }
    let finding = Finding::new(FindingDraft {
        region: RegionId(0),
        aspect: AspectId(recorded.aspect.clone()),
        title: recorded.title.clone(),
        mechanism: mechanism.to_owned(),
        claim: recorded.claim,
        evidence: recorded.evidence.clone(),
        severity: recorded.severity,
        fix_hint: None,
    });
    let mined = mine_region_cites(mechanism, &region);
    Ok((
        validate_finding(&finding, &region, &authority, &AspectRegistry::new()),
        mined,
    ))
}

#[test]
fn the_recorded_otlp_headers_finding_validates_against_its_region() -> Result<(), Box<dyn Error>> {
    let recorded = recorded()?;
    let (outcome, mined) = validate(&recorded.mechanism)?;
    assert_eq!(outcome, Ok(()), "the real mechanism anchors to the region");
    assert!(
        mined
            .iter()
            .any(|cite| cite.file == REGION_FILE && (621..=626).contains(&cite.line)),
        "the range cite config.rs:621-626 resolves to the region file: {mined:?}"
    );
    assert!(
        mined
            .iter()
            .any(|cite| cite.file == REGION_FILE && cite.line == 646),
        "the range cite config.rs:646-650 resolves to the region file: {mined:?}"
    );
    Ok(())
}

#[test]
fn the_same_region_still_rejects_a_hand_waving_mechanism() -> Result<(), Box<dyn Error>> {
    let (outcome, mined) = validate("the code is generally racy")?;
    assert_eq!(mined, Vec::new(), "nothing is mined from hand-waving");
    assert_eq!(
        outcome,
        Err(FindingFailure::Weaken(
            DropReason::MechanismCitesNoRegionLine
        ))
    );
    Ok(())
}
