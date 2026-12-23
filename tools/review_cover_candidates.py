"""Inspect pinned cover PNGs and record an explicit human accept/veto; no publishing."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from check_asset_print_quality import _safe_local, inspect_image
from check_publisher_asset import unique_fields
from prepare_registered_figure import DIGEST, KEY, leaf, line, read_regular


def _json(path):
    return json.loads(read_regular(path, 16 * 1024).decode("utf8"), object_pairs_hook=unique_fields)


def evaluate(brief, decision=None):
    brief = Path(brief)
    _safe_local(brief)
    if brief.suffix.lower() != ".json":
        raise ValueError("use a local JSON brief")
    folder = brief.absolute().parent
    raw = read_regular(brief, 16 * 1024)
    brief_pin = sha256(raw).hexdigest()
    spec = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    required = {"schema", "intended_use", "width_mm", "height_mm", "target_ppi", "candidates"}
    if (not isinstance(spec, dict) or set(spec) not in (required, required | {"book"})
            or spec["schema"] != "autobookforge.cover-candidates.v1" or not line(spec["intended_use"], 512)
            or not isinstance(spec["candidates"], list) or not 2 <= len(spec["candidates"]) <= 4):
        raise ValueError("provide an intended use and 2–4 explicit PNG candidates")
    if "book" in spec:
        book = spec["book"]
        if (not isinstance(book, dict) or book.keys() != {"title", "author"}
                or not line(book["title"], 96) or not line(book["author"], 64)):
            raise ValueError("book metadata requires an exact authored title and author")
    recorded = None
    if decision is not None:
        if not leaf(decision) or not decision.lower().endswith(".json"):
            raise ValueError("decision must be an adjacent JSON filename")
        recorded = _json(folder / decision)
        if (not isinstance(recorded, dict) or set(recorded) != {
            "schema", "brief_sha256", "candidate_id", "candidate_sha256", "decision", "reviewer", "reason"
        } or recorded["schema"] != "autobookforge.cover-decision.v1" or recorded["brief_sha256"] != brief_pin
            or recorded["decision"] not in ("accept", "veto") or not line(recorded["reviewer"], 160)
            or not line(recorded["reason"], 512)):
            raise ValueError("explicit human decision must match the exact brief and record reviewer and reason")
    evidence, filenames, digests = {}, set(), set()
    for row in spec["candidates"]:
        if (not isinstance(row, dict) or set(row) != {"id", "png", "sha256", "source_label"}
            or not isinstance(row["id"], str) or not KEY.fullmatch(row["id"]) or row["id"] in evidence
            or not leaf(row["png"]) or not row["png"].lower().endswith(".png")
            or row["png"].casefold() in filenames or not isinstance(row["sha256"], str)
            or not DIGEST.fullmatch(row["sha256"]) or row["sha256"] in digests
            or not line(row["source_label"], 512)):
            raise ValueError("each cover needs distinct ID, filename, exact PNG hash and authored source label")
        filenames.add(row["png"].casefold())
        digests.add(row["sha256"])
        inspection = inspect_image(folder / row["png"], row["sha256"], width_mm=spec["width_mm"],
                                   height_mm=spec["height_mm"], target_ppi=spec["target_ppi"])
        holds = [code for code in inspection["advisories"] if code in {
            "below-declared-ppi-on-one-or-both-axes", "placement-aspect-differs-from-image",
            "exif-orientation-check-placement", "unknown-exif-orientation-check-placement",
        }]
        alpha_range = inspection["image"]["alpha"]["range"]
        if alpha_range is not None and alpha_range[1] == 0:
            holds.append("fully-transparent-cover-image")
        evidence[row["id"]] = {
            **row, "pixels": inspection["measured_pixels"], "effective_ppi": inspection["effective_ppi"],
            "technical_holds": holds, "advisories": inspection["advisories"],
        }
    if recorded is not None:
        if not isinstance(recorded["candidate_id"], str):
            raise ValueError("decision must identify one exact candidate")
        chosen = evidence.get(recorded["candidate_id"])
        if chosen is None or recorded["candidate_sha256"] != chosen["sha256"]:
            raise ValueError("decision must match one candidate ID and exact PNG hash")
        if recorded["decision"] == "accept" and chosen["technical_holds"]:
            raise ValueError("selected cover has technical holds; veto or submit a corrected brief")
    report = {
        "schema": "autobookforge.cover-review-receipt.v1", "brief_sha256": brief_pin,
        "intended_use": spec["intended_use"], "placement_mm": [spec["width_mm"], spec["height_mm"]],
        "target_ppi": spec["target_ppi"], "candidates": list(evidence.values()),
        "human_record": recorded, "publication_approved": False,
    }
    if "book" in spec:
        report["book"] = spec["book"]
    return report


def review(brief, *, decision=None, output=None):
    if (decision is None) != (output is None) or (output is not None and (not leaf(output) or not output.lower().endswith(".json"))):
        raise ValueError("use a JSON brief and, to record a decision, supply both decision and fresh output")
    report = evaluate(brief, decision)
    if output is not None:
        with (Path(brief).absolute().parent / output).open("xb") as stream:
            stream.write((json.dumps(report, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("brief")
    parser.add_argument("--decision", help="adjacent human decision JSON")
    parser.add_argument("--output", help="fresh adjacent receipt JSON")
    try:
        print(json.dumps(review(**vars(parser.parse_args()))))
    except (OSError, ValueError, OverflowError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
