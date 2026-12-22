from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

import run_local_epub_batch as local
from retry_local_epub_batch import retry


class LocalBatchRetryTest(unittest.TestCase):
    def test_actual_failed_slot_retries_only_same_verified_job(self):
        with TemporaryDirectory() as scratch:
            path=Path(scratch)
            source,out=path/"src",path/"out"
            source.mkdir()
            out.mkdir()
            dig=lambda p:sha256(p.read_bytes()).hexdigest()
            rows=[]
            for key,body in (("first","The successful book keeps its independent text."),
                             ("second","The second book alone should appear in the retry folder.")):
                file=source/(key+".txt")
                file.write_text("Chapter One\n\n"+body,encoding="utf-8")
                rows.append({"id":key,"source":file.name,"source_sha256":dig(file),"title":key.capitalize()+" proof",
                             "author":"Approved author","language":"en","style":"minimal"})
            plan,receipt=path/"plan.json",path/"receipt.json"
            plan.write_text(json.dumps({"schema":"autobookforge.local-epub-batch-plan.v1","batch_id":"example",
                                       "jobs":rows}),encoding="utf-8")
            plan_sha=dig(plan)
            approved=local.batch(plan,source,out,plan_sha)
            real_run=local._BatchPipeline.run

            def temporary_pipeline_failure(worker,input_path,options):
                if options.title==rows[1]["title"]:
                    raise RuntimeError("Synthetic transient worker failure")
                return real_run(worker,input_path,options)

            with patch.object(local._BatchPipeline,"run",temporary_pipeline_failure):
                result=local.batch(plan,source,out,plan_sha,accept=approved["accept"])
            self.assertEqual([row["status"] for row in result["results"]],["generated","hold_job_failed"])
            receipt.write_text(json.dumps(result),encoding="utf-8")
            receipt_sha=dig(receipt)
            original=out/"batch-example"
            kept=original/"book-first.epub"
            self.assertEqual(dig(kept),result["results"][0]["output_sha256"])
            self.assertFalse((original/"book-second.epub").exists())
            self.assertRaises(ValueError,retry,receipt,source,out,receipt_sha,["first"])
            self.assertRaises(ValueError,retry,receipt,source,out,receipt_sha,["unselected"])
            self.assertRaises(ValueError,retry,receipt,source,out,"0"*64,["second"])
            preview=retry(receipt,source,out,receipt_sha,["second"])
            target=out/"retry-example"
            self.assertFalse(target.exists())
            # A previous success is part of the exact retained batch, not just
            # a trusted status string. Same-length mutation still must veto.
            retained=kept.read_bytes()
            kept.write_bytes(retained[:-1]+bytes([retained[-1]^1]))
            with self.assertRaisesRegex(ValueError,"retained successful EPUB"):
                retry(receipt,source,out,receipt_sha,["second"])
            with self.assertRaisesRegex(ValueError,"retained successful EPUB"):
                retry(receipt,source,out,receipt_sha,["second"],accept=preview["accept"])
            self.assertFalse(target.exists())
            kept.unlink()  # exact synthetic fixture only
            with self.assertRaisesRegex(ValueError,"retained successful EPUB"):
                retry(receipt,source,out,receipt_sha,["second"])
            self.assertFalse(target.exists())
            kept.write_bytes(retained)
            second=source/"second.txt"
            original_text=second.read_bytes()
            second.write_bytes(original_text+b" changed")
            self.assertRaises(ValueError,retry,receipt,source,out,receipt_sha,["second"],accept=preview["accept"])
            self.assertFalse(target.exists())
            second.write_bytes(original_text)
            other=original/"book-second.epub"
            other.write_bytes(b"manually filled after original receipt")
            self.assertRaises(FileExistsError,retry,receipt,source,out,receipt_sha,["second"])
            other.unlink()  # exact synthetic fixture only
            self.assertFalse(target.exists())
            recovered=retry(receipt,source,out,receipt_sha,["second"],accept=preview["accept"])
            self.assertEqual((recovered["state"],[row["id"] for row in recovered["results"]]),("complete",["second"]))
            artifact=target/"book-second.epub"
            self.assertEqual(dig(artifact),recovered["results"][0]["output_sha256"])
            with ZipFile(artifact) as zipped:
                html=" ".join(zipped.read(name).decode("utf-8") for name in zipped.namelist() if name.endswith(".xhtml"))
                self.assertIn("The second book alone",html)
                self.assertNotIn("The successful book",html)
            self.assertFalse((target/"book-first.epub").exists())
            self.assertEqual(dig(kept),result["results"][0]["output_sha256"])
            self.assertRaises(FileExistsError,retry,receipt,source,out,receipt_sha,["second"],accept=preview["accept"])
            self.assertEqual(dig(artifact),recovered["results"][0]["output_sha256"])
