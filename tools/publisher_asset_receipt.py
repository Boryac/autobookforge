"""Emit an unsigned offline publisher preflight receipt for exact local inputs."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path

from check_publisher_asset import bounded_read, check, unique_fields


# The same immutable byte snapshot is both checked and hashed. The receipt
# intentionally accepts a smaller archive envelope than the standalone checker.
EPUB_LIMIT = 32 * 1024 * 1024
MANIFEST_LIMIT = 16 * 1024
EVIDENCE_LIMIT = 1024 * 1024


def failed(finding):
    return {"ok": False, "findings": [finding],
            "scope": "bytes-and-authored-markup", "publication_approved": False}


def make_receipt(epub: bytes, declaration: bytes, evidence: bytes) -> dict:
    if len(epub) > EPUB_LIMIT or len(declaration) > MANIFEST_LIMIT or len(evidence) > EVIDENCE_LIMIT:
        return failed("receipt-input-too-large")
    try:
        manifest = json.loads(declaration, object_pairs_hook=unique_fields)
    except (ValueError, RecursionError):
        return failed("invalid-declaration")
    result = check(BytesIO(epub), evidence, manifest)
    if result["ok"]:
        result["receipt"] = {
            "schema": "autobookforge.publisher-asset-preflight.v1",
            "epub_sha256": sha256(epub).hexdigest(),
            "declaration_sha256": sha256(declaration).hexdigest(),
            "evidence_sha256": sha256(evidence).hexdigest(),
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", type=Path, help="local EPUB snapshot (at most 32 MiB)")
    parser.add_argument("declaration", type=Path, help="local publisher declaration JSON (at most 16 KiB)")
    parser.add_argument("evidence", type=Path, help="local evidence (at most 1 MiB)")
    args = parser.parse_args()

    def snapshot(path, limit):
        with path.open("rb") as stream:
            return bounded_read(stream, limit)

    try:
        result = make_receipt(snapshot(args.epub, EPUB_LIMIT), snapshot(args.declaration, MANIFEST_LIMIT),
                              snapshot(args.evidence, EVIDENCE_LIMIT))
    except ValueError:
        result = failed("receipt-input-too-large")
    except OSError:
        result = failed("unreadable-receipt-input")
    print(json.dumps(result, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
