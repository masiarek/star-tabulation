//! `star-tabulate <election.json>...`: count single-winner STAR elections
//! written in star-voting-library's election JSON and print the rounds.
//!
//! Make the JSON from a library case with:
//!   starvote_larry_hastings.py <case>.yaml --emit-election-json > case.json

use std::process::ExitCode;

use star_tabulation::{ElectionDocument, StarResult, TieBreak};

fn main() -> ExitCode {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() || files.iter().any(|f| f == "-h" || f == "--help") {
        eprintln!("usage: star-tabulate <election.json>...");
        return ExitCode::from(2);
    }
    let mut failed = false;
    for (i, file) in files.iter().enumerate() {
        if i > 0 {
            println!();
        }
        match run(file) {
            Ok(matches_key) => failed |= !matches_key,
            Err(e) => {
                eprintln!("{file}: {e}");
                failed = true;
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Print one election. Returns false if it contradicts its own answer key.
fn run(file: &str) -> Result<bool, Box<dyn std::error::Error>> {
    let doc = ElectionDocument::from_json(&std::fs::read_to_string(file)?)?;
    let r = doc.tabulate()?;
    let name = |c: usize| doc.name(c);
    let voters: u64 = doc.contest()?.ballots.iter().map(|b| b.count).sum();

    println!("{}", doc.election.title.as_deref().unwrap_or(file));
    println!("{} candidates, {voters} voters", doc.candidates.len());

    println!("Scoring Round");
    let mut by_score: Vec<usize> = (0..doc.candidates.len()).collect();
    by_score.sort_by(|&a, &b| r.total_scores[b].cmp(&r.total_scores[a]).then(a.cmp(&b)));
    let width = by_score
        .iter()
        .map(|&c| name(c).chars().count())
        .max()
        .unwrap_or(0);
    for c in by_score {
        println!("  {:<width$}  {:>4}", name(c), r.total_scores[c]);
    }
    print_tiebreaks(&doc, &r, star_tabulation::Round::Scoring);

    if let Some(ro) = &r.runoff {
        let [a, b] = ro.finalists;
        println!("Finalists: {} and {}", name(a), name(b));
        println!(
            "Automatic Runoff: {} {} – {} {} (equal support {})",
            name(a),
            ro.votes[0],
            ro.votes[1],
            name(b),
            ro.equal_support
        );
        print_tiebreaks(&doc, &r, star_tabulation::Round::Runoff);
    }

    println!("Winner: {}", name(r.winner));
    if r.lot_decided() {
        println!("  (a lot order, not the ballots, settled a tie on the way)");
    }
    Ok(match doc.expected_winner() {
        Some(want) if want == doc.id(r.winner) => {
            println!("Answer key: {want} ✓");
            true
        }
        Some(want) => {
            println!("Answer key: {want} ✗ MISMATCH");
            false
        }
        None => true,
    })
}

fn print_tiebreaks(doc: &ElectionDocument, r: &StarResult, round: star_tabulation::Round) {
    for t in r.tiebreaks.iter().filter(|t| t.round == round) {
        println!("  tiebreak by {}: {}", t.rung, describe(doc, t));
    }
}

fn describe(doc: &ElectionDocument, t: &TieBreak) -> String {
    let values: Vec<String> = t
        .tied
        .iter()
        .zip(&t.values)
        .map(|(&c, v)| match t.rung {
            star_tabulation::Rung::Lot => doc.name(c).to_string(),
            _ => format!("{} {v}", doc.name(c)),
        })
        .collect();
    let outcome = if t.still_tied.is_empty() {
        let names: Vec<&str> = t.advanced.iter().map(|&c| doc.name(c)).collect();
        let verb = if names.len() == 1 { "goes" } else { "go" };
        format!("{} {verb} through", names.join(" and "))
    } else {
        "still tied".to_string()
    };
    format!("{} → {outcome}", values.join(", "))
}
