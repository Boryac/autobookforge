from dataclasses import replace
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.authored_glossary import (
    AuthoredGlossary, GlossaryEntry, GlossaryReference, load_authored_glossary,
)
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class AuthoredGlossaryEpubTest(unittest.TestCase):
    def test_actual_two_chapters_share_final_nav_entry_and_exact_return_positions(self):
        guide = Path('docs/AUTHORED-GLOSSARY.md').read_text(encoding='utf-8')
        fence = chr(96) * 3
        def sample(k):
            return guide.split(fence + k + '\n',1)[1].split('\n'+fence,1)[0]
        with TemporaryDirectory() as scratch:
            tmp = Path(scratch)
            source = tmp / 'book.txt'
            source.write_text(sample('text'),encoding='utf-8')
            manifest = tmp / 'terms.json'
            manifest.write_text(sample('json'),encoding='utf-8')
            glossary = load_authored_glossary(manifest)
            entry = glossary.entries[0]
            pipe = AutoBookPipeline(cache_dir=str(tmp/'cache'))
            def run(selection, **kw):
                return pipe.run(str(source),PipelineOptions(output_dir=str(tmp/'out'),cover=False,llm=False,
                   correct_level=0,font_embed='none',use_cache=False,authored_glossary=selection,**kw))
            result=run(glossary)
            self.assertTrue(result.success,result.message)
            artifact=Path(result.output_files['epub'])
            initial=artifact.read_bytes()
            self.assertTrue(result.epub_check['ok'])
            with ZipFile(artifact) as z:
                definition=ET.fromstring(z.read('EPUB/abf-glossary.xhtml'))
                self.assertEqual(definition.find('.//{*}dl/{*}dt').text,entry.term)
                self.assertEqual(definition.find('.//{*}dd/{*}p').text,entry.definition)
                back=definition.findall('.//{*}dd//{*}a')
                for i, reference in enumerate(entry.references):
                    chapter=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    body=chapter.find(".//{*}div[@class='chapter-body']")
                    selected=next(p for p in body if ''.join(p.itertext())==reference.paragraph)
                    href=selected.find('{*}a')
                    self.assertEqual(href.text,entry.term)
                    self.assertEqual(href.get('href'),'abf-glossary.xhtml#abf-glossary-term-1')
                    self.assertEqual(back[i].get('href'),f"chap_{i:04d}.xhtml#{href.get('id')}")
                    if i==0:
                        self.assertTrue(any(entry.term in ''.join(p.itertext()) and p.find('{*}a') is None for p in body))
                nav=ET.fromstring(z.read('EPUB/nav.xhtml'))
                self.assertEqual(nav.findall('.//{*}a')[-1].get('href'),'abf-glossary.xhtml')
                opf=ET.fromstring(z.read('EPUB/content.opf'))
                self.assertEqual(opf.findall('.//{*}spine/{*}itemref')[-1].get('idref'),'abf_glossary')
            for late in (replace(entry.references[-1],paragraph='changed'), entry.references[0]):
                fail=run(replace(glossary,entries=(replace(entry,references=(entry.references[0],late)),)))
                self.assertFalse(fail.success)
                self.assertEqual(artifact.read_bytes(),initial)
            self.assertFalse(run(glossary,vertical=True).success)
            self.assertFalse(run(glossary,page_ornament='segment').success)
            self.assertEqual(artifact.read_bytes(),initial)
            source.write_text(sample('text').replace(entry.references[-1].paragraph,'Different.'),encoding='utf-8')
            self.assertFalse(run(glossary).success)
            self.assertEqual(artifact.read_bytes(),initial)
            manifest.write_text('{"entries":[],"entries":[]}',encoding='utf-8')
            with self.assertRaisesRegex(ValueError,'Duplicate'):
                load_authored_glossary(manifest)

            book=BookSplit('Fixture',[Chapter(i,f'Chapter {i+1}',ref.paragraph) for i,ref in enumerate(entry.references)])
            withheld=tmp/'missing'/'new.epub'
            with self.assertRaisesRegex(ValueError,'conflicts'):
                build_epub(book,str(withheld),authored_glossary=glossary,
                           font_plan=SimpleNamespace(files=[('abf-glossary.xhtml',b'not a font')],licenses=[]))
            self.assertFalse(withheld.parent.exists())


    def test_glossary_matches_complete_ascii_terms_but_keeps_cjk_and_punctuation(self):
        def inputs(term, paragraph):
            book = BookSplit("Fixture", [Chapter(0, "Chapter", paragraph)])
            glossary = AuthoredGlossary((
                GlossaryEntry(term, "Author's definition.", (GlossaryReference(0, paragraph),)),
            ))
            return book, glossary

        with TemporaryDirectory() as scratch:
            tmp = Path(scratch)
            for i, paragraph in enumerate(("A Windmill turns.", "Keep _Wind.", "Use Wind_force.")):
                with self.subTest(paragraph=paragraph):
                    book, glossary = inputs("Wind", paragraph)
                    out = tmp / f"held-{i}.epub"
                    with self.assertRaisesRegex(ValueError, "complete ASCII term"):
                        build_epub(book, str(out), authored_glossary=glossary)
                    self.assertFalse(out.exists())

            for i, (term, paragraph) in enumerate((
                ("Wind", "Wind, not a guess."),
                ("Wind force", "The Wind force is measured."),
                ("纸桥", "跨过纸桥去看灯。"),
            )):
                with self.subTest(paragraph=paragraph):
                    book, glossary = inputs(term, paragraph)
                    out = tmp / f"accepted-{i}.epub"
                    build_epub(book, str(out), authored_glossary=glossary)
                    with ZipFile(out) as archive:
                        chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                        index = ET.fromstring(archive.read("EPUB/abf-glossary.xhtml"))
                    link = chapter.find(".//{*}a[@class='abf-glossary-ref']")
                    self.assertEqual(link.text, term)
                    self.assertEqual(link.get("href"), "abf-glossary.xhtml#abf-glossary-term-1")
                    self.assertEqual(index.find(".//{*}dd//{*}a").get("href"),
                                     "chap_0000.xhtml#" + link.get("id"))
                    self.assertTrue(any("".join(p.itertext()) == paragraph
                                        for p in chapter.findall(".//{*}p")))
