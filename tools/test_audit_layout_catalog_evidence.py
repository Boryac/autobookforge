from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from audit_layout_catalog_evidence import audit


class CatalogEvidenceTest(unittest.TestCase):
    def test_exact_current_css_same_source_control_not_qualified(self):
        with TemporaryDirectory() as folder:
            root=Path(folder)
            source=BookSplit("One",[Chapter(0,"Opening","An intact literal source paragraph.")])
            altered=BookSplit("Other",[Chapter(0,"Opening","A materially different authored passage.")])
            for name,style,book in [("baseline","literary",source),("candidate","minimal",source),("other","minimal",altered)]:
                build_epub(book,str(root/(name+".epub")),style=style,title_page=False,page_ornament="none")
            def pin(name):
                p=root/(name+".epub")
                return {"file":p.name,"sha256":sha256(p.read_bytes()).hexdigest()}
            manifest={"schema":"autobookforge.layout-catalog-evidence.v1","styles":[
                {"style":"minimal","samples":[{"candidate":pin("candidate"),"control":pin("baseline")}]}
            ]}
            report=audit(root,json.dumps(manifest).encode())
            self.assertEqual(report["static_matched_candidate_count"],1)
            self.assertEqual(report["publication_qualified_count"],None)
            row=report["styles"][0]
            self.assertEqual(row["independent_source_samples"],1)
            self.assertIn("needs_second_independent_source",row["holds"])
            self.assertIn("reader_print_editor_approval_not_evaluated",row["holds"])
            manifest["styles"][0]["samples"][0]["control"]=pin("candidate")
            same=audit(root,json.dumps(manifest).encode())
            self.assertEqual(same["styles"][0]["samples"][0]["state"],"control_not_distinct")
            manifest["styles"][0]["samples"][0]["control"]=pin("baseline")
            manifest["styles"][0]["samples"][0]["candidate"]=pin("other")
            report=audit(root,json.dumps(manifest).encode())
            self.assertEqual(report["static_matched_candidate_count"],0)
            self.assertEqual(report["styles"][0]["samples"][0]["state"],"content_changed_or_unverifiable")
            manifest["styles"][0]["samples"][0]["candidate"]=pin("candidate")|{"sha256":"0"*64}
            with self.assertRaises(ValueError):
                audit(root,json.dumps(manifest).encode())
