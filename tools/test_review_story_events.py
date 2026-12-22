from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from review_story_events import story_review


def event(event_id, label, paragraph, text, people=None):
    return {"id": event_id, "date": label, "paragraph": paragraph, "text": text,
            "characters": [] if people is None else people}


def manifest(*rows):
    return json.dumps({"events": list(rows)}, ensure_ascii=False).encode()


class StoryEventReviewTests(unittest.TestCase):
    def test_explicit_source_order_offsets_and_dates_not_rewritten(self):
        source = "\ufeff📚开门。\r\n\r\n她说‘1999-12-31’。\r\n回到旧桥。\n再到门前。".encode()
        sidecar = manifest(event("gate", "1902-05-21", 4, "再到门前。", ["mei"]),
                           event("gate", "1902-05-20", 1, "📚开门。", ["mei", "bo"]),
                           event("bridge", "1901-04-19", 3, "回到旧桥。", ["bo"]))
        report = story_review(source, sidecar)
        self.assertEqual(report["source_sha256"], sha256(source).hexdigest())
        self.assertEqual(report["sidecar_sha256"], sha256(sidecar).hexdigest())
        self.assertEqual([x["id"] for x in report["events"]], ["gate", "bridge", "gate"])
        self.assertEqual([x["manifest_ordinal"] for x in report["events"]], [2, 3, 1])
        self.assertEqual([x["source"]["line"] for x in report["events"]], [1, 4, 5])
        body = source.decode("utf-8-sig")
        self.assertEqual([body[x["source"]["start"]:x["source"]["end"]] for x in report["events"]],
                         ["📚开门。", "回到旧桥。", "再到门前。"])
        self.assertEqual(report["findings"], [
            {"code": "earlier_iso_label_in_source_order", "events": [1, 2]},
            {"code": "duplicate_event_id", "events": [1, 3]},
            {"code": "conflicting_declared_date_labels", "events": [1, 3]},
        ])
        self.assertEqual(report["character_references"], [{"id": "mei", "events": [1, 3]},
                                                           {"id": "bo", "events": [1, 2]}])

    def test_no_inference_from_prose_and_equal_dates_not_conflicts(self):
        src = b'1900-03-02 in ordinary prose.\nFlashback.\nAt gate.\nBefore sunset.\nShared morning.'
        events = manifest(event("a", "1902-02-28", 2, "Flashback."),
                          event("b", "sunset", 3, "At gate."),
                          event("c", "1902-02-28", 4, "Before sunset."),
                          event("d", "1902-02-30", 5, "Shared morning."))
        self.assertEqual(story_review(src, events)["findings"],
                         [{"code": "invalid_iso_shaped_date_label", "events": [4]}])
        with self.assertRaisesRegex(ValueError, "matches exactly"):
            story_review(src.replace(b"Flashback.", b"Flashback!"), events)
        with self.assertRaises(ValueError):
            story_review(src, manifest(event("a", "morning", 2, "Flashback."),
                                       event("b", "afternoon", 2, "Flashback.")))
        duplicate = b'{"events":[],"events":[]}'
        with self.assertRaisesRegex(ValueError, "duplicate"):
            story_review(src, duplicate)

    def test_real_cli_writes_new_report_without_changing_mss_or_sidecar(self):
        raw = b'First scene.\r\n\r\nSecond scene.\n'
        side = manifest(event("first", "dusk", 1, "First scene.", ["lee"]),
                        event("first", "dusk", 2, "Second scene.", ["lee"]))
        with TemporaryDirectory() as root:
            draft, spec, report = (Path(root) / x for x in ("source.txt", "events.json", "report.json"))
            draft.write_bytes(raw)
            spec.write_bytes(side)
            tool = Path(__file__).with_name("review_story_events.py")
            command = [sys.executable, "-X", "utf8", "-B", str(tool), str(draft), str(spec)]
            self.assertEqual(subprocess.run([*command, str(report)], capture_output=True).returncode, 0)
            frozen = report.read_bytes()
            self.assertEqual(json.loads(frozen)["findings"], [{"code": "duplicate_event_id", "events": [1, 2]}])
            for existing in (draft, spec, report):
                self.assertEqual(subprocess.run([*command, str(existing)], capture_output=True).returncode, 1)
            self.assertEqual(draft.read_bytes(), raw)
            self.assertEqual(spec.read_bytes(), side)
            self.assertEqual(report.read_bytes(), frozen)
