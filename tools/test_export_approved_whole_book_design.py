import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from export_approved_whole_book_design import SCHEMA, export
from test_vet_whole_book_design_selection import fixture, h, put
from vet_whole_book_design_selection import encode_receipt, evaluate, run_frozen


def files(root):
    return tuple(root / n for n in ("book.txt", "policy.json", "model.json", "receipt.json", "decision.json", "new.epub"))


def decision(receipt, record, verdict="accept"):
    return {
        "schema": SCHEMA, "decision": verdict, "receipt_sha256": h(receipt),
        "candidate_id": record["selected_bundle"]["id"],
        **{k: record[k] for k in ("source_sha256", "policy_sha256", "suggestion_sha256")},
    }


class ApprovedWholeBookDesign(unittest.TestCase):
    def test_actual_vet_and_export_cli_produce_typed_epub_with_exact_pinned_pngs(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            _, images = fixture(root)
            paths = files(root)
            tools = Path(__file__).parent
            vet = [sys.executable, "-B", str(tools / "vet_whole_book_design_selection.py"), *map(str, paths[:4])]
            subprocess.run(vet, check=True, capture_output=True)
            receipt = paths[3].read_bytes()
            record = json.loads(receipt)
            put(root, "decision.json", decision(receipt, record))
            before = {p.name: h(p.read_bytes()) for p in root.iterdir()}
            cli = [sys.executable, "-B", str(tools / "export_approved_whole_book_design.py"), *map(str, paths)]
            run = subprocess.run(cli, capture_output=True)
            self.assertEqual(run.returncode, 0, run.stderr.decode("utf-8", errors="replace"))
            exported = json.loads(run.stdout)
            self.assertEqual(exported["epub_sha256"], h(paths[5].read_bytes()))
            self.assertEqual(exported["candidate_id"], "images")
            self.assertFalse(exported["publication_approved"])
            with ZipFile(paths[5]) as epub:
                for index, (image, marker) in enumerate(zip(images, (b"abf-chat", b"abf-timeline")), 1):
                    chapter = epub.read(f"EPUB/chap_{index - 1:04d}.xhtml")
                    self.assertIn(marker, chapter)
                    self.assertIn(f"images/figure-{index:03d}.png".encode(), chapter)
                    self.assertEqual(h(epub.read(f"EPUB/images/figure-{index:03d}.png")), image["sha256"])
                self.assertFalse(any(name.endswith("cover.png") for name in epub.namelist()))
            after = {p.name: h(p.read_bytes()) for p in root.iterdir() if p != paths[5]}
            self.assertEqual(after, before)
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(h(paths[5].read_bytes()), exported["epub_sha256"])

    def test_refuses_veto_forged_receipt_or_live_changes_before_freezing(self):
        for case in ("veto", "receipt-mutated", "new-model-choice", "asset-stale"):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as temp:
                root = Path(temp)
                fixture(root)
                paths = files(root)
                record = evaluate(*paths[:4])
                if case == "receipt-mutated":
                    record["requires_visual_gate"] = False
                receipt = encode_receipt(record)
                paths[3].write_bytes(receipt)
                put(root, "decision.json", decision(receipt, record, "veto" if case == "veto" else "accept"))
                if case == "new-model-choice":
                    put(root, "model.json", {"candidate_id": "quiet"})
                if case == "asset-stale":
                    image = root / "opener-0.png"
                    image.write_bytes(image.read_bytes() + b"x")
                with self.assertRaises(ValueError):
                    export(*paths)
                self.assertFalse(paths[-1].exists())

    def test_real_export_supports_more_than_four_exact_pinned_placements(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            spec, _ = fixture(root)
            paths = files(root)
            composition = json.loads((root / "design.json").read_bytes())
            extra_source, extra_child_pins = [], []
            for index, (prefix, speaker) in enumerate((("第三章", "山"), ("第四章", "河"), ("第五章", "湾")), 2):
                title = prefix + " 对照"
                turns = [
                    {"speaker": speaker + "甲", "message": speaker + "甲记下了新的位置。", "side": "left"},
                    {"speaker": speaker + "乙", "message": speaker + "乙标出核对的时间。", "side": "right"},
                ]
                child = put(root, f"chat-{index}.json", {"chapter_index": index, "turns": turns})
                extra_child_pins.append(child)
                composition["placements"].append({"kind": "chat", "chapter_title": title, "selection": child["file"]})
                extra_source.extend((title, *[row[key] for row in turns for key in ("speaker", "message")],
                                     "这一章另外保留了明确的普通叙述文字。"))
            master = put(root, "design.json", composition)
            source = paths[0].read_bytes() + b"\n\n" + "\n\n".join(extra_source).encode()
            paths[0].write_bytes(source)
            spec["source_sha256"] = h(source)
            original_pins = spec["candidates"][0]["composition"]["selections"]
            for bundle in spec["candidates"]:
                bundle["composition"] = dict(master, selections=original_pins + extra_child_pins)
            put(root, "policy.json", spec)
            prior = evaluate(*paths[:4])
            self.assertEqual(len(prior["selected_bundle"]["composition"]["selections"]), 5)
            receipt = encode_receipt(prior)
            paths[3].write_bytes(receipt)
            put(root, "decision.json", decision(receipt, prior))
            export(*paths)
            with ZipFile(paths[-1]) as epub:
                for i in range(2, 5):
                    self.assertIn(b"abf-chat", epub.read(f"EPUB/chap_{i:04d}.xhtml"))


    def test_actual_export_uses_frozen_bytes_if_input_changes_after_validation(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            _, image_pins = fixture(root)
            paths = files(root)
            record = evaluate(*paths[:4])
            receipt = encode_receipt(record)
            paths[3].write_bytes(receipt)
            put(root, "decision.json", decision(receipt, record))
            def change_live_then_export(selection, *, dry_run):
                paths[0].write_bytes(b"Changed live source after verification.")
                child = root / "chat.json"
                child.write_bytes(b"{}")
                live = root / "opener-0.png"
                live.write_bytes(b"changed live PNG")
                return run_frozen(selection, dry_run=dry_run)
            with patch("export_approved_whole_book_design.run_frozen", side_effect=change_live_then_export):
                result = export(*paths)
            self.assertEqual(result["source_sha256"], record["source_sha256"])
            with ZipFile(paths[-1]) as epub:
                self.assertIn(b"abf-chat", epub.read("EPUB/chap_0000.xhtml"))
                self.assertEqual(h(epub.read("EPUB/images/figure-001.png")), image_pins[0]["sha256"])
