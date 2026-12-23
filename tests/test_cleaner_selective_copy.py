"""Exact-byte acceptance for selective Web cleaner TXT copies (no HTTP or filesystem)."""
from copy import deepcopy
import json
import unittest

from autobookforge.core.cleaner_fidelity import evaluate
from autobookforge.core.cleaner_selective_copy import materialize_selected_copy


BOM = b"\xef\xbb\xbf"


def review_manifest(report, decisions):
    def location(span):
        return {key: span[key] for key in ("first_line", "end_line_exclusive")}

    return {
        "schema": "autobookforge.web-cleaner-decisions.v1",
        "source_sha256": report["source_sha256"],
        "draft_utf8_sha256": report["draft_utf8_sha256"],
        "options": report["options"].copy(),
        "applied": False,
        "materialization_authorized": False,
        "decisions": [
            {
                "ordinal": i,
                "alignment": row["alignment"],
                "source": location(row["source"]),
                "draft": location(row["draft"]),
                "decision": decision,
            }
            for i, (row, decision) in enumerate(zip(report["changed_spans"], decisions), 1)
        ],
    }


def encode(manifest):
    return json.dumps(manifest, ensure_ascii=False).encode("utf-8")


class SelectiveCleanerCopyTest(unittest.TestCase):
    def setUp(self):
        self.raw = BOM + " 甲😀  \r\n不动的原稿\r 乙  \n末行不换行".encode("utf-8")
        self.report, self.draft = evaluate(self.raw, "fixture.txt")
        self.assertEqual(
            [(row["alignment"], row["source"]["first_line"]) for row in self.report["changed_spans"]],
            [("replace", 1), ("replace", 3)],
        )
        self.manifest = review_manifest(self.report, ["accept", "reject"])

    def test_selected_text_copy_preserves_bom_every_separator_and_nonselected_rows(self):
        out = materialize_selected_copy(self.raw, self.report, self.draft, encode(self.manifest), confirmed=True)
        self.assertEqual(out, BOM + "甲😀\r\n不动的原稿\r 乙  \n末行不换行".encode("utf-8"))
        self.assertNotEqual(out, self.draft)
        self.assertEqual(self.raw, BOM + " 甲😀  \r\n不动的原稿\r 乙  \n末行不换行".encode("utf-8"))

    def test_requires_explicit_confirmation_exact_pair_and_entire_ordered_manifest(self):
        changes = (
            lambda m: m["decisions"].reverse(),
            lambda m: m["decisions"].pop(),
            lambda m: m["decisions"][0].update(ordinal=True),
            lambda m: m["decisions"][0]["source"].update(first_line=True),
            lambda m: m["decisions"][0]["draft"].update(end_line_exclusive=3),
            lambda m: m["decisions"][0].update(decision="pending"),
            lambda m: m["options"].update(remove_ads=0),
            lambda m: m.update(source_sha256="0" * 64),
            lambda m: m.update(materialization_authorized=True),
            lambda m: m.update(private="DO NOT ACCEPT"),
        )
        for change in changes:
            modified = deepcopy(self.manifest)
            change(modified)
            with self.subTest(manifest=modified), self.assertRaises(ValueError):
                materialize_selected_copy(self.raw, self.report, self.draft, encode(modified), confirmed=True)
        valid = encode(self.manifest)
        for declared in (b'{"applied": false,' + valid[1:], b" " * (32 * 1024 + 1)):
            with self.subTest(byte_count=len(declared)), self.assertRaises(ValueError):
                materialize_selected_copy(self.raw, self.report, self.draft, declared, confirmed=True)
        with self.assertRaises(ValueError):
            materialize_selected_copy(self.raw, self.report, self.draft, valid, confirmed=False)
        with self.assertRaises(ValueError):
            materialize_selected_copy(self.raw.replace(b"\r", b"\n", 1), self.report, self.draft, valid, confirmed=True)
        with self.assertRaises(ValueError):
            materialize_selected_copy(self.raw, self.report, self.draft + b"x", valid, confirmed=True)

    def test_holds_accepted_multirow_changes_and_duplicate_rows_without_partial_output(self):
        for raw, expected_count in (
            (" 甲😀  \r\n原样\n 乙  \r\n 丙  \r\n末行".encode("utf8"), 2),
            (" 甲😀  \r\n原样\n 乙  \r\n锚行\n乙\r\n末行".encode("utf8"), 2),
        ):
            report, draft = evaluate(raw, "fixture.txt")
            self.assertEqual(len(report["changed_spans"]), expected_count)
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                materialize_selected_copy(
                    raw, report, draft, encode(review_manifest(report, ["accept", "accept"])), confirmed=True,
                )
            copy = materialize_selected_copy(
                raw, report, draft, encode(review_manifest(report, ["accept", "pending"])), confirmed=True,
            )
            self.assertEqual(copy, raw.replace(" 甲😀  ".encode("utf8"), "甲😀".encode("utf8"), 1))


    def test_selected_upload_replays_signed_source_once_and_returns_only_new_bytes(self):
        from io import BytesIO
        from unittest.mock import patch

        from autobookforge.api import cleaner_preview_upload as adapter
        from autobookforge.core.cleaner_fidelity import MAX_SOURCE
        from autobookforge.core.cleaner_selective_copy import MAX_DECISION_BYTES

        class CountedStream(BytesIO):
            def __init__(self, data):
                super().__init__(data)
                self.read_lengths = []

            def read(self, length=-1):
                self.read_lengths.append(length)
                return super().read(length)

        source = CountedStream(self.raw)
        decisions = CountedStream(encode(self.manifest))
        preview = adapter.preview_uploaded_cleaner(BytesIO(self.raw), "fixture.txt")
        receipt = {
            "source_sha256": self.report["source_sha256"],
            "draft_utf8_sha256": self.report["draft_utf8_sha256"],
            "download_receipt": preview["draft_download_receipt"],
        }
        with patch.object(adapter, "evaluate", wraps=adapter.evaluate) as evaluator:
            actual = adapter.selected_uploaded_cleaner_copy(
                source, "fixture.txt", decisions, confirmed=True, **receipt,
            )
        self.assertEqual(actual, BOM + "甲😀\r\n不动的原稿\r 乙  \n末行不换行".encode("utf-8"))
        self.assertEqual(source.read_lengths, [MAX_SOURCE + 1])
        self.assertEqual(decisions.read_lengths, [MAX_DECISION_BYTES + 1])
        self.assertEqual(evaluator.call_count, 1)
        self.assertEqual(source.getvalue(), self.raw)

    def test_selected_upload_rejects_stale_token_basename_options_and_busy_slot(self):
        from io import BytesIO
        from threading import BoundedSemaphore
        from unittest.mock import patch

        from autobookforge.api import cleaner_preview_upload as adapter

        preview = adapter.preview_uploaded_cleaner(BytesIO(self.raw), "fixture.txt")
        receipt = {
            "source_sha256": self.report["source_sha256"],
            "draft_utf8_sha256": self.report["draft_utf8_sha256"],
            "download_receipt": preview["draft_download_receipt"],
        }
        declared = encode(self.manifest)

        def selected(raw=self.raw, name="fixture.txt", confirmed=True, **overrides):
            return adapter.selected_uploaded_cleaner_copy(
                BytesIO(raw), name, BytesIO(declared), confirmed=confirmed, **{**receipt, **overrides},
            )

        for overrides in (
            {"raw": self.raw.replace(b"\r", b"\n", 1)},
            {"name": "same-shape.txt"},
            {"download_receipt": "0" * 64},
            {"normalize_spaces": True},
        ):
            with self.subTest(overrides=overrides), self.assertRaises(adapter.CleanerDraftChanged):
                selected(**overrides)
        with patch.object(adapter, "_DOWNLOAD_KEY", b"a synthetic restarted process"), self.assertRaises(adapter.CleanerDraftChanged):
            selected()
        with patch.object(adapter, "evaluate") as evaluate_mock, self.assertRaises(ValueError):
            selected(confirmed=False)
        evaluate_mock.assert_not_called()
        with (lock := BoundedSemaphore(1)), patch.object(adapter, "_SLOT", lock), self.assertRaises(adapter.CleanerPreviewBusy):
            selected()


if __name__ == "__main__":
    unittest.main()
