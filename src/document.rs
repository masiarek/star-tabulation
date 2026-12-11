//! Reader for star-voting-library's election JSON
//! (`star_election.schema.json`, emitted by
//! `starvote_larry_hastings.py <case>.yaml --emit-election-json`).
//!
//! Only what a single-winner STAR count needs is read. Unknown fields are
//! ignored, so a minor schema version that adds fields still loads. A newer
//! major version is refused.

use std::fmt;

use serde::Deserialize;

use crate::star::{self, Ballot, Contest, StarResult, TieFloor};

const SUPPORTED_MAJOR: &str = "1";

/// Markers the schema allows in a score cell. All count as 0.
const MARKERS: [&str; 4] = [
    "abstain_race",
    "abstain_candidate",
    "spoiled",
    "spoiled_reissued",
];

#[derive(Debug, Clone, Deserialize)]
pub struct ElectionDocument {
    pub schema_version: String,
    #[serde(default)]
    pub source: Option<Source>,
    pub election: ElectionInfo,
    pub candidates: Vec<Candidate>,
    pub ballots: Vec<ScoreRow>,
    #[serde(default)]
    pub tiebreak: Option<Tiebreak>,
    #[serde(default)]
    pub expected: Option<Expected>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    pub file: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ElectionInfo {
    #[serde(default)]
    pub title: Option<String>,
    pub method: String,
    pub seats: u32,
    pub ballot: BallotSpec,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BallotSpec {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub min: Option<i64>,
    #[serde(default)]
    pub max: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub withdrawn: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScoreRow {
    #[serde(default = "one")]
    pub count: u64,
    pub scores: Vec<Option<Cell>>,
}

fn one() -> u64 {
    1
}

/// A score, or a named marker (`null` cells arrive as `None`).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Score(i64),
    Marker(String),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Tiebreak {
    #[serde(default)]
    pub floor: Option<String>,
    #[serde(default)]
    pub lot_order: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Expected {
    pub outcome: String,
    #[serde(default)]
    pub winners: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentError {
    Json(String),
    Unsupported(String),
    Invalid(String),
    Count(star::StarError),
}

impl fmt::Display for DocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DocumentError::Json(e) => write!(f, "not a valid election document: {e}"),
            DocumentError::Unsupported(e) => write!(f, "unsupported: {e}"),
            DocumentError::Invalid(e) => write!(f, "invalid election: {e}"),
            DocumentError::Count(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for DocumentError {}

impl ElectionDocument {
    pub fn from_json(text: &str) -> Result<Self, DocumentError> {
        let doc: ElectionDocument =
            serde_json::from_str(text).map_err(|e| DocumentError::Json(e.to_string()))?;
        let major = doc.schema_version.split('.').next().unwrap_or("");
        if major != SUPPORTED_MAJOR {
            return Err(DocumentError::Unsupported(format!(
                "schema_version {} (this reader understands {SUPPORTED_MAJOR}.x)",
                doc.schema_version
            )));
        }
        Ok(doc)
    }

    /// The contest to count, checked against the rules of a single-winner
    /// STAR election.
    pub fn contest(&self) -> Result<Contest, DocumentError> {
        let el = &self.election;
        if el.method != "star" {
            return Err(DocumentError::Unsupported(format!(
                "method `{}`",
                el.method
            )));
        }
        if el.seats != 1 {
            return Err(DocumentError::Unsupported(format!("{} seats", el.seats)));
        }
        if el.ballot.kind != "score" {
            return Err(DocumentError::Unsupported(format!(
                "`{}` ballots",
                el.ballot.kind
            )));
        }
        if el.ballot.min.unwrap_or(0) != 0 {
            return Err(DocumentError::Unsupported(
                "a score scale that does not start at 0".into(),
            ));
        }
        let max = el.ballot.max.unwrap_or(5);
        let max = u32::try_from(max)
            .ok()
            .filter(|&m| m >= 1)
            .ok_or_else(|| DocumentError::Invalid(format!("scale maximum {max}")))?;
        if self.candidates.iter().any(|c| c.withdrawn) {
            return Err(DocumentError::Unsupported("withdrawn candidates".into()));
        }

        let n = self.candidates.len();
        let mut ballots = Vec::with_capacity(self.ballots.len());
        for (i, row) in self.ballots.iter().enumerate() {
            if row.count == 0 {
                return Err(DocumentError::Invalid(format!(
                    "ballot row {i} has count 0"
                )));
            }
            let mut scores = Vec::with_capacity(row.scores.len());
            for cell in &row.scores {
                scores.push(match cell {
                    None => 0,
                    Some(Cell::Marker(m)) if MARKERS.contains(&m.as_str()) => 0,
                    Some(Cell::Marker(m)) => {
                        return Err(DocumentError::Invalid(format!(
                            "ballot row {i}: unknown marker `{m}`"
                        )));
                    }
                    Some(Cell::Score(s)) => u32::try_from(*s).map_err(|_| {
                        DocumentError::Invalid(format!("ballot row {i}: score {s}"))
                    })?,
                });
            }
            // Length and range are checked by the count itself.
            ballots.push(Ballot {
                count: row.count,
                scores,
            });
        }

        let floor = match self.tiebreak.as_ref().and_then(|t| t.floor.as_deref()) {
            None | Some("candidate_order") => TieFloor::LotOrder((0..n).collect()),
            Some("published_lot") => {
                let ids = self
                    .tiebreak
                    .as_ref()
                    .and_then(|t| t.lot_order.as_ref())
                    .ok_or_else(|| {
                        DocumentError::Invalid("published_lot without lot_order".into())
                    })?;
                let order = ids
                    .iter()
                    .map(|id| self.index_of(id))
                    .collect::<Result<Vec<_>, _>>()?;
                TieFloor::LotOrder(order)
            }
            Some("irresolute") => TieFloor::Irresolute,
            Some(other) => {
                return Err(DocumentError::Unsupported(format!(
                    "tiebreak floor `{other}`"
                )));
            }
        };

        Ok(Contest {
            num_candidates: n,
            ballots,
            max_score: max,
            floor,
        })
    }

    /// Count it.
    pub fn tabulate(&self) -> Result<StarResult, DocumentError> {
        star::tabulate(&self.contest()?).map_err(DocumentError::Count)
    }

    /// The candidate id the answer key expects to win, if it names exactly one.
    pub fn expected_winner(&self) -> Option<&str> {
        let e = self.expected.as_ref()?;
        match (e.outcome.as_str(), e.winners.as_deref()) {
            ("elected", Some([w])) => Some(w.as_str()),
            _ => None,
        }
    }

    pub fn index_of(&self, id: &str) -> Result<usize, DocumentError> {
        self.candidates
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| DocumentError::Invalid(format!("no candidate with id `{id}`")))
    }

    pub fn id(&self, candidate: usize) -> &str {
        &self.candidates[candidate].id
    }

    pub fn name(&self, candidate: usize) -> &str {
        &self.candidates[candidate].name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICE_CREAM: &str = r#"{
      "schema_version": "1.0.0",
      "election": {"method": "star", "seats": 1, "ballot": {"type": "score", "min": 0, "max": 5}},
      "candidates": [
        {"id": "chocolate", "name": "Chocolate"},
        {"id": "chocolate_chip", "name": "Chocolate Chip"},
        {"id": "fudge_brownie", "name": "Fudge Brownie"},
        {"id": "vanilla", "name": "Vanilla"},
        {"id": "strawberry", "name": "Strawberry"},
        {"id": "mango", "name": "Mango"}
      ],
      "ballots": [
        {"scores": [4, 5, 4, 1, 2, null]},
        {"scores": [1, 0, 0, 4, 5, "abstain_candidate"]}
      ],
      "tiebreak": {"floor": "candidate_order"},
      "expected": {"outcome": "elected", "winners": ["strawberry"]}
    }"#;

    #[test]
    fn reads_and_counts_a_document() {
        let doc = ElectionDocument::from_json(ICE_CREAM).unwrap();
        let r = doc.tabulate().unwrap();
        assert_eq!(doc.id(r.winner), "strawberry");
        assert_eq!(doc.expected_winner(), Some("strawberry"));
    }

    #[test]
    fn published_lot_maps_ids_to_candidates() {
        let text = ICE_CREAM.replace(
            r#""floor": "candidate_order""#,
            r#""floor": "published_lot", "lot_order": ["mango", "chocolate"]"#,
        );
        let doc = ElectionDocument::from_json(&text).unwrap();
        assert_eq!(doc.contest().unwrap().floor, TieFloor::LotOrder(vec![5, 0]));
    }

    #[test]
    fn refuses_what_it_cannot_count() {
        let bloc = ICE_CREAM.replace(r#""seats": 1"#, r#""seats": 2"#);
        let doc = ElectionDocument::from_json(&bloc).unwrap();
        assert!(matches!(doc.contest(), Err(DocumentError::Unsupported(_))));

        let v2 = ICE_CREAM.replace("1.0.0", "2.0.0");
        assert!(matches!(
            ElectionDocument::from_json(&v2),
            Err(DocumentError::Unsupported(_))
        ));

        let bad = ICE_CREAM.replace("abstain_candidate", "smudge");
        let doc = ElectionDocument::from_json(&bad).unwrap();
        assert!(matches!(doc.contest(), Err(DocumentError::Invalid(_))));
    }
}
