"""Compare one raw UTF-8 manuscript with a deterministic in-memory cleaner draft."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import sys

from autobookforge.core.cleaner_fidelity import (
    LINE_BREAK, MAX_GROUPS, MAX_LINES, MAX_SOURCE, evaluate, inspect, line_view, span,
)
from editorial_proposal import read_bounded, write_new


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--profile", required=True, choices=("no-ad-rules", "with-ad-rules"))
    parser.add_argument("--normalize-spaces", action="store_true")
    parser.add_argument("--smart-linebreak", action="store_true")
    parser.add_argument("--paragraph-indent", action="store_true")
    parser.add_argument("--source-sha256", help="independently confirmed exact source bytes")
    parser.add_argument("--draft-preview", type=Path, help="fresh unapproved TXT candidate; requires source SHA")
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".json":
            raise ValueError("choose explicit TXT input and a new JSON report")
        raw = read_bounded(args.source, MAX_SOURCE)
        if args.source_sha256 is not None and args.source_sha256 != sha256(raw).hexdigest():
            raise ValueError("source does not match the independently confirmed SHA-256")
        if args.draft_preview is not None:
            if (args.source_sha256 is None or args.draft_preview.suffix.lower() != ".txt"
                    or args.draft_preview.resolve() == args.source.resolve()
                    or os.path.lexists(args.draft_preview) or os.path.lexists(args.output)):
                raise ValueError("choose fresh separate report and preview paths and confirm source SHA-256")
        result, draft = evaluate(
            raw, args.source.name, remove_ads=args.profile == "with-ad-rules",
            normalize_spaces=args.normalize_spaces, smart_linebreak=args.smart_linebreak,
            paragraph_indent=args.paragraph_indent,
        )
        write_new(args.output, (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode())
        if args.draft_preview is not None:
            if sha256(draft).hexdigest() != result["draft_utf8_sha256"]:
                raise ValueError("preview digest does not match report")
            write_new(args.draft_preview, draft)
    except (ValueError, OSError) as exc:
        print(f"Cleaner fidelity review refused: {exc}", file=sys.stderr)
        return 1
    if args.draft_preview is not None:
        print("Wrote review-only report and unapproved separate TXT preview; no original changed.")
    else:
        print("Wrote review-only text differences without changing the manuscript or writing a draft.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
