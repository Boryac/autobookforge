"""Draft two review-only book positioning layouts from exact author-supplied facts."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys
from unicodedata import category

from editorial_proposal import read_bounded, write_new


MAX_INPUT = 8 * 1024
MAX_COPY = 850
FIELD_LIMITS = {"title": 60, "genre": 40, "summary": 260, "desired_audience": 100}
FIELDS = set(FIELD_LIMITS) | {"approved_features"}


def factual_line(value, limit, label):
    if (not isinstance(value, str) or not value or value != value.strip() or len(value) > limit
            or any(category(char) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for char in value)):
        raise ValueError(f"{label} requires one exact nonblank line of at most {limit} characters")
    return value


def load_facts(raw: bytes) -> dict:
    if len(raw) > MAX_INPUT:
        raise ValueError("fact sheet exceeds 8 KiB")

    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("duplicate fact sheet field")
            result[key] = value
        return result

    data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    if not isinstance(data, dict) or data.keys() != FIELDS:
        raise ValueError("fact sheet requires exactly title, genre, summary, approved_features and desired_audience")
    facts = {key: factual_line(data[key], limit, key) for key, limit in FIELD_LIMITS.items()}
    features = data["approved_features"]
    if not isinstance(features, list) or not 1 <= len(features) <= 4:
        raise ValueError("supply one to four author-approved features")
    facts["approved_features"] = [factual_line(value, 60, "approved feature") for value in features]
    if len(set(facts["approved_features"])) != len(features):
        raise ValueError("approved features must be distinct")
    return facts


def draft(raw: bytes) -> dict:
    facts = load_facts(raw)
    rows = "\n".join("- " + feature for feature in facts["approved_features"])
    title = f"《{facts['title']}》"
    description = (
        f"{title}\n类型：{facts['genre']}\n\n"
        f"{facts['summary']}\n\n书中内容：\n{rows}\n\n"
        f"作者希望写给：{facts['desired_audience']}"
    )
    reader_intro = (
        f"作者希望写给：{facts['desired_audience']}\n\n"
        f"{title}｜{facts['genre']}\n\n"
        f"可先了解：\n{rows}\n\n内容简介：{facts['summary']}"
    )
    if max(len(description), len(reader_intro)) > MAX_COPY:
        raise ValueError("draft exceeds review copy limit")
    return {
        "kind": "author-facts-book-positioning-v1",
        "fact_sheet_sha256": sha256(raw).hexdigest(),
        "state": "review_only_author_approval_required",
        "scope": "only_supplied_facts_and_stated_intended_audience",
        "facts": facts,
        "candidates": [
            {"id": "content-first", "label": "内容先行", "copy": description},
            {"id": "reader-first", "label": "读者先行", "copy": reader_intro},
        ],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("facts", type=Path, help="explicit local JSON fact sheet")
    parser.add_argument("output", type=Path, help="new local review-only candidate JSON")
    args = parser.parse_args()
    try:
        proposed = draft(read_bounded(args.facts, MAX_INPUT))
        write_new(args.output, (json.dumps(proposed, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
    except (OSError, ValueError, RecursionError) as error:
        print(f"Book positioning draft refused: {error}", file=sys.stderr)
        return 1
    print("Saved two review-only drafts; author approval required. Nothing was published.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
