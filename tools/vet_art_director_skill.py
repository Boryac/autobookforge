"""Canonical art-director skill backed by the exact whole-book author-policy gate."""
import argparse
from pathlib import Path
from hashlib import sha256
import json
from editorial_proposal import read_bounded,write_new
from check_asset_print_quality import _safe_local
from vet_whole_book_design_selection import evaluate,encode_receipt

SKILL=Path(__file__).absolute().parent.parent/"skills"/"examples"/"skill-art-director"/"SKILL.md"


def prepare(source,policy,suggestion,receipt_path):
    receipt_path=Path(receipt_path)
    _safe_local(receipt_path)
    if receipt_path.suffix.lower()!=".json" or receipt_path.exists() or receipt_path.is_symlink():
        raise ValueError("need a new local standard vet receipt")
    skill=read_bounded(SKILL,16*1024)
    if b"name: skill-art-director" not in skill:
        raise ValueError("installed skill declaration mismatch")
    receipt=encode_receipt(evaluate(source,policy,suggestion,receipt_path))
    write_new(receipt_path,receipt)
    return {"schema":"autobookforge.art-director-skill-record.v1","skill":"skill-art-director",
            "skill_md_sha256":sha256(skill).hexdigest(),"native_receipt_sha256":sha256(receipt).hexdigest(),
            "artifact_created":False,"publication_approved":False}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("source","policy","suggestion","receipt_path"):
        p.add_argument(name,type=Path)
    try:
        print(json.dumps(prepare(**vars(p.parse_args())),ensure_ascii=True))
    except (OSError,ValueError,RecursionError) as error:
        p.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
