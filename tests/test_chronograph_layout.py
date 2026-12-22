from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from tools.check_epub_stylesheet_links import HTML, OCF, OPF, inspect_links, local_path

from autobookforge.core.authored_timeline import load_authored_timeline
from autobookforge.core.epub_builder import normalize_style, style_choices
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class ChronographLayoutTest(unittest.TestCase):
    def test_native_ordered_biography_keeps_literal_dates_and_prose_under_axis_style(self):
        self.assertEqual(normalize_style('年谱'),'chronograph')
        self.assertIn({'id':'chronograph','label':'年谱（候选）','file':'chronograph.css'},style_choices())
        guide=Path('docs/CHRONOGRAPH-LAYOUT-CANDIDATE.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        def sample(kind):
            return guide.split(fence+kind+'\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as temp:
            d=Path(temp)
            manuscript=d/'record.txt'
            manuscript.write_text(sample('text'),encoding='utf-8')
            manifest=d/'timeline.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            timeline=load_authored_timeline(manifest)
            pipe=AutoBookPipeline(cache_dir=str(d/'cache'))
            def run(style):
                return pipe.run(str(manuscript),PipelineOptions(output_dir=str(d/style),style=style,
                    authored_timeline=timeline,cover=False,correct_level=0,font_embed='none',use_cache=False))
            chronology,base=run('年谱'),run('literary')
            for result in (chronology,base):
                self.assertTrue(result.success,result.message)
                self.assertTrue(result.epub_check['ok'])
                self.assert_timeline_delivery(result.output_files['epub'])
            with ZipFile(chronology.output_files['epub']) as pro, ZipFile(base.output_files['epub']) as ordinary:
                self.assertEqual(pro.namelist(),ordinary.namelist())
                for name in ('EPUB/chap_0000.xhtml','EPUB/chap_0001.xhtml','EPUB/nav.xhtml'):
                    self.assertEqual(pro.read(name),ordinary.read(name))
                doc=ET.fromstring(pro.read('EPUB/chap_0000.xhtml'))
                head=doc.find('{*}head')
                for link in head.findall("{*}link[@rel='stylesheet']"):
                    head.remove(link)
                before,section,after=list(doc.find(".//*[@class='chapter-body']"))
                self.assertEqual(before.text,'传记作者先交代主人公怎样保存这些记录。')
                self.assertEqual(after.text,'其后的事件没有留档，这里不据此补写。')
                h2=section.find('{*}h2')
                self.assertEqual(h2.text,timeline.title)
                self.assertEqual(h2.get('id'),section.get('aria-labelledby'))
                events=section.find('{*}ol')
                self.assertEqual([el.tag.rsplit('}',1)[-1] for el in events],['li']*len(timeline.events))
                self.assertEqual([(el.findtext('.//{*}span'),el.findtext('.//{*}p')) for el in events],
                                 [(item.date_label,item.event) for item in timeline.events])
                self.assertIsNone(section.find('.//{*}time'))
                css=pro.read('EPUB/style/main.css')
                for marker in (b'max-width: 35em',b'@media screen and (min-width: 49em)',
                               b'.abf-timeline > ol::before',b'inline-size: calc(50% - 1.35em)',
                               b'li:nth-child(even)',b'.abf-timeline .abf-timeline-pair { display: block;'):
                    self.assertTrue(marker in css,marker)
                self.assertNotIn(b'.abf-timeline > ol::before',ordinary.read('EPUB/style/main.css'))
                later=ET.fromstring(pro.read('EPUB/chap_0001.xhtml'))
                self.assertIsNone(later.find(".//*[@class='abf-timeline']"))

    def assert_timeline_delivery(self, path):
        links = inspect_links(path)
        self.assertTrue(links["ok"], links)
        self.assertGreaterEqual(links["checked"], 2)
        self.assertEqual(links["skipped"], 0)
        with ZipFile(path) as archive:
            def xml(member):
                return ET.fromstring(archive.read(member))

            container = xml("META-INF/container.xml")
            rootfile = container.find(f"{OCF}rootfiles/{OCF}rootfile")
            opf_path = rootfile.get("full-path")
            package = xml(opf_path)
            manifest = package.findall(f"{OPF}manifest/{OPF}item")
            items = {item.get("id"): item for item in manifest}
            spine = [items[item.get("idref")] for item in package.findall(f"{OPF}spine/{OPF}itemref")]
            spine_paths = [local_path(opf_path, item.get("href", "")) for item in spine]
            chapters = ["EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml"]
            self.assertEqual([p for p in spine_paths if Path(p).name.startswith("chap_")], chapters)

            sheets = [local_path(opf_path, item.get("href", "")) for item in manifest
                      if item.get("media-type") == "text/css"]
            axis_sheet = "EPUB/style/main.css"
            self.assertEqual(sheets.count(axis_sheet), 1)
            docs = [xml(p) for p in chapters]
            for chapter, doc in zip(chapters, docs):
                targets = [local_path(chapter, link.get("href", "")) for link in doc.findall(f"{HTML}head/{HTML}link")
                           if "stylesheet" in link.get("rel", "").split()]
                self.assertEqual(targets.count(axis_sheet), 1)

            nav_item, = [item for item in manifest if "nav" in item.get("properties", "").split()]
            nav_path = local_path(opf_path, nav_item.get("href", ""))
            nav_doc = xml(nav_path)
            toc, = [el for el in nav_doc.iter(HTML + "nav")
                    if el.get("{http://www.idpf.org/2007/ops}type") == "toc"]
            anchors = list(toc.iter(HTML + "a"))
            self.assertEqual([local_path(nav_path, a.get("href", "").partition("#")[0]) for a in anchors], chapters)
            for anchor, doc in zip(anchors, docs):
                heading = doc.find(f".//{HTML}h1")
                self.assertIsNotNone(heading)
                _, sep, fragment = anchor.get("href", "").partition("#")
                if sep:
                    self.assertTrue(fragment)
                    self.assertEqual(heading.get("id"), fragment)
                self.assertEqual("".join(anchor.itertext()).strip(), "".join(heading.itertext()).strip())
            timelines = [member for member, item in zip(spine_paths, spine)
                         if item.get("media-type") == "application/xhtml+xml"
                         and xml(member).find(".//*[@class='abf-timeline']") is not None]
            self.assertEqual(timelines, chapters[:1])
