import json
from io import BytesIO
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, call, patch

from editorial_proposal import approve, encode_proposal, make_proposal, read_bounded


class EditorialProposalTests(unittest.TestCase):
    def test_selection_preserves_bom_newlines_and_unselected_text(self):
        raw = "\ufeff  untouched  \r\n\r\n\t selected \u3000\n trailing\t".encode()
        p, result = make_proposal(raw, 2, 2)
        self.assertEqual(p["selection"], [{"paragraph": 2, "before": "\t selected \u3000", "after": "selected"}])
        self.assertEqual(result, "\ufeff  untouched  \r\n\r\nselected\n trailing\t".encode())
        self.assertEqual(approve(raw, encode_proposal(p)), result)
        with self.assertRaises(ValueError):
            approve(raw + b"!", encode_proposal(p))
        p["selection"][0]["after"] = "not approved"
        with self.assertRaises(ValueError):
            approve(raw, encode_proposal(p))

    def test_cli_no_replacement_and_real_edit_gate(self):
        tool = Path(__file__).with_name("editorial_proposal.py")
        with tempfile.TemporaryDirectory() as folder:
            source, review, output = (Path(folder) / name for name in ("draft.txt", "review.json", "approved.txt"))

            def run(*args):
                return subprocess.run([sys.executable, "-X", "utf8", "-B", str(tool), *map(str, args)],
                                      capture_output=True, check=False).returncode

            original = b"  Keep  \r\n\r\n  Trim  \r\n"
            source.write_bytes(original)
            self.assertEqual(run("preview", source, review, "--start", 2, "--end", 2), 0)
            self.assertFalse(output.exists())
            self.assertEqual(json.loads(review.read_bytes())["selection"][0]["after"], "Trim")
            exact_review = review.read_bytes()
            self.assertEqual(run("preview", source, review, "--start", 1, "--end", 1), 1)
            self.assertEqual(review.read_bytes(), exact_review)
            source.write_bytes(original + b"other")
            self.assertEqual(run("approve", source, review, output), 1)
            self.assertFalse(output.exists())
            source.write_bytes(original)
            self.assertEqual(run("approve", source, review, source), 1)
            self.assertEqual(run("approve", source, review, output), 0)
            self.assertEqual(output.read_bytes(), b"  Keep  \r\n\r\nTrim\r\n")
            self.assertEqual(run("approve", source, review, output), 1)
            self.assertEqual(source.read_bytes(), original)
            self.assertEqual(len(list(Path(folder).glob(".editorial-*"))), 0)
    def test_rejects_special_or_changed_input_before_reading(self):
        fake = SimpleNamespace(st_mode=stat.S_IFREG, st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT)
        with patch.object(Path, "lstat", return_value=fake):
            with self.assertRaisesRegex(ValueError, "ordinary"):
                read_bounded(Path("unopened"), 1024)
        with tempfile.TemporaryDirectory() as folder:
            source = Path(folder) / "text"
            source.write_bytes(b"abc")
            self.assertEqual(read_bounded(source, 3), b"abc")
            with self.assertRaisesRegex(ValueError, "size"):
                read_bounded(source, 2)
            with self.assertRaisesRegex(ValueError, "ordinary"):
                read_bounded(Path(folder), 1024)
            with patch.object(os.path, "samestat", return_value=False):
                with self.assertRaisesRegex(ValueError, "changed"):
                    read_bounded(source, 1024)

    def test_bounded_read_sizes_requests_from_descriptor_and_limits_late_growth(self):
        def read_case(data, size, maximum, requests, expected):
            info = SimpleNamespace(st_mode=stat.S_IFREG, st_dev=1, st_ino=2, st_size=size)
            with BytesIO(data) as fake:
                fake.fileno = Mock(return_value=42)
                spy = Mock(wraps=fake.read)
                fake.read = spy
                with (patch.object(Path, "lstat", return_value=info),
                      patch.object(os, "open", return_value=42),
                      patch.object(os, "fdopen", return_value=fake),
                      patch.object(os, "fstat", return_value=info)):
                    if expected is None:
                        with self.assertRaisesRegex(ValueError, "size"):
                            read_bounded(Path("unopened"), maximum)
                    else:
                        self.assertEqual(read_bounded(Path("unopened"), maximum), expected)
                self.assertEqual(spy.call_args_list, [call(n) for n in requests])

        read_case(b"abc", 3, 128 * 1024**2, [4], b"abc")
        read_case(b"abc", 3, 2, [], None)
        read_case(b"abc", 1, 3, [2, 2, 1], b"abc")
        read_case(b"abcd", 1, 3, [2, 2], None)

    def test_selected_literal_is_exact_once_and_other_occurrences_are_preserved(self):
        raw = b"The old bridge\r\n\r\nLook at the old bridge.\r\n"
        p, revised = make_proposal(raw, 2, 2, original="old bridge", replacement="stone bridge")
        self.assertEqual(p["kind"], "replace-once-v1")
        self.assertEqual(revised, b"The old bridge\r\n\r\nLook at the stone bridge.\r\n")
        self.assertEqual(approve(raw, encode_proposal(p)), revised)
        for source, start, end, original, replacement in (
            (b"aaaa", 1, 1, "aa", "b"),
            (b"aa aa", 1, 1, "aa", "b"),
            (b"red\nblue", 2, 2, "red", "green"),
            (b"red\nblue", 1, 2, "red", "green"),
            (b"red", 1, 1, "red", "new\nparagraph"),
        ):
            with self.subTest(source=source, start=start, end=end):
                with self.assertRaises(ValueError):
                    make_proposal(source, start, end, original=original, replacement=replacement)
        with self.assertRaises(ValueError):
            approve(raw + b"new outside selection", encode_proposal(p))

    def test_replacement_cli_requires_preview_and_explicit_fresh_approval(self):
        tool = Path(__file__).with_name("editorial_proposal.py")
        with tempfile.TemporaryDirectory() as folder:
            source, review, output = (Path(folder) / name for name in ("draft.txt", "review.json", "new.txt"))
            source.write_bytes(b"old outside\r\nold edited\n")
            prefix = [sys.executable, "-X", "utf8", "-B", str(tool)]
            result = subprocess.run([*prefix, "preview", str(source), str(review), "--start", "2",
                                     "--end", "2", "--original", "old", "--replacement", "new"],
                                    capture_output=True, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse(output.exists())
            result = subprocess.run([*prefix, "approve", str(source), str(review), str(output)],
                                    capture_output=True, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(output.read_bytes(), b"old outside\r\nnew edited\n")
            self.assertEqual(source.read_bytes(), b"old outside\r\nold edited\n")

    def test_batch_edits_distinct_paragraphs_in_reproducible_source_order(self):
        raw = "\ufeffred right\r\n\r\nred outside\nred left".encode()
        edits = [
            {"paragraph": 3, "original": "red", "replacement": "gold"},
            {"paragraph": 1, "original": "right", "replacement": "center"},
        ]
        p, after = make_proposal(raw, edits=edits)
        self.assertEqual(p["kind"], "replace-batch-v1")
        self.assertEqual([row["paragraph"] for row in p["selection"]], [1, 3])
        self.assertEqual(p, make_proposal(raw, edits=list(reversed(edits)))[0])
        self.assertEqual(approve(raw, encode_proposal(p)), after)
        self.assertEqual(after, "\ufeffred center\r\n\r\nred outside\ngold left".encode())
        for bad in ([edits[0]] * 2, edits + [{"paragraph": 4, "original": "red", "replacement": "blue"}],
                    [{"paragraph": 2, "original": "e", "replacement": "X"},
                     {"paragraph": 3, "original": "red", "replacement": "gold"}],
                    [{"paragraph": n + 1, "original": "red", "replacement": "gold"} for n in range(9)]):
            with self.assertRaises(ValueError):
                make_proposal(raw, edits=bad)
        with self.assertRaises(ValueError):
            approve(raw.replace(b"outside", b"untouched"), encode_proposal(p))
        with self.assertRaises(ValueError):
            approve(raw, encode_proposal({**p, "selection": []}))

    def test_batch_cli_validates_manifest_then_previews_and_approves(self):
        tool = Path(__file__).with_name("editorial_proposal.py")
        with tempfile.TemporaryDirectory() as folder:
            source, manifest, review, output = (Path(folder) / n for n in ("draft", "edits.json", "review.json", "new"))
            original = b"old north\r\n\r\nold south\n"
            source.write_bytes(original)
            prefix = [sys.executable, "-X", "utf8", "-B", str(tool)]

            def run(*args):
                return subprocess.run([*prefix, *map(str, args)], capture_output=True, check=False).returncode

            manifest.write_bytes(b'{"edits":[{"paragraph":1,"paragraph":2,"original":"old","replacement":"new"}]}')
            self.assertEqual(run("preview-batch", source, manifest, review), 1)
            self.assertFalse(review.exists())
            manifest.write_text(json.dumps({"edits": [
                {"paragraph": 2, "original": "south", "replacement": "east"},
                {"paragraph": 1, "original": "north", "replacement": "west"},
            ]}), encoding="utf-8")
            self.assertEqual(run("preview-batch", source, manifest, review), 0)
            self.assertFalse(output.exists())
            self.assertEqual(run("approve", source, review, output), 0)
            self.assertEqual(output.read_bytes(), b"old west\r\n\r\nold east\n")
            self.assertEqual(run("approve", source, review, output), 1)
            self.assertEqual(source.read_bytes(), original)
