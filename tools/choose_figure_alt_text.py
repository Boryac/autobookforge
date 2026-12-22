"""Bind a model's exact alt candidate ID to author text; never approve or place art."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from unicodedata import category

from approve_figure_alt_text import PROPOSAL_SCHEMA, REGISTRY_LIMIT, parse, valid_digest
from catalog_registered_assets import _Budget, _inspect
from editorial_proposal import write_new
from prepare_registered_figure import KEY, leaf, line, load_registry, read_regular

POLICY = "autobookforge.alt-text-choice-policy.v1"
KEEP = "keep-baseline"


def _id(value):
    return isinstance(value, str) and KEY.fullmatch(value)


def _alt(value):
    return (isinstance(value, str) and 1 <= len(value) <= 240 and value == value.strip()
            and not any(c in "<>" or category(c) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in value))


def choose(registry, policy, policy_sha256, choice, output):
    registry = Path(registry)
    directory, entries = load_registry(registry)
    if (not all(leaf(name) and name.lower().endswith(".json") for name in (policy, choice, output))
            or not valid_digest(policy_sha256)):
        raise ValueError("provide adjacent policy, choice and fresh output JSON names and an exact policy SHA-256")
    policy_raw = read_regular(directory / policy, 16 * 1024)
    if sha256(policy_raw).hexdigest() != policy_sha256:
        raise ValueError("author policy SHA-256 differs")
    spec = parse(policy_raw)
    if (not isinstance(spec, dict) or spec.keys() != {
            "schema", "registry_sha256", "asset_id", "source_png_sha256", "human_use_scope", "candidates"}
            or spec["schema"] != POLICY or not _id(spec["asset_id"])
            or not all(valid_digest(spec[k]) for k in ("registry_sha256", "source_png_sha256"))
            or not line(spec["human_use_scope"], 512)
            or not isinstance(spec["candidates"], list) or not 1 <= len(spec["candidates"]) <= 8):
        raise ValueError("need one exact registered image and 1–8 authored alt options")
    literals = {}
    for row in spec["candidates"]:
        if (not isinstance(row, dict) or row.keys() != {"id", "alt"} or not _id(row["id"])
                or row["id"] == KEEP or row["id"] in literals or not _alt(row["alt"])
                or row["alt"] in literals.values()):
            raise ValueError("invalid or duplicate authored alt candidate")
        literals[row["id"]] = row["alt"]

    choice_raw = read_regular(directory / choice, 1024)
    selected = parse(choice_raw)
    if (not isinstance(selected, dict) or selected.keys() != {"candidate_id"}
            or not _id(selected["candidate_id"])):
        raise ValueError("model output may only choose an exact candidate ID")
    key = selected["candidate_id"]
    if key != KEEP and key not in literals:
        raise ValueError("unknown candidate ID")

    registry_raw = read_regular(directory / registry.name, REGISTRY_LIMIT)
    if (sha256(registry_raw).hexdigest() != spec["registry_sha256"]
            or parse(registry_raw).get("assets") != entries):
        raise ValueError("author policy does not match current registry bytes")
    asset_id = spec["asset_id"]
    verified = _inspect(asset_id, entries.get(asset_id), directory, _Budget(), spec["human_use_scope"])
    if not verified["eligible_for_manifest"] or verified.get("png_sha256") != spec["source_png_sha256"]:
        raise ValueError("registered PNG, evidence bytes or use scope did not match")
    result = {"state": "kept_baseline" if key == KEEP else "proposal_written", "candidate_id": key,
              "policy_sha256": policy_sha256, "choice_sha256": sha256(choice_raw).hexdigest(),
              "registry_sha256": spec["registry_sha256"], "source_png_sha256": verified["png_sha256"],
              "evidence_sha256": verified["evidence_sha256"], "author_review_required": True,
              "publication_approved": False}
    if key != KEEP:
        raw = (json.dumps({"schema": PROPOSAL_SCHEMA, "asset_id": asset_id,
                           "source_png_sha256": verified["png_sha256"], "alt": literals[key]},
                          ensure_ascii=False, indent=2) + "\n").encode()
        if read_regular(directory / registry.name, REGISTRY_LIMIT) != registry_raw:
            raise ValueError("registry changed during verification")
        write_new(directory / output, raw)
        result.update(proposal=output, proposal_sha256=sha256(raw).hexdigest())
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("registry", "policy", "choice", "output"):
        parser.add_argument(field)
    parser.add_argument("--policy-sha256", required=True)
    try:
        print(json.dumps(choose(**vars(parser.parse_args()))))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    raise SystemExit(main())
