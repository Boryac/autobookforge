from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import run_local_epub_batch as local


class LocalBatchTest(unittest.TestCase):
    def test_two_actual_epubs_and_safe_survivor_on_individual_failure(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source,output=root/"sources",root/"outputs"
            source.mkdir()
            output.mkdir()
            first=source/"river.txt"
            second=source/"cloud.txt"
            first_text="Chapter One\n\nThe silver river milestone stays visible in this editorial example."
            second_text="第一章 开场\n\n云图校样专属正文仍然清楚可见。"
            first.write_text(first_text,encoding="utf-8")
            second.write_text(second_text,encoding="utf-8")
            dig=lambda p:sha256(p.read_bytes()).hexdigest()
            book_a={"id":"river","source":first.name,"source_sha256":dig(first),"title":"River Proof",
                    "author":"Editor A","language":"en","style":"minimal"}
            book_b={"id":"cloud","source":second.name,"source_sha256":dig(second),"title":"云记",
                    "author":"校样作者","language":"zh-Hans","style":"literary"}
            manifest=root/"plan.json"
            def plan(key):
                manifest.write_text(json.dumps({"schema":"autobookforge.local-epub-batch-plan.v1","batch_id":key,
                                                "jobs":[book_a,book_b]},ensure_ascii=False),encoding="utf-8")
                return dig(manifest)
            exact=plan("books")
            preview=local.batch(manifest,source,output,exact)
            self.assertEqual(preview["jobs_started"],0)
            self.assertEqual(list(output.iterdir()),[])
            with self.assertRaises(ValueError):
                local.batch(manifest,source,output,exact,accept="0"*64)
            second.write_text("changed bytes",encoding="utf-8")
            with self.assertRaises(ValueError):
                local.batch(manifest,source,output,exact,accept=preview["accept"])
            self.assertEqual(list(output.iterdir()),[])
            second.write_text(second_text,encoding="utf-8")
            result=local.batch(manifest,source,output,exact,accept=preview["accept"])
            self.assertEqual(result["state"],"complete",result)
            self.assertFalse(result["publication_approved"])
            batch_dir=output/"batch-books"
            for row,job,visible,absent in zip((book_a,book_b),result["results"],
                    ("silver river milestone","云图校样专属正文"),("云图校样专属正文","silver river milestone")):
                artifact=batch_dir/job["output"]
                self.assertEqual(job["output_sha256"],dig(artifact))
                with ZipFile(artifact) as zipfile:
                    names=zipfile.namelist()
                    self.assertFalse(any("cover" in name.lower() or "fonts/" in name for name in names))
                    body=" ".join(zipfile.read(name).decode("utf-8") for name in names if name.endswith(".xhtml"))
                    self.assertIn(visible,body)
                    self.assertNotIn(absent,body)
            self.assertEqual(len(list(batch_dir.iterdir())),2)
            self.assertEqual((book_a["source_sha256"],book_b["source_sha256"]),(dig(first),dig(second)))
            with self.assertRaises(FileExistsError):
                local.batch(manifest,source,output,exact,accept=preview["accept"])

            alternate=plan("partial")
            accepted=local.batch(manifest,source,output,alternate)
            execute=local._export
            attempts=[]
            def one_failure(row,*args):
                attempts.append(row["id"])
                if row["id"]=="cloud":
                    raise RuntimeError("simulated per-job runtime failure")
                return execute(row,*args)
            with patch.object(local,"_export",side_effect=one_failure):
                partial=local.batch(manifest,source,output,alternate,accept=accepted["accept"])
            self.assertEqual(attempts,["river","cloud"])
            self.assertEqual(partial["state"],"incomplete")
            self.assertEqual([item["status"] for item in partial["results"]],["generated","hold_job_failed"])
            kept=output/"batch-partial"/"book-river.epub"
            self.assertEqual(dig(kept),partial["results"][0]["output_sha256"])
            self.assertEqual(list(kept.parent.iterdir()),[kept])
