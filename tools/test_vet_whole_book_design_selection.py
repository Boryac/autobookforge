from copy import deepcopy
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from PIL import Image
from vet_whole_book_design_selection import SCHEMA, evaluate, parse_policy


def h(raw):
    return sha256(raw).hexdigest()


def put(root, name, obj):
    raw = obj if isinstance(obj, bytes) else json.dumps(obj, ensure_ascii=False).encode()
    (root / name).write_bytes(raw)
    return {"file": name, "sha256": h(raw)}


def png(color):
    with Image.new("RGB", (64, 40), color) as image, BytesIO() as stream:
        image.save(stream, format="PNG")
        return stream.getvalue()


def fixture(root):
    titles = ("第一章 夜谈", "第二章 观测")
    turns = [
        {"speaker": "岚", "message": "都已收好了吗？", "side": "left"},
        {"speaker": "舟", "message": "纸上的记录还在。", "side": "right"},
    ]
    events = [
        {"date_label": "上午", "event": "把测量的数据记录在册。"},
        {"date_label": "下午", "event": "第二次重新读取标记。"},
    ]
    timeline = {"chapter_index": 1, "title": "潮汐观测记录", "events": events}
    child1 = put(root, "chat.json", {"chapter_index": 0, "turns": turns})
    child2 = put(root, "timeline.json", timeline)
    parent = put(root, "design.json", {"schema": "autobookforge.authored-composition.v1", "placements": [
        {"kind": "chat", "chapter_title": titles[0], "selection": child1["file"]},
        {"kind": "timeline", "chapter_title": titles[1], "selection": child2["file"]},
    ]})
    pad = "窗外的天色缓慢转亮，纸上的标记清晰起来。这是一段独立的正文。"
    raw = "\n\n".join([
        titles[0], *[v for t in turns for v in (t["speaker"], t["message"])], pad,
        titles[1], timeline["title"], *[v for e in events for v in (e["date_label"], e["event"])], pad,
    ]).encode()
    manuscript = put(root, "book.txt", raw)
    images = [put(root, f"opener-{i}.png", png(color)) for i, color in enumerate(("red", "blue"))]
    opener = put(root, "openers.json", {"schema": "autobookforge.chapter-figures.v1", "figures": [
        {"chapter_index": i, "chapter_title": titles[i], "placement": "chapter_opener",
         "png": p["file"], "sha256": p["sha256"], "alt": f"示意图 {i + 1}", "caption": "合成测试图"}
        for i, p in enumerate(images)
    ]})
    bundle = {"id": "quiet", "style": "literary", "composition": dict(parent, selections=[child1, child2]), "openers": None}
    spec = {"schema": SCHEMA, "source_sha256": manuscript["sha256"], "baseline_id": "quiet", "candidates": [
        bundle, dict(bundle, id="images", style="minimal", openers=opener),
    ]}
    put(root, "policy.json", spec)
    put(root, "model.json", {"candidate_id": "images"})
    return spec, images


class WholeBookDesignSelection(unittest.TestCase):
    def test_actual_v2_watermark_bundle_export_and_style_pair(self):
        from zipfile import ZipFile
        from export_approved_whole_book_design import export
        from compare_approved_whole_book_design import prepare_pair
        from test_export_approved_whole_book_design import decision, files
        from vet_whole_book_design_selection import encode_receipt
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            policy, _ = fixture(root)
            titles = ("第一章 夜谈", "第二章 观测")
            marks = [put(root, f"watermark-{i}.png", png(color)) for i, color in enumerate(("green", "purple"))]
            pin = put(root, "watermarks.json", {"schema": "autobookforge.chapter-watermarks.v1", "watermarks": [
                {"chapter_index": i, "chapter_title": titles[i], "png": row["file"],
                 "sha256": row["sha256"], "credit": f"作者底纹 {i+1}"} for i, row in enumerate(marks)]})
            policy["schema"] = "autobookforge.whole-book-design-policy.v2"
            for bundle in policy["candidates"]:
                bundle["openers"] = None
                bundle["watermarks"] = pin
            put(root, "policy.json", policy)
            paths = files(root)
            report = evaluate(*paths[:4])
            self.assertEqual(report["selected_watermark_image_pins"], marks)
            self.assertFalse(report["publication_approved"])
            self.assertFalse(paths[-1].exists())
            receipt = encode_receipt(report)
            paths[3].write_bytes(receipt)
            put(root, "decision.json", decision(receipt, report))
            out = export(*paths)
            self.assertFalse(out["publication_approved"])
            with ZipFile(paths[-1]) as archive:
                for i, row in enumerate(marks, 1):
                    chapter = archive.read(f"EPUB/chap_{i-1:04d}.xhtml").decode()
                    self.assertIn(f"作者底纹 {i}", chapter)
                    self.assertEqual(h(archive.read(f"EPUB/images/chapter-watermark-{i:03d}.png")), row["sha256"])
                self.assertIn(b"chapter-watermark-001.png", archive.read("EPUB/style/main.css"))
            pair = prepare_pair(*paths[:5], root/"pair")
            self.assertEqual(pair["state"], "awaiting_human_visual_review")
            self.assertEqual(pair["watermark_asset_evidence_still_required"], 2)
            self.assertFalse(pair["publication_approved"])
            (root/marks[0]["file"]).write_bytes(b"changed")
            with self.assertRaises(ValueError):
                export(*paths[:5], root/"stale.epub")
            self.assertFalse((root/"stale.epub").exists())
            (root/marks[0]["file"]).write_bytes(png("green"))
            policy["candidates"][0]["watermarks"] = None
            put(root, "policy.json", policy)
            revised = evaluate(*paths[:4])
            receipt = encode_receipt(revised)
            paths[3].write_bytes(receipt)
            put(root, "decision.json", decision(receipt, revised))
            with self.assertRaisesRegex(ValueError, "different structural"):
                prepare_pair(*paths[:5], root/"mismatch")
            self.assertFalse((root/"mismatch").exists())

    def test_explicit_v2_stack_authority_full_render_pair_and_gate(self):
        from compare_approved_whole_book_design import prepare_pair
        from check_editorial_design_candidate import evaluate as assess_pair
        from test_export_approved_whole_book_design import decision, files
        from vet_whole_book_design_selection import encode_receipt
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            policy, maps = fixture(root)
            titles = ("第一章 夜谈", "第二章 观测")
            marks = [put(root, f"texture-{i}.png", png(color)) for i, color in enumerate(("green", "purple"))]
            pin = put(root, "watermarks.json", {"schema": "autobookforge.chapter-watermarks.v1", "watermarks": [
                {"chapter_index": i, "chapter_title": titles[i], "png": row["file"],
                 "sha256": row["sha256"], "credit": f"作者底纹 {i+1}"} for i, row in enumerate(marks)]})
            policy["schema"] = "autobookforge.whole-book-design-policy.v2"
            for bundle in policy["candidates"]:
                bundle["openers"] = policy["candidates"][1]["openers"]
                bundle["watermarks"] = pin
            put(root, "policy.json", policy)
            paths = files(root)
            # Previously supported v2 defaults to disjoint art and must still hold.
            with self.assertRaises(ValueError):
                evaluate(*paths[:4])
            for bundle in policy["candidates"]:
                bundle["stack_chapter_art"] = True
            invalid = deepcopy(policy)
            invalid["candidates"][1]["stack_chapter_art"] = "true"
            with self.assertRaisesRegex(ValueError, "explicit boolean"):
                parse_policy(encode_receipt(invalid), policy["source_sha256"], b'{"candidate_id":"images"}')
            invalid = deepcopy(policy)
            invalid["candidates"][1]["watermarks"] = None
            with self.assertRaisesRegex(ValueError, "both pinned"):
                parse_policy(encode_receipt(invalid), policy["source_sha256"], b'{"candidate_id":"images"}')
            with self.assertRaisesRegex(ValueError, "model may supply only"):
                parse_policy(encode_receipt(policy), policy["source_sha256"],
                             b'{"candidate_id":"images","stack_chapter_art":true}')
            put(root, "policy.json", policy)
            selected = evaluate(*paths[:4])
            receipt = encode_receipt(selected)
            paths[3].write_bytes(receipt)
            put(root, "decision.json", decision(receipt, selected))
            target = root/"pair"
            result = prepare_pair(*paths[:5], target)
            self.assertEqual(result["state"], "awaiting_human_visual_review")
            self.assertEqual(result["inline_asset_evidence_still_required"], 2)
            self.assertEqual(result["watermark_asset_evidence_still_required"], 2)
            review = json.loads((target/"dossier.json").read_bytes())
            a, b = [(target/name).read_bytes() for name in ("baseline.epub","candidate.epub")]
            # Evidence is synthetic test data, not a real publication or rights approval.
            evidence = {}
            for i, (image, texture) in enumerate(zip(maps,marks)):
                note = f"Synthetic opener evidence {i}".encode()
                name = f"opener-{i}.txt"
                declaration = f"opener-{i}.json"
                evidence[name] = note
                evidence[declaration] = encode_receipt({
                    "chapter": f"EPUB/chap_{i:04d}.xhtml", "asset": f"EPUB/images/figure-{i+1:03d}.png",
                    "placement": "chapter_opener", "chapter_title": titles[i], "derivative_sha256": image["sha256"],
                    "evidence_sha256": h(note), "alt": f"示意图 {i+1}", "credit": "合成测试图"})
                review["inline_assets"].append({"declaration":declaration,"evidence":name})
                texture_note = f"Synthetic texture evidence {i}".encode()
                texture_name = f"texture-{i}.txt"
                evidence[texture_name] = texture_note
                review["watermark_assets"].append({"member":f"EPUB/images/chapter-watermark-{i+1:03d}.png",
                    "chapter_index":i,"sha256":texture["sha256"], "evidence":texture_name,
                    "evidence_sha256":h(texture_note)})
            held = assess_pair(a,b,encode_receipt(review),lambda name,_: evidence[name])
            self.assertEqual(held["state"], "hold")
            review["visual_verdict"] = "operator_reviewed_no_veto"
            assessed = assess_pair(a,b,encode_receipt(review),lambda name,_: evidence[name])
            self.assertEqual(assessed["state"], "eligible_for_editor_review", assessed)
            self.assertEqual(len(assessed["stacked_art_evidence"]), 2)
            self.assertFalse(assessed["publication_approved"])
            policy["candidates"][0]["stack_chapter_art"] = False
            put(root, "policy.json", policy)
            revised = evaluate(*paths[:4])
            paths[3].write_bytes(encode_receipt(revised))
            put(root, "decision.json", decision(paths[3].read_bytes(), revised))
            with self.assertRaisesRegex(ValueError,"different structural"):
                prepare_pair(*paths[:5], root/"different")
            self.assertFalse((root/"different").exists())

    def test_actual_cli_with_real_composition_opener_loaders_and_no_artifact(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            spec, images = fixture(root)
            inputs = [root / n for n in ("book.txt", "policy.json", "model.json", "receipt.json")]
            original = {p.name: h(p.read_bytes()) for p in root.iterdir()}
            cli = [sys.executable, "-B", str(Path(__file__).with_name("vet_whole_book_design_selection.py")), *map(str, inputs)]
            complete = subprocess.run(cli, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(complete.returncode, 0, complete.stderr)
            receipt = inputs[-1].read_bytes()
            record = json.loads(receipt)
            self.assertEqual(record["selected_bundle"], spec["candidates"][1])
            self.assertEqual(record["selected_opener_image_pins"], images)
            self.assertEqual(record["baseline_id"], "quiet")
            self.assertFalse(record["artifact_created"])
            self.assertFalse(record["publication_approved"])
            after = {p.name: h(p.read_bytes()) for p in root.iterdir() if p not in inputs[-1:]}
            self.assertEqual(after, original)
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(inputs[-1].read_bytes(), receipt)

    def test_rejects_stale_children_assets_source_and_wrong_chapter_title(self):
        for change in ("chat.json", "opener-0.png", "book.txt", "stale-anchor", "unregistered-child"):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as td:
                root = Path(td)
                author, _ = fixture(root)
                if change in ("chat.json", "opener-0.png", "book.txt"):
                    path = root / change
                    path.write_bytes(path.read_bytes() + b"x")
                elif change == "stale-anchor":
                    plan = json.loads((root / "design.json").read_bytes())
                    plan["placements"][0]["chapter_title"] = "第一章 错题"
                    parent = put(root, "design.json", plan)
                    for row in author["candidates"]:
                        row["composition"].update(parent)
                    put(root, "policy.json", author)
                else:
                    extra = put(root, "other.json", {"chapter_index": 0, "turns": []})
                    author["candidates"][1]["composition"]["selections"][0] = extra
                    put(root, "policy.json", author)
                output = root / "unused.json"
                with self.assertRaises(ValueError):
                    evaluate(root / "book.txt", root / "policy.json", root / "model.json", output)
                self.assertFalse(output.exists())

    def test_model_cannot_choose_unknown_id_or_add_paths_css_and_policy_rejects_unknown_style(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            author, _ = fixture(root)
            original = (root / "policy.json").read_bytes()
            for choice in ({"candidate_id": "unknown"}, {"candidate_id": "images", "path": "evil.json"},
                           {"candidate_id": "images", "css": "generated"}, {"candidate_id": "IMAGES"}):
                with self.assertRaisesRegex(ValueError, "model may supply only"):
                    parse_policy(original, author["source_sha256"], json.dumps(choice).encode())
            bad = deepcopy(author)
            bad["candidates"][1]["style"] = "unknown"
            with self.assertRaisesRegex(ValueError, "recognized built-in style"):
                parse_policy(json.dumps(bad).encode(), author["source_sha256"], b'{"candidate_id":"images"}')
