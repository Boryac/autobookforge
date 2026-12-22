from pathlib import Path
import tempfile
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.reference_table import ReferenceTable
from autobookforge.core.epub_builder import build_epub,normalize_style,style_choices
from autobookforge.core.epub_baseline import compare
from autobookforge.core.splitter import BookSplit,Chapter


class RegistryFolioLayoutTest(unittest.TestCase):
    def test_table_exhibit_does_not_change_cells_headers_or_source(self):
        self.assertEqual(normalize_style("表册"),"registryfolio")
        self.assertEqual([p["id"] for p in style_choices()].count("registryfolio"),1)
        header=("项目","记录")
        rows=(("第一项","明确的原文说明"),("登记号","ABFBOOK0123456789LONG"))
        caption="作者明确的资料表"
        source="表前说明。\n"+caption+"\n"+" | ".join(header)+"\n"+"\n".join(" | ".join(row) for row in rows)+"\n表后说明。"
        book=BookSplit("参考札记",[Chapter(0,"第一章 资料记录",source)])
        spec=ReferenceTable(0,caption,header,rows)
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            for style in ("literary","registryfolio"):
                build_epub(book,str(root/f"{style}.epub"),style=style,title_page=False,page_ornament="none",reference_table=spec)
            with ZipFile(root/"registryfolio.epub") as z:
                css=z.read("EPUB/style/main.css").decode("utf8")
                self.assertIn("max-width:34em",css)
                self.assertIn("table-layout:fixed",css)
                page=z.read("EPUB/chap_0000.xhtml")
                doc=ET.fromstring(page)
                table=doc.find(".//{*}table[@class='abf-reference-table']")
                self.assertEqual(table.findtext("{*}caption"),caption)
                self.assertEqual([el.get("scope") for el in table.findall("{*}thead/{*}tr/{*}th")],["col","col"])
                for i,tr in enumerate(table.findall("{*}tbody/{*}tr")):
                    self.assertEqual(tr[0].get("scope"),"row")
                    self.assertEqual(tuple("".join(cell.itertext()) for cell in tr),rows[i])
                with ZipFile(root/"literary.epub") as base:
                    self.assertEqual(page,base.read("EPUB/chap_0000.xhtml"))
            self.assertEqual(compare((root/"literary.epub").read_bytes(),(root/"registryfolio.epub").read_bytes())["state"],"matched_scope")