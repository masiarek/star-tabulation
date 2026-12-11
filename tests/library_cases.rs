//! One test per single-winner STAR case in star-voting-library.
//!
//! * `expected_winner::<case>`: our winner equals the case's answer key
//!   (`expected_winners:` in the YAML).
//! * `reference_count::<case>`: the whole count, not just the winner,
//!   matches the library's reference engine (`result_json.py`): every total,
//!   the two finalists, the runoff tally, and which tiebreak rung decided each
//!   round. A winner-only key cannot see a right winner reached by a wrong path.
//! * `bettervoting::<case>`: our winner equals the winner BetterVoting
//!   itself recorded in the saved `_bv_export.json`. Races BetterVoting
//!   settled by its *random* floor are listed but ignored: a coin toss is
//!   not a function of the ballots, so there is nothing to agree with.
//!
//! Fixtures live in tests/data (regenerate with tools/export_cases.py).
//! Run one case: `cargo test --test library_cases -- ice_cream`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use libtest_mimic::{Arguments, Failed, Trial};
use serde::Deserialize;
use star_tabulation::{ElectionDocument, Round, Rung, StarResult};

/// Fewer than this many cases means the fixtures went missing, not that
/// everything passed.
const MIN_CASES: usize = 250;

#[derive(Deserialize)]
struct IndexEntry {
    library_path: String,
    #[serde(default)]
    reference: Option<Reference>,
    #[serde(default)]
    bettervoting: Option<BetterVoting>,
}

/// The reference engine's count, keyed by candidate id.
#[derive(Deserialize, Clone)]
struct Reference {
    winner: String,
    totals: BTreeMap<String, u64>,
    finalists: Vec<String>,
    tiebreaks: Vec<RefTiebreak>,
    runoff: Option<RefRunoff>,
}

#[derive(Deserialize, Clone)]
struct RefTiebreak {
    stage: String,
    rung: String,
    tied: Vec<String>,
}

#[derive(Deserialize, Clone)]
struct RefRunoff {
    votes: BTreeMap<String, u64>,
    equal_support: u64,
}

#[derive(Deserialize, Clone)]
struct BetterVoting {
    election_id: String,
    winner: String,
    tie_break_type: Option<String>,
}

fn main() {
    let args = Arguments::from_args();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let index: BTreeMap<String, IndexEntry> =
        serde_json::from_str(&fs::read_to_string(data.join("index.json")).unwrap()).unwrap();

    let mut cases: Vec<PathBuf> = fs::read_dir(data.join("cases"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    cases.sort();

    let mut trials = Vec::new();
    let total = cases.len();
    let indexed = index.len();
    trials.push(Trial::test("corpus::complete", move || {
        if total < MIN_CASES {
            return Err(format!("only {total} case files; expected at least {MIN_CASES}").into());
        }
        if total != indexed {
            return Err(format!("{total} case files but {indexed} index entries").into());
        }
        Ok(())
    }));

    for path in cases {
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let Some(entry) = index.get(&name) else {
            let n = name.clone();
            trials.push(Trial::test(format!("corpus::indexed::{name}"), move || {
                Err(format!("{n} is not in index.json").into())
            }));
            continue;
        };
        let origin = entry.library_path.clone();

        let (p, o) = (path.clone(), origin.clone());
        trials.push(Trial::test(format!("expected_winner::{name}"), move || {
            let (doc, result) = count(&p)?;
            let want = doc
                .expected_winner()
                .ok_or("the fixture has no single-winner answer key")?;
            check(&doc, &result, want, &o, "the case's answer key")
        }));

        if let Some(reference) = entry.reference.clone() {
            let (p, o) = (path.clone(), origin.clone());
            trials.push(Trial::test(format!("reference_count::{name}"), move || {
                let (doc, result) = count(&p)?;
                compare_reference(&doc, &result, &reference)
                    .map_err(|diffs| format!("{o}\n  {}", diffs.join("\n  ")).into())
            }));
        }

        if let Some(bv) = entry.bettervoting.clone() {
            let random = bv.tie_break_type.as_deref() == Some("random");
            let (p, o) = (path.clone(), origin.clone());
            trials.push(
                Trial::test(format!("bettervoting::{name}"), move || {
                    let (doc, result) = count(&p)?;
                    let who = format!("BetterVoting's result for election {}", bv.election_id);
                    check(&doc, &result, &bv.winner, &o, &who)
                })
                .with_ignored_flag(random),
            );
        }
    }

    libtest_mimic::run(&args, trials).exit();
}

fn count(path: &Path) -> Result<(ElectionDocument, StarResult), Failed> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let doc = ElectionDocument::from_json(&text).map_err(|e| e.to_string())?;
    let result = doc.tabulate().map_err(|e| e.to_string())?;
    Ok((doc, result))
}

fn check(
    doc: &ElectionDocument,
    r: &StarResult,
    want_id: &str,
    origin: &str,
    against: &str,
) -> Result<(), Failed> {
    if doc.id(r.winner) == want_id {
        return Ok(());
    }
    let label = |c: usize| format!("{} ({})", doc.name(c), r.total_scores[c]);
    let mut msg = format!(
        "{origin}\n  winner {} but {against} says {want_id}\n",
        doc.name(r.winner)
    );
    if let (Some([a, b]), Some(ro)) = (r.finalists, r.runoff.as_ref()) {
        msg += &format!(
            "  finalists {} vs {}; runoff {}–{} (equal support {})\n",
            label(a),
            label(b),
            ro.votes[0],
            ro.votes[1],
            ro.equal_support
        );
    }
    for t in &r.tiebreaks {
        let names: Vec<_> = t.tied.iter().map(|&c| doc.name(c)).collect();
        msg += &format!(
            "  {} tiebreak by {}: {:?} -> values {:?}\n",
            t.round, t.rung, names, t.values
        );
    }
    Err(msg.into())
}

/// Every way our count differs from the reference engine's.
fn compare_reference(
    doc: &ElectionDocument,
    r: &StarResult,
    want: &Reference,
) -> Result<(), Vec<String>> {
    let mut diffs = Vec::new();
    let id = |c: usize| doc.id(c).to_string();

    if id(r.winner) != want.winner {
        diffs.push(format!(
            "winner {} but reference {}",
            id(r.winner),
            want.winner
        ));
    }
    for (c, &total) in r.total_scores.iter().enumerate() {
        if want.totals.get(doc.id(c)) != Some(&total) {
            diffs.push(format!(
                "total for {} is {total}, reference {:?}",
                id(c),
                want.totals.get(doc.id(c))
            ));
        }
    }
    let ours: BTreeSet<String> = r.finalists.iter().flatten().map(|&c| id(c)).collect();
    let theirs: BTreeSet<String> = want.finalists.iter().cloned().collect();
    if ours != theirs {
        diffs.push(format!("finalists {ours:?}, reference {theirs:?}"));
    }
    if let (Some(ro), Some(want_ro)) = (r.runoff.as_ref(), want.runoff.as_ref()) {
        for (i, &c) in ro.finalists.iter().enumerate() {
            if want_ro.votes.get(doc.id(c)) != Some(&ro.votes[i]) {
                diffs.push(format!(
                    "runoff votes for {} = {}, reference {:?}",
                    id(c),
                    ro.votes[i],
                    want_ro.votes.get(doc.id(c))
                ));
            }
        }
        if ro.equal_support != want_ro.equal_support {
            diffs.push(format!(
                "equal support {}, reference {}",
                ro.equal_support, want_ro.equal_support
            ));
        }
    }

    // The reference lists one entry per tied stage: the group that first tied
    // and the rung that finally settled it.
    for (round, stage, decided_by) in [
        (Round::Scoring, "finalists", Some(r.scoring_decided_by)),
        (Round::Runoff, "winner", r.runoff_decided_by),
    ] {
        let ours = r.tiebreaks.iter().find(|t| t.round == round).map(|first| {
            let tied: BTreeSet<String> = first.tied.iter().map(|&c| id(c)).collect();
            (rung_name(decided_by.unwrap()), tied)
        });
        let theirs = want.tiebreaks.iter().find(|t| t.stage == stage).map(|t| {
            (
                t.rung.clone(),
                t.tied.iter().cloned().collect::<BTreeSet<_>>(),
            )
        });
        if ours != theirs {
            diffs.push(format!("{stage} tiebreak {ours:?}, reference {theirs:?}"));
        }
    }

    if diffs.is_empty() { Ok(()) } else { Err(diffs) }
}

fn rung_name(rung: Rung) -> String {
    match rung {
        Rung::TotalScore => "score",
        Rung::HeadToHead => "head-to-head",
        Rung::FiveStar => "five-star",
        Rung::Lot => "lot",
    }
    .to_string()
}
