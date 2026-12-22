from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from check_epub_asset_inventory import inventory
from export_reviewed_cover import export
from make_chapter_texture import write_texture
from prepare_registered_cover_pair import prepare
from review_cover_candidates import review


def _json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf8")


def _pin(path):
    return sha256(path.read_bytes()).hexdigest()


def _fixture(d):
    art, evidence, registry, selection = (d / n for n in ("landscape.png", "record.txt", "registry.json", "selection.json"))
    write_texture("river-mist-landscape", art)
    evidence.write_text("Synthetic source record only. No assertion of publication rights.", encoding="utf8")
    title, author, scope = "山河手记", "林青", "Synthetic local cover review"
    entry = dict(png=art.name, png_sha256=_pin(art), evidence=evidence.name, evidence_sha256=_pin(evidence),
                 source_label="原创程序山水样张", credit="AutoBookForge 程序山水", human_use_scope=scope)
    _json(registry, {"schema": "autobookforge.local-assets.v1", "assets": {"landscape": entry}})
    _json(selection, dict(schema="autobookforge.registered-cover-pair.v1", asset_id="landscape", scope=scope,
                          source_sha256=entry["png_sha256"], evidence_sha256=entry["evidence_sha256"],
                          title=title, author=author, panel_crop=[0, 0, 896, 420],
                          width_mm="81.28", height_mm="130.048", target_ppi=300))
    pair = prepare(registry, selection.name, "pair")
    brief = d / "pair" / "brief.json"
    source = d / "book.txt"
    source.write_text(title + "\n\n第一章 山口\n\n雨停以后，我在河岸记下谷口的风声与行船的方向。", encoding="utf8")
    return title, author, scope, registry, pair, brief, source


class RegisteredCoverWorkflowTest(unittest.TestCase):
    def test_real_pair_explicit_synthetic_accept_and_actual_archive_inventory(self):
        with TemporaryDirectory() as folder:
            self.verify(Path(folder))

    def verify(self, d):
        title, author, scope, registry, pair, brief, source = _fixture(d)
        self.assertFalse(pair["publication_approved"])
        self.assertEqual(_pin(brief), pair["brief_sha256"])
        self.assertEqual((pair["title"], pair["author"]), (title, author))
        report = review(brief)
        self.assertIsNone(report["human_record"])
        self.assertEqual(report["book"], {"title": title, "author": author})
        chosen, other = sorted(report["candidates"], key=lambda row: row["id"], reverse=True)
        self.assertEqual(chosen["id"], "full-width-panel")
        self.assertEqual(chosen["technical_holds"], [])
        decision = brief.parent / "decision.json"
        _json(decision, {"schema": "autobookforge.cover-decision.v1",
                         "brief_sha256": report["brief_sha256"], "candidate_id": chosen["id"],
                         "candidate_sha256": chosen["sha256"], "decision": "accept",
                         "reviewer": "Synthetic test operator",
                         "reason": "Test fixture deliberately selects the exact panel candidate."})
        accepted = review(brief, decision=decision.name, output="review.json")
        self.assertFalse(accepted["publication_approved"])
        self.assertEqual(accepted["book"], report["book"])
        self.assertEqual(accepted["human_record"]["candidate_sha256"], chosen["sha256"])
        dest = d / "reviewed.epub"
        def build(target, *, exact_title=title, exact_author=author):
            return export(source, _pin(source), brief, decision.name, "review.json", scope, target,
                          title=exact_title, author=exact_author, language="zh-Hans")
        for mismatch in ({"exact_title": title + "修订版"}, {"exact_author": author + "乙"}):
            rejected_metadata = d / "mismatch.epub"
            with self.assertRaisesRegex(ValueError, "title and author"):
                build(rejected_metadata, **mismatch)
            self.assertFalse(rejected_metadata.exists())
        receipt_file = brief.parent / "review.json"
        frozen_receipt = receipt_file.read_bytes()
        altered = json.loads(frozen_receipt)
        altered["book"]["author"] = "换过的名字"
        _json(receipt_file, altered)
        with self.assertRaisesRegex(ValueError, "receipt is stale"):
            build(dest)
        self.assertFalse(dest.exists())
        receipt_file.write_bytes(frozen_receipt)
        exported = build(dest)
        self.assertFalse(exported["publication_approved"])
        self.assertEqual(exported["review_receipt_sha256"], _pin(brief.parent / "review.json"))
        self.assertEqual(exported["cover_sha256"], chosen["sha256"])
        self.assertEqual(exported["epub_sha256"], _pin(dest))
        with ZipFile(dest) as archive:
            self.assertEqual(archive.read("EPUB/cover.png"), (brief.parent / chosen["png"]).read_bytes())
            self.assertNotIn(other["sha256"], {sha256(archive.read(path)).hexdigest()
                                                   for path in archive.namelist() if path.endswith(".png")})
            package = ET.fromstring(archive.read("EPUB/content.opf"))
            self.assertEqual(package.findtext(".//{*}metadata/{*}title"), title)
            self.assertEqual(package.findtext(".//{*}metadata/{*}creator"), author)
        unchecked = inventory(dest, registry, epub_sha256=_pin(dest), scope=scope)
        self.assertEqual(unchecked["status"], "HOLD")
        verified = inventory(dest, registry, epub_sha256=_pin(dest), scope=scope, cover_sha256=chosen["sha256"])
        self.assertEqual(verified["status"], "CHECKED", verified)
        self.assertEqual([row["status"] for row in verified["images"]], ["SEPARATE-COVER-PIN"])
        self.assertFalse(verified["publication_approved"])

        original = (brief.parent / chosen["png"]).read_bytes()
        (brief.parent / chosen["png"]).write_bytes(original + b"stale")
        rejected = d / "stale.epub"
        with self.assertRaisesRegex(ValueError, "digest"):
            build(rejected)
        self.assertFalse(rejected.exists())
        self.assertEqual(_pin(dest), exported["epub_sha256"])
        (brief.parent / chosen["png"]).write_bytes(original)
        return exported, verified
