//! Single-winner STAR Voting tabulation.
//!
//! * [`star`]: the count itself, a pure function from ballots to a
//!   [`StarResult`] (winner, finalists, totals, pairwise matrix, runoff, and
//!   every tiebreak rung that ran).
//! * [`document`]: reads star-voting-library's language-neutral election
//!   JSON (`star_election.schema.json`).
//!
//! ```
//! use star_tabulation::{tabulate, Ballot, Contest};
//!
//! // Three candidates, five voters (scores 0–5, one column per candidate).
//! let contest = Contest::new(3, vec![
//!     Ballot::new(vec![5, 4, 0]),
//!     Ballot::new(vec![0, 5, 1]),
//!     Ballot::times(2, vec![1, 3, 5]), // two voters cast this ballot
//!     Ballot::new(vec![0, 4, 3]),
//! ]);
//! let result = tabulate(&contest).unwrap();
//! assert_eq!(result.total_scores, vec![7, 19, 14]);
//! assert_eq!(result.finalists, Some([1, 2]));
//! assert_eq!(result.runoff.as_ref().unwrap().votes, [3, 2]);
//! assert_eq!(result.winner, 1);
//! ```

pub mod document;
pub mod star;

pub use document::{DocumentError, ElectionDocument};
pub use star::{
    Ballot, Contest, Round, Rung, Runoff, StarError, StarResult, TieBreak, TieFloor, tabulate,
};
