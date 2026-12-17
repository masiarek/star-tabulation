# star-tabulation

Single-winner STAR Voting (Score Then Automatic Runoff) in Rust, tested
against every single-winner STAR case in
[star-voting-library](https://github.com/masiarek/star-voting-library).

- `src/star.rs`: the count. It is a pure function from ballots to winner,
  finalists, totals, pairwise matrix, runoff tally, and every tiebreak rung
  that ran. It does no file I/O and no printing, so it can compile to WASM.
- `src/document.rs`: reads the library's language-neutral election JSON
  (`star_election.schema.json`).
- `src/main.rs`: the `star-tabulate` command-line tool.
- `tests/library_cases.rs`: generates one test per library case at run time.
- `tools/export_cases.py`: regenerates the test data from the library.

## The tests

```bash
cargo test
```

| Test group | Checks | Cases |
|---|---|---|
| `expected_winner::<case>` | winner = the case's answer key (`expected_winners:`) | 288 |
| `reference_count::<case>` | every total, both finalists, runoff votes and equal support, and the rung that settled each tie, all equal to the library's reference engine (`result_json.py`) | 288 |
| `bettervoting::<case>` | winner = the winner BetterVoting recorded in the case's saved `_bv_export.json` | 108, plus 5 ignored |
| unit tests in `src/` | each rung of both tie ladders, weights, scale maximum, bad input | 15 |

The 5 ignored BetterVoting cases are races that BetterVoting settled with a
random shuffle. A random draw does not follow from the ballots, so there is
nothing to compare against.

A winner-only answer key misses a right winner reached by a wrong path. The
library's `tie_break_ladder_matchups_eliminate_loser` case shows this: Ada wins
under both readings of the head-to-head rung, and only the finalists differ.
That is why the `reference_count` tests exist. Deliberately broken versions of
the algorithm were each caught:

| Deliberate bug | Failing tests |
|---|---|
| runoff checks five-star before total score | 8 |
| scoring round skips head-to-head | 11 |
| head-to-head counts preference votes, not matchups won | 5 (all `reference_count`) |
| published lot order ignored | 16 |
| "five-star" also counts 4s | 13 |

Run one case or one group:

```bash
cargo test --test library_cases -- ice_cream
```

```bash
cargo test --test library_cases -- reference_count::
```

## The rules (tie ladders)

| Rung | Scoring Round (two finalists) | Automatic Runoff (winner) |
|---|---|---|
| 0 | total score | head-to-head preference |
| 1 | head-to-head: **matchups won** among the tied group | total score |
| 2 | five-star count (votes at the scale maximum) | five-star count |
| 3 | lot order (published draw, or column order if none) | lot order |

Which column applies? See the STAR Library’s [examples of ties in each round](https://masiarek.github.io/star-voting-library/01_STAR/01_Learn/Tie_Breaking_STAR/index.html#which-round-tied).

A rung fills as many open slots as it cleanly can. Only the group that
straddles the last open slot moves on to the next rung, and each rung measures
that group alone. See the STAR Library’s [full tiebreak rules for both rounds](https://masiarek.github.io/star-voting-library/01_STAR/01_Learn/Tie_Breaking_STAR/tie_breaking.html#the-ladder-both-rounds).
BetterVoting differs in two places. It skips head-to-head when three or more
candidates are tied, and its last resort is a random shuffle.

## Using it

```rust
use star_tabulation::{tabulate, Ballot, Contest, TieFloor};

let contest = Contest::new(3, vec![
    Ballot::new(vec![5, 4, 0]),
    Ballot::times(2, vec![1, 3, 5]),   // two voters
])
.with_floor(TieFloor::LotOrder(vec![2, 0, 1]));  // optional published lot
let result = tabulate(&contest)?;
println!("winner: candidate {}", result.winner);
```

From a library case:

```bash
python STARVote_LH_tabulation_engine/starvote_larry_hastings.py case.yaml --emit-election-json > case.json
```

```bash
cargo run -- case.json
```

## Refreshing the test data

When the library gains cases, regenerate `tests/data`. This needs `uv` and a
local copy of the library.

```bash
uv run tools/export_cases.py /path/to/star-voting-library tests/data
```

The script calls the library's own `election_json.build()` and
`result_json.build()`, so no ballot is parsed twice in two languages.

## License and credits

MIT (see [LICENSE](LICENSE)).

The election fixtures and reference counts in `tests/data` are generated from
[star-voting-library](https://github.com/masiarek/star-voting-library)
(MIT License, Copyright (c) 2025-2026 Adam Masiarek). The reference counts come
from that library's tabulation engine, which is derived from
[starvote](https://github.com/larryhastings/starvote) by Larry Hastings
(MIT License, Copyright 2023-2024 Larry Hastings). The Rust code in this crate
is written from the published STAR rules, not translated from starvote.
