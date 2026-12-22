import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from run_local_epub_series import series

def h(raw):
    return sha256(raw).hexdigest()

class LocalSeriesBatchTest(TestCase):
    def test_actual_five_books_split_into_bounded_confirmed_group_runs(self):
        with TemporaryDirectory() as d:
            root=Path(d); source=root/"source"; out=root/"output";source.mkdir();out.mkdir()
            jobs=[]
            for i in range(5):
                raw=f"第一章 小记\n\n原稿第{i+1}册。这里是模拟出版正文。".encode()
                name=f"book-{i}.txt";(source/name).write_bytes(raw)
                jobs.append({"id":f"job-{i}","source":name,"source_sha256":h(raw),"title":f"第{i+1}册",
                             "author":"合成样稿","language":"zh-CN","style":"minimal"})
            plan=root/"series.json"
            plan.write_text(json.dumps({"schema":"autobookforge.local-epub-series.v1","series_id":"demo","jobs":jobs},
                                       ensure_ascii=False),encoding="utf8")
            sha=h(plan.read_bytes())
            preview=series(plan,source,out,sha)
            self.assertEqual(preview["state"],"preview")
            self.assertEqual([len(g["job_ids"]) for g in preview["groups"]],[3,2])
            self.assertEqual(list(out.iterdir()),[])
            with self.assertRaises(ValueError):
                series(plan,source,out,sha,accept="0"*64)
            result=series(plan,source,out,sha,accept=preview["accept"])
            self.assertEqual(result["state"],"generated")
            self.assertFalse(result["publication_approved"])
            folder=out/"series-demo"
            self.assertEqual(len(list(folder.glob("**/*.epub"))),5)
            for group in result["groups"]:
                receipt=folder/group["receipt_file"]
                self.assertEqual(h(receipt.read_bytes()),group["receipt_sha256"])
            self.assertEqual([h((source/j["source"]).read_bytes()) for j in jobs],[j["source_sha256"] for j in jobs])
            with self.assertRaises((ValueError,FileExistsError)):
                series(plan,source,out,sha,accept=preview["accept"])
