//! Single-winner STAR Voting: **S**core **T**hen **A**utomatic **R**unoff.
//!
//! Pure counting: no files, no printing. Candidates are numbers
//! `0..num_candidates` (their column order on the ballot).
//!
//! # The count
//!
//! 1. **Scoring Round.** Add up every candidate's scores. The two highest
//!    totals become the finalists.
//! 2. **Automatic Runoff.** The finalist whom more voters scored higher than
//!    the other wins. A voter who gave both finalists the same score counts as
//!    *equal support* and counts for neither.
//!
//! # Ties: two ladders
//!
//! A tie falls through a fixed list of tests ("rungs"). Each round breaks its
//! ties with the *other* round's measure first:
//!
//! | Rung | Scoring Round (who advances)                        | Automatic Runoff (who wins)    |
//! |------|-----------------------------------------------------|--------------------------------|
//! | 0    | total score                                         | head-to-head preference        |
//! | 1    | head-to-head: matchups won **among the tied group** | total score                    |
//! | 2    | five-star count (votes at the scale maximum)        | five-star count                |
//! | 3    | lot order (published draw; earliest wins)           | lot order                      |
//!
//! Which column applies? See the STAR Library’s [examples of ties in each round](https://masiarek.github.io/star-voting-library/01_STAR/01_Learn/Tie_Breaking_STAR/index.html#which-round-tied).
//!
//! A rung ranks the tied group and fills as many open slots as it cleanly can.
//! Only the group that straddles the last open slot moves on to the next
//! rung, and each rung is measured over that group alone. With two or more
//! tied, "head-to-head" counts *matchups won* inside the group (a pair
//! decided by more voters preferring one side; a drawn pair is won by
//! nobody). It does not count preference votes.
//!
//! The reference engine follows the STAR Library’s
//! [full tiebreak rules for both rounds](https://masiarek.github.io/star-voting-library/01_STAR/01_Learn/Tie_Breaking_STAR/tie_breaking.html#the-ladder-both-rounds).
//! BetterVoting differs in two places (it skips
//! head-to-head when three or more are tied, and its floor is a random
//! shuffle), so on a race that ties that deep the two can disagree.

use std::fmt;

/// One ballot pattern: `count` voters gave these scores.
/// `scores[c]` is candidate `c`'s score; a blank counts as 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ballot {
    pub count: u64,
    pub scores: Vec<u32>,
}

impl Ballot {
    /// A single voter's ballot.
    pub fn new(scores: Vec<u32>) -> Self {
        Ballot { count: 1, scores }
    }

    /// `count` voters who all cast these scores.
    pub fn times(count: u64, scores: Vec<u32>) -> Self {
        Ballot { count, scores }
    }
}

/// What decides a tie that every other rung left level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TieFloor {
    /// A published lot order: candidate numbers, earliest wins.
    /// `LotOrder((0..n).collect())` is the column-order fallback.
    LotOrder(Vec<usize>),
    /// No floor: a tie left after five-star is returned as
    /// [`StarError::UnresolvedTie`].
    Irresolute,
}

/// One contest to count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contest {
    pub num_candidates: usize,
    pub ballots: Vec<Ballot>,
    /// Top of the score scale (5 for 0–5). The five-star rung counts votes
    /// equal to this, so it is the scale's maximum, not the highest score
    /// anyone happened to use.
    pub max_score: u32,
    pub floor: TieFloor,
}

impl Contest {
    /// A 0–5 contest whose final tiebreak is candidate (column) order.
    pub fn new(num_candidates: usize, ballots: Vec<Ballot>) -> Self {
        Contest {
            num_candidates,
            ballots,
            max_score: 5,
            floor: TieFloor::LotOrder((0..num_candidates).collect()),
        }
    }

    pub fn with_max_score(mut self, max_score: u32) -> Self {
        self.max_score = max_score;
        self
    }

    pub fn with_floor(mut self, floor: TieFloor) -> Self {
        self.floor = floor;
        self
    }
}

/// The two rounds of a STAR count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Round {
    Scoring,
    Runoff,
}

/// The measures a round can rank by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rung {
    TotalScore,
    HeadToHead,
    FiveStar,
    Lot,
}

impl fmt::Display for Rung {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Rung::TotalScore => "total score",
            Rung::HeadToHead => "head-to-head",
            Rung::FiveStar => "five-star count",
            Rung::Lot => "lot order",
        })
    }
}

impl fmt::Display for Round {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Round::Scoring => "Scoring Round",
            Round::Runoff => "Automatic Runoff",
        })
    }
}

/// One tiebreak rung that ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TieBreak {
    pub round: Round,
    pub rung: Rung,
    /// The tied group this rung was asked to separate.
    pub tied: Vec<usize>,
    /// Each tied candidate's value on this rung, aligned with `tied`.
    /// For head-to-head: with two tied, the voters preferring each; with
    /// more, the matchups each won. For the lot: earlier = higher.
    pub values: Vec<i64>,
    /// Candidates this rung placed into open slots.
    pub advanced: Vec<usize>,
    /// Candidates still tied after this rung (empty when it settled the tie).
    pub still_tied: Vec<usize>,
}

/// The Automatic Runoff between the two finalists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runoff {
    pub finalists: [usize; 2],
    /// Voters who scored each finalist above the other.
    pub votes: [u64; 2],
    /// Voters who scored the two finalists the same.
    pub equal_support: u64,
}

/// Everything the count produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarResult {
    pub winner: usize,
    /// The two finalists, in the order they advanced. `None` only when there
    /// was a single candidate (who wins without a runoff).
    pub finalists: Option<[usize; 2]>,
    pub total_scores: Vec<u64>,
    /// Votes at `max_score`, per candidate.
    pub five_star_counts: Vec<u64>,
    /// `preferences[a][b]`: voters who scored `a` above `b`.
    pub preferences: Vec<Vec<u64>>,
    pub runoff: Option<Runoff>,
    /// The rung that filled the last finalist slot (`TotalScore` = no tie).
    pub scoring_decided_by: Rung,
    /// The rung that picked the winner (`HeadToHead` = no tie).
    pub runoff_decided_by: Option<Rung>,
    /// Every tiebreak rung that ran, in order.
    pub tiebreaks: Vec<TieBreak>,
}

impl StarResult {
    /// True when the published lot (not the ballots) decided a slot or the winner.
    pub fn lot_decided(&self) -> bool {
        self.tiebreaks.iter().any(|t| t.rung == Rung::Lot)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarError {
    NoCandidates,
    BallotLength {
        ballot: usize,
        expected: usize,
        found: usize,
    },
    ScoreAboveMax {
        ballot: usize,
        candidate: usize,
        score: u32,
        max: u32,
    },
    BadLotOrder(String),
    /// Every rung tied and the floor is [`TieFloor::Irresolute`].
    UnresolvedTie {
        round: Round,
        tied: Vec<usize>,
    },
}

impl fmt::Display for StarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StarError::NoCandidates => write!(f, "the contest has no candidates"),
            StarError::BallotLength {
                ballot,
                expected,
                found,
            } => write!(
                f,
                "ballot {ballot} has {found} scores but there are {expected} candidates"
            ),
            StarError::ScoreAboveMax {
                ballot,
                candidate,
                score,
                max,
            } => write!(
                f,
                "ballot {ballot} gives candidate {candidate} a score of {score}, above the maximum {max}"
            ),
            StarError::BadLotOrder(why) => write!(f, "bad lot order: {why}"),
            StarError::UnresolvedTie { round, tied } => {
                write!(f, "unresolved tie in the {round} among candidates {tied:?}")
            }
        }
    }
}

impl std::error::Error for StarError {}

/// Count a single-winner STAR contest.
pub fn tabulate(contest: &Contest) -> Result<StarResult, StarError> {
    let n = contest.num_candidates;
    if n == 0 {
        return Err(StarError::NoCandidates);
    }
    let tally = Tally::count(contest)?;
    let lot_rank = lot_ranks(n, &contest.floor)?;

    let mut tiebreaks = Vec::new();
    let ladder = Ladder {
        tally: &tally,
        lot_rank: lot_rank.as_deref(),
    };

    if n == 1 {
        return Ok(StarResult {
            winner: 0,
            finalists: None,
            total_scores: tally.totals,
            five_star_counts: tally.five_star,
            preferences: tally.prefs,
            runoff: None,
            scoring_decided_by: Rung::TotalScore,
            runoff_decided_by: None,
            tiebreaks,
        });
    }

    // Scoring Round: two slots, ranked by total score, then the tie ladder.
    let (finalists, scoring_decided_by) = ladder.fill(
        Round::Scoring,
        2,
        (0..n).collect(),
        &[
            Rung::TotalScore,
            Rung::HeadToHead,
            Rung::FiveStar,
            Rung::Lot,
        ],
        &mut tiebreaks,
    )?;
    let finalists = [finalists[0], finalists[1]];

    // Automatic Runoff: one slot, ranked head-to-head, then the tie ladder.
    let [a, b] = finalists;
    let runoff = Runoff {
        finalists,
        votes: [tally.prefs[a][b], tally.prefs[b][a]],
        equal_support: tally.voters - tally.prefs[a][b] - tally.prefs[b][a],
    };
    let (winner, runoff_decided_by) = ladder.fill(
        Round::Runoff,
        1,
        vec![a, b],
        &[
            Rung::HeadToHead,
            Rung::TotalScore,
            Rung::FiveStar,
            Rung::Lot,
        ],
        &mut tiebreaks,
    )?;

    Ok(StarResult {
        winner: winner[0],
        finalists: Some(finalists),
        total_scores: tally.totals,
        five_star_counts: tally.five_star,
        preferences: tally.prefs,
        runoff: Some(runoff),
        scoring_decided_by,
        runoff_decided_by: Some(runoff_decided_by),
        tiebreaks,
    })
}

/// Per-candidate sums, five-star counts and the pairwise matrix, in one pass.
struct Tally {
    voters: u64,
    totals: Vec<u64>,
    five_star: Vec<u64>,
    prefs: Vec<Vec<u64>>,
}

impl Tally {
    fn count(contest: &Contest) -> Result<Tally, StarError> {
        let n = contest.num_candidates;
        let mut t = Tally {
            voters: 0,
            totals: vec![0; n],
            five_star: vec![0; n],
            prefs: vec![vec![0; n]; n],
        };
        for (i, ballot) in contest.ballots.iter().enumerate() {
            if ballot.scores.len() != n {
                return Err(StarError::BallotLength {
                    ballot: i,
                    expected: n,
                    found: ballot.scores.len(),
                });
            }
            if let Some((c, &s)) = ballot
                .scores
                .iter()
                .enumerate()
                .find(|(_, s)| **s > contest.max_score)
            {
                return Err(StarError::ScoreAboveMax {
                    ballot: i,
                    candidate: c,
                    score: s,
                    max: contest.max_score,
                });
            }
            let w = ballot.count;
            t.voters += w;
            for (a, &sa) in ballot.scores.iter().enumerate() {
                t.totals[a] += u64::from(sa) * w;
                if sa == contest.max_score {
                    t.five_star[a] += w;
                }
                for (b, &sb) in ballot.scores.iter().enumerate() {
                    if sa > sb {
                        t.prefs[a][b] += w;
                    }
                }
            }
        }
        Ok(t)
    }
}

/// `rank[c]` = position of candidate `c` in the lot order (lower wins).
fn lot_ranks(n: usize, floor: &TieFloor) -> Result<Option<Vec<usize>>, StarError> {
    let TieFloor::LotOrder(order) = floor else {
        return Ok(None);
    };
    let mut rank = vec![usize::MAX; n];
    for (pos, &c) in order.iter().enumerate() {
        if c >= n {
            return Err(StarError::BadLotOrder(format!(
                "candidate {c} does not exist"
            )));
        }
        if rank[c] != usize::MAX {
            return Err(StarError::BadLotOrder(format!(
                "candidate {c} is listed twice"
            )));
        }
        rank[c] = pos;
    }
    // Anyone the draw left out ranks after it, in column order.
    for (c, r) in rank.iter_mut().enumerate() {
        if *r == usize::MAX {
            *r = order.len() + c;
        }
    }
    Ok(Some(rank))
}

struct Ladder<'a> {
    tally: &'a Tally,
    lot_rank: Option<&'a [usize]>,
}

impl Ladder<'_> {
    /// Fill `slots` places from `group`, ranking by each rung in turn.
    /// Returns the chosen candidates (in the order they were placed) and the
    /// rung that filled the last slot. Rungs after the first are tiebreaks
    /// and are recorded in `trace`.
    fn fill(
        &self,
        round: Round,
        mut slots: usize,
        mut group: Vec<usize>,
        rungs: &[Rung],
        trace: &mut Vec<TieBreak>,
    ) -> Result<(Vec<usize>, Rung), StarError> {
        let mut chosen = Vec::with_capacity(slots);
        for (i, &rung) in rungs.iter().enumerate() {
            let values = match self.measure(rung, &group) {
                Some(v) => v,
                None => break, // no lot to consult: the tie stands
            };

            // Levels of equal value, best first.
            let mut order: Vec<usize> = (0..group.len()).collect();
            order.sort_by(|&x, &y| values[y].cmp(&values[x]).then(group[x].cmp(&group[y])));
            let mut advanced = Vec::new();
            let mut still_tied = Vec::new();
            let mut k = 0;
            while k < order.len() && slots > 0 {
                let v = values[order[k]];
                let level: Vec<usize> = order[k..]
                    .iter()
                    .take_while(|&&j| values[j] == v)
                    .map(|&j| group[j])
                    .collect();
                k += level.len();
                if level.len() <= slots {
                    slots -= level.len();
                    advanced.extend(level);
                } else {
                    still_tied = level;
                    break;
                }
            }

            if i > 0 {
                trace.push(TieBreak {
                    round,
                    rung,
                    tied: group.clone(),
                    values: values.clone(),
                    advanced: advanced.clone(),
                    still_tied: still_tied.clone(),
                });
            }
            chosen.extend(advanced);
            if still_tied.is_empty() {
                return Ok((chosen, rung));
            }
            group = still_tied;
        }
        Err(StarError::UnresolvedTie { round, tied: group })
    }

    /// Each group member's value on `rung` (higher is better).
    /// `None` for the lot rung when there is no lot.
    fn measure(&self, rung: Rung, group: &[usize]) -> Option<Vec<i64>> {
        let t = self.tally;
        let as_i64 = |x: u64| i64::try_from(x).unwrap_or(i64::MAX);
        Some(match rung {
            Rung::TotalScore => group.iter().map(|&c| as_i64(t.totals[c])).collect(),
            Rung::FiveStar => group.iter().map(|&c| as_i64(t.five_star[c])).collect(),
            Rung::HeadToHead if group.len() == 2 => {
                // Two tied: show the actual preference counts (same order as
                // matchups won, but more informative).
                let (a, b) = (group[0], group[1]);
                vec![as_i64(t.prefs[a][b]), as_i64(t.prefs[b][a])]
            }
            Rung::HeadToHead => group
                .iter()
                .map(|&a| {
                    group
                        .iter()
                        .filter(|&&b| t.prefs[a][b] > t.prefs[b][a])
                        .count() as i64
                })
                .collect(),
            Rung::Lot => {
                let rank = self.lot_rank?;
                group.iter().map(|&c| -(rank[c] as i64)).collect()
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contest(rows: &[&[u32]]) -> Contest {
        let n = rows[0].len();
        Contest::new(n, rows.iter().map(|r| Ballot::new(r.to_vec())).collect())
    }

    #[test]
    fn runoff_tie_goes_to_higher_total_score() {
        let r = tabulate(&contest(&[&[5, 4, 0], &[0, 3, 5], &[5, 0, 1], &[1, 2, 0]])).unwrap();
        assert_eq!(r.total_scores, vec![11, 9, 6]);
        assert_eq!(r.finalists, Some([0, 1]));
        let runoff = r.runoff.unwrap();
        assert_eq!(runoff.votes, [2, 2]);
        assert_eq!(runoff.equal_support, 0);
        // 2–2 head-to-head: the runoff's first tiebreak is total score.
        assert_eq!(r.winner, 0);
        assert_eq!(r.runoff_decided_by, Some(Rung::TotalScore));
    }

    #[test]
    fn runoff_beats_score_leader() {
        // A has the higher total, but more voters prefer B.
        let r = tabulate(&contest(&[&[5, 0], &[5, 0], &[0, 1], &[0, 1], &[0, 1]])).unwrap();
        assert_eq!(r.total_scores, vec![10, 3]);
        assert_eq!(r.runoff.as_ref().unwrap().votes, [2, 3]);
        assert_eq!(r.winner, 1);
        assert_eq!(r.runoff_decided_by, Some(Rung::HeadToHead));
        assert!(r.tiebreaks.is_empty());
    }

    #[test]
    fn single_candidate_wins_without_runoff() {
        let r = tabulate(&contest(&[&[3], &[0]])).unwrap();
        assert_eq!(r.winner, 0);
        assert_eq!(r.finalists, None);
    }

    #[test]
    fn ice_cream_ladder_ties_in_both_rounds() {
        // The worked example in tie_breaking.md (BV2180, fp62p2):
        // Chocolate, Chocolate Chip, Fudge Brownie, Vanilla, Strawberry, Mango
        let r = tabulate(&contest(&[&[4, 5, 4, 1, 2, 0], &[1, 0, 0, 4, 5, 4]])).unwrap();
        assert_eq!(r.total_scores, vec![5, 5, 4, 5, 7, 4]);
        // Three-way tie for second: head-to-head all drawn, five-star picks Chocolate Chip.
        assert_eq!(r.finalists, Some([4, 1]));
        assert_eq!(r.scoring_decided_by, Rung::FiveStar);
        // Runoff 1–1, total score picks Strawberry.
        assert_eq!(r.runoff.as_ref().unwrap().votes, [1, 1]);
        assert_eq!(r.winner, 4);
        assert_eq!(r.runoff_decided_by, Some(Rung::TotalScore));
        assert!(!r.lot_decided());
        let rungs: Vec<_> = r.tiebreaks.iter().map(|t| (t.round, t.rung)).collect();
        assert_eq!(
            rungs,
            vec![
                (Round::Scoring, Rung::HeadToHead),
                (Round::Scoring, Rung::FiveStar),
                (Round::Runoff, Rung::TotalScore),
            ]
        );
    }

    #[test]
    fn scoring_tie_of_two_broken_head_to_head() {
        // A 9 first; B and C tie 6–6 for second; B beats C 2–1.
        let r = tabulate(&contest(&[&[5, 4, 0], &[4, 2, 1], &[0, 0, 5]])).unwrap();
        assert_eq!(r.total_scores, vec![9, 6, 6]);
        assert_eq!(r.finalists, Some([0, 1]));
        assert_eq!(r.scoring_decided_by, Rung::HeadToHead);
        assert_eq!(r.tiebreaks[0].values, vec![2, 1]);
    }

    #[test]
    fn five_star_breaks_scoring_tie_when_a_five_exists() {
        // tie_breaking.md, "five-star present": Ben and Cara tie 6–6, 1–1.
        let r = tabulate(&contest(&[&[5, 5, 3], &[5, 1, 3]])).unwrap();
        assert_eq!(r.finalists, Some([0, 1]));
        assert_eq!(r.scoring_decided_by, Rung::FiveStar);
    }

    #[test]
    fn dead_five_star_rung_falls_to_the_lot() {
        // Same ballots one point lower: nobody has a 5, so the lot decides.
        let ballots = &[&[4, 4, 2][..], &[4, 0, 2][..]];
        let r = tabulate(&contest(ballots)).unwrap();
        assert_eq!(r.finalists, Some([0, 1])); // column order: Ben before Cara
        assert_eq!(r.scoring_decided_by, Rung::Lot);
        assert!(r.lot_decided());

        // A published lot that ranks Cara first flips it.
        let c = contest(ballots).with_floor(TieFloor::LotOrder(vec![2, 0, 1]));
        assert_eq!(tabulate(&c).unwrap().finalists, Some([0, 2]));

        // With no floor the tie is reported, not guessed.
        let c = contest(ballots).with_floor(TieFloor::Irresolute);
        assert_eq!(
            tabulate(&c),
            Err(StarError::UnresolvedTie {
                round: Round::Scoring,
                tied: vec![1, 2]
            })
        );
    }

    #[test]
    fn runoff_five_star_then_lot() {
        // Alice,Ben / 5,1 / 0,4: 1–1 runoff, 5–5 score, five-star picks Alice.
        let r = tabulate(&contest(&[&[5, 1], &[0, 4]])).unwrap();
        assert_eq!(r.winner, 0);
        assert_eq!(r.runoff_decided_by, Some(Rung::FiveStar));
        // Alice,Ben / 4,0 / 0,4: no fives, so the lot decides.
        let c = contest(&[&[4, 0], &[0, 4]]).with_floor(TieFloor::LotOrder(vec![1, 0]));
        let r = tabulate(&c).unwrap();
        assert_eq!(r.winner, 1);
        assert_eq!(r.runoff_decided_by, Some(Rung::Lot));
    }

    #[test]
    fn three_way_tie_eliminates_by_matchups_won_not_preference_votes() {
        // A, B, C tie on score for both slots. A beats B and C; B beats C.
        let r = tabulate(&contest(&[&[3, 2, 1], &[3, 2, 1], &[0, 2, 4]])).unwrap();
        assert_eq!(r.total_scores, vec![6, 6, 6]);
        assert_eq!(r.finalists, Some([0, 1]));
        assert_eq!(r.scoring_decided_by, Rung::HeadToHead);
        assert_eq!(r.tiebreaks[0].values, vec![2, 1, 0]);
    }

    #[test]
    fn five_star_is_the_scale_maximum() {
        // On a 0–9 scale the rung counts 9s, not 5s.
        let c = contest(&[&[9, 9, 7], &[9, 5, 7]]).with_max_score(9);
        let r = tabulate(&c).unwrap();
        assert_eq!(r.total_scores, vec![18, 14, 14]);
        assert_eq!(r.five_star_counts, vec![2, 1, 0]);
        assert_eq!(r.finalists, Some([0, 1]));
    }

    #[test]
    fn weighted_rows_equal_repeated_rows() {
        let repeated = contest(&[&[5, 0, 3], &[5, 0, 3], &[5, 0, 3], &[0, 5, 4], &[0, 5, 4]]);
        let weighted = Contest::new(
            3,
            vec![
                Ballot::times(3, vec![5, 0, 3]),
                Ballot::times(2, vec![0, 5, 4]),
            ],
        );
        assert_eq!(tabulate(&repeated), tabulate(&weighted));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            tabulate(&Contest::new(0, vec![])),
            Err(StarError::NoCandidates)
        );
        assert_eq!(
            tabulate(&contest(&[&[1, 2], &[3]])),
            Err(StarError::BallotLength {
                ballot: 1,
                expected: 2,
                found: 1
            })
        );
        assert_eq!(
            tabulate(&contest(&[&[1, 6]])),
            Err(StarError::ScoreAboveMax {
                ballot: 0,
                candidate: 1,
                score: 6,
                max: 5
            })
        );
        let c = contest(&[&[1, 2]]).with_floor(TieFloor::LotOrder(vec![0, 0]));
        assert!(matches!(tabulate(&c), Err(StarError::BadLotOrder(_))));
    }
}
