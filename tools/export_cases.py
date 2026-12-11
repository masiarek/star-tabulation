#!/usr/bin/env python3
# /// script
# requires-python = ">=3.10"
# dependencies = ["pyyaml"]
# ///
"""
export_cases.py: turn star-voting-library's single-winner STAR cases into
JSON test fixtures for this crate.

The library stays the single source of truth. This script never parses a
ballot itself. It calls the library's own `election_json.build()` (the same
code behind `starvote_larry_hastings.py --emit-election-json`), so every
fixture is exactly the election the Python engine counts, written in the
language-neutral input contract `star_election.schema.json`.

What it writes into <out>/:
  cases/<name>.json  one election document per case (schema-valid, unchanged)
  index.json         per case: where it came from in the library and, when a
                     saved BetterVoting export exists for it, BetterVoting's own
                     winner and which tiebreak rung BetterVoting reported.

Kept: method `star`, one seat, and an answer key (`expected.winners`).
Skipped: everything else (Bloc STAR, STAR-PR, other methods, negative
fixtures, cases with no answer key). The run prints a summary of what was
kept and skipped.

Usage (from anywhere):
  uv run tools/export_cases.py /path/to/star-voting-library tests/data
"""

import json
import sys
from collections import Counter
from pathlib import Path


def main(argv):
    if len(argv) != 3:
        sys.exit("usage: export_cases.py <star-voting-library dir> <output dir>")
    lib = Path(argv[1]).resolve()
    out = Path(argv[2]).resolve()
    engine = lib / "STARVote_LH_tabulation_engine"
    sys.path.insert(0, str(engine))

    import contextlib
    import io

    import yaml
    import election_json  # the library's own emitters: the election...
    import result_json  # ...and the reference engine's count of it

    cases_dir = out / "cases"
    cases_dir.mkdir(parents=True, exist_ok=True)
    for old in cases_dir.glob("*.json"):
        old.unlink()

    bv_exports = index_bv_exports(lib)

    kept, skipped = {}, Counter()
    for path in candidate_files(lib):
        rel = path.relative_to(lib).as_posix()
        try:
            # The engine prints warnings and calls sys.exit on bad files;
            # neither should stop the export.
            with contextlib.redirect_stdout(io.StringIO()):
                doc = election_json.build(path)
        except SystemExit:
            skipped["engine refused the file"] += 1
            continue
        except Exception as e:  # noqa: BLE001 - report and move on
            skipped[f"emitter error: {type(e).__name__}"] += 1
            continue

        el = doc.get("election", {})
        if el.get("method") != "star":
            skipped[f"method {el.get('method')}"] += 1
            continue
        if el.get("seats") != 1:
            skipped["more than one seat"] += 1
            continue
        exp = doc.get("expected")
        if not exp or exp.get("outcome") != "elected" or len(exp.get("winners", [])) != 1:
            skipped["no single-winner answer key"] += 1
            continue

        name = unique_name(path, kept)
        (cases_dir / f"{name}.json").write_text(
            json.dumps(doc, indent=1, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        entry = {"library_path": rel}
        try:
            with contextlib.redirect_stdout(io.StringIO()):
                ref = reference_count(result_json.build(path), doc)
        except Exception as e:  # noqa: BLE001 - the answer key still counts
            ref = None
            skipped[f"(kept, but no reference count: {type(e).__name__})"] += 1
        if ref:
            entry["reference"] = ref
        raw = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
        bv = bettervoting_result(path, raw, doc, bv_exports)
        if bv:
            entry["bettervoting"] = bv
        kept[name] = entry

    (out / "index.json").write_text(
        json.dumps(dict(sorted(kept.items())), indent=1, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )

    with_bv = sum(1 for e in kept.values() if "bettervoting" in e)
    print(f"kept {len(kept)} single-winner STAR cases ({with_bv} with a BetterVoting result)")
    for reason, n in skipped.most_common():
        print(f"  skipped {n:4d}  {reason}")


def candidate_files(lib):
    """The same walk the library's own test_election_schema.py uses."""
    for p in sorted(lib.rglob("*.yaml")):
        s = p.relative_to(lib).as_posix()
        if (
            s.startswith((".claude", ".venv", "site/", "node_modules"))
            or "_tabulated" in s
            or "negative" in s
            or "harness_cases" in s
        ):
            continue
        t = p.read_text(encoding="utf-8", errors="replace")
        if "\nballots:" not in t and not t.startswith("ballots:") and "ballots: |" not in t:
            continue
        yield p


def unique_name(path, taken):
    name = path.stem
    parent = path.parent
    while name in taken:
        name = f"{parent.name}__{name}"
        parent = parent.parent
    return name


def index_bv_exports(lib):
    """election_id -> (export path, parsed JSON) for every saved BV export."""
    found = {}
    for p in lib.rglob("*_bv_export.json"):
        if p.relative_to(lib).as_posix().startswith("site/"):
            continue
        try:
            d = json.loads(p.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        eid = (d.get("Election") or {}).get("election_id")
        if eid and isinstance(d.get("Results"), list) and d["Results"]:
            found.setdefault(eid, (p, d))
    return found


def reference_count(res, doc):
    """The library engine's count, cut down to what a STAR kernel must match.

    A winner-only answer key cannot see a wrong path to the right winner (the
    library's own matchups-vs-preference-votes probe is exactly that), so the
    finalists, totals, runoff tally and deciding tiebreak rungs are checked too.
    Candidate names are mapped to the election document's ids.
    """
    ids = {c["name"]: c["id"] for c in doc["candidates"]}
    rounds = res.get("rounds") or {}
    runoff = rounds.get("runoff") or {}
    ref = {
        "winner": ids[res["result"]["winners"][0]],
        "totals": {ids[r["candidate"]]: r["value"] for r in rounds.get("scoring") or []},
        "finalists": [ids[c] for c in rounds.get("finalists") or []],
        "tiebreaks": [
            {"stage": t["stage"], "rung": t["rung"], "tied": [ids[c] for c in t["tied"]]}
            for t in res.get("tiebreaks") or []
        ],
    }
    if runoff.get("finalists"):
        ref["runoff"] = {
            "votes": {ids[f["candidate"]]: f["preferred_by"] for f in runoff["finalists"]},
            "equal_support": runoff.get("equal_support"),
        }
    return ref


def bettervoting_result(path, raw, doc, exports):
    """BetterVoting's own winner for this case, if a saved export has it.

    The race is matched by its candidate names (same set) and method STAR with
    one seat, so a multi-race export only answers for the race that is
    actually this election.
    """
    bvid = raw.get("bv_election_id") if isinstance(raw, dict) else None
    hit = exports.get(str(bvid)) if bvid else None
    if hit is None:
        sibling = path.with_name(f"{path.stem}_bv_export.json")
        if sibling.exists():
            try:
                d = json.loads(sibling.read_text(encoding="utf-8"))
                hit = (sibling, d)
            except ValueError:
                hit = None
    if hit is None:
        return None
    export_path, d = hit

    names = {c["name"]: c["id"] for c in doc["candidates"]}
    races = (d.get("Election") or {}).get("races") or []
    results = d.get("Results") or []
    matches = []
    for i, race in enumerate(races):
        if i >= len(results) or not isinstance(results[i], dict):
            continue
        if race.get("voting_method") != "STAR" or int(race.get("num_winners") or 1) != 1:
            continue
        race_names = {c.get("candidate_name") for c in race.get("candidates") or []}
        if race_names == set(names):
            matches.append(results[i])
    if len(matches) != 1:
        return None
    r = matches[0]
    elected = [names.get(c.get("name")) for c in r.get("elected") or []]
    if len(elected) != 1 or elected[0] is None:
        return None
    return {
        "election_id": d["Election"]["election_id"],
        "export": export_path.name,
        "winner": elected[0],
        "tie_break_type": r.get("tieBreakType"),
    }


if __name__ == "__main__":
    main(sys.argv)
