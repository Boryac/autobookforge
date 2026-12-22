from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import check_epub_structure
from autobookforge.core.fixed_layout_edition import build_fixed_layout_edition
from test_inline_epub_figure import png


class FixedLayoutEditionTest(unittest.TestCase):
    def test_authored_geometry_live_caption_and_fixed_spine_in_actual_epub(self):
        guide=Path('docs/FIXED-LAYOUT-EDITION.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        data=json.loads(guide.split(fence+'json\n',1)[1].split('\n'+fence,1)[0])
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            images=[png((900,420)),png((600,600))]
            for page,blob in zip(data['pages'],images,strict=True):
                (d/page['png']).write_bytes(blob)
                page['sha256']=sha256(blob).hexdigest()
            data['pages'][0]['caption']+=' <甲> & 乙'
            manifest=d/'pages.json'
            def select(payload):
                manifest.write_text(json.dumps(payload),encoding='utf-8')
                return manifest
            artifact=build_fixed_layout_edition(select(data),d/'fixed.epub')
            self.assertTrue(check_epub_structure(str(artifact))['ok'])
            exact=artifact.read_bytes()
            with ZipFile(artifact) as z:
                opf=ET.fromstring(z.read('EPUB/content.opf'))
                metadata={m.get('property'):m.text for m in opf.findall('.//{*}metadata/{*}meta')}
                self.assertEqual(metadata['rendition:layout'],'pre-paginated')
                self.assertEqual(metadata['rendition:spread'],'none')
                self.assertEqual([item.get('idref') for item in opf.findall('.//{*}spine/{*}itemref')],
                                 ['fixed-page-001','fixed-page-002'])
                nav=ET.fromstring(z.read('EPUB/nav.xhtml'))
                self.assertEqual([(a.get('href'),a.text) for a in nav.findall('.//{*}a')],
                                  [('chap_0000.xhtml','潮线'),('chap_0001.xhtml','归岸')])
                css=z.read('EPUB/fixed-layout.css').decode()
                self.assertIn('object-fit: contain',css)
                self.assertNotIn('object-fit: cover',css)
                self.assertNotIn('.abf-fixed-reading-zone',css)
                for i,p in enumerate(data['pages']):
                    n=f'{i+1:03d}'
                    path=f'images/fixed-page-{n}.png'
                    self.assertEqual(z.read('EPUB/'+path),images[i])
                    chapter=ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    self.assertEqual(chapter.find(".//{*}meta[@name='viewport']").get('content'),
                                     f"width={p['width']},height={p['height']}")
                    fig=chapter.find('.//{*}figure')
                    self.assertEqual([c.tag.split('}')[-1] for c in fig],['img','figcaption'])
                    self.assertEqual((fig[0].get('src'),fig[0].get('alt'),fig[0].get('width')),(path,p['alt'],'216'))
                    self.assertEqual(fig[1].text,p['caption'])
                    self.assertIn(f".abf-fixed-page-{n} {{width:{p['width']}px;height:{p['height']}px;}}",css)
            with self.assertRaises(FileExistsError):
                build_fixed_layout_edition(select(data),artifact)
            self.assertEqual(artifact.read_bytes(),exact)
            for key,value in [('sha256','0'*64),('caption','甲'*300),
                              ('caption_box',dict(x=24,y=90,width=592,height=100)),
                              ('image_box',dict(x=500,y=20,width=300,height=300))]:
                bad=deepcopy(data)
                bad['pages'][0][key]=value
                missing=d/'must-not-exist.epub'
                with self.assertRaises(ValueError):
                    build_fixed_layout_edition(select(bad),missing)
                self.assertFalse(missing.exists())
            manifest.write_text('{"pages":[],"pages":[]}',encoding='utf-8')
            with self.assertRaisesRegex(ValueError,'Duplicate'):
                build_fixed_layout_edition(manifest,d/'duplicate.epub')


    def test_optional_child_then_parent_zones_live_and_legacy_page_unchanged(self):
        guide=Path('docs/FIXED-LAYOUT-EDITION.md').read_text(encoding='utf-8')
        fence=chr(96)*3
        first,second=guide.split(fence+'json\n')[1:]
        data=json.loads(first.split('\n'+fence,1)[0])
        data['pages'][0].update(json.loads(second.split('\n'+fence,1)[0]))
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            for page,blob in zip(data['pages'],[png((900,420)),png((600,600))],strict=True):
                (d/page['png']).write_bytes(blob)
                page['sha256']=sha256(blob).hexdigest()
            manifest=d/'pages.json'
            def save(payload):
                manifest.write_text(json.dumps(payload),encoding='utf-8')
                return manifest
            result=build_fixed_layout_edition(save(data),d/'zones.epub')
            self.assertTrue(check_epub_structure(str(result))['ok'])
            frozen=result.read_bytes()
            with ZipFile(result) as z:
                first=ET.fromstring(z.read('EPUB/chap_0000.xhtml'))
                second=ET.fromstring(z.read('EPUB/chap_0001.xhtml'))
                css=z.read('EPUB/fixed-layout.css').decode()
            page=first.find('.//{*}main')
            self.assertEqual([x.tag.split('}')[-1] for x in page],['figure','section','section'])
            self.assertEqual([x.tag.split('}')[-1] for x in page[0]],['img','figcaption'])
            for i,role,title in ((1,'child','一起读'),(2,'parent','给家长')):
                payload=data['pages'][0]['reading_zones'][role]
                zone=page[i]
                self.assertEqual(zone.find('{*}h2').text,title)
                self.assertEqual(zone.get('aria-labelledby'),zone.find('{*}h2').get('id'))
                self.assertEqual(zone.find('{*}p').text,payload['text'])
                self.assertIn('.abf-fixed-page-001 .abf-fixed-zone-'+role,css)
            self.assertIsNone(second.find('.//{*}section'))
            for edit in ('overlap','outside','overlong','reversed','missing-parent'):
                bad=deepcopy(data)
                zones=bad['pages'][0]['reading_zones']
                if edit=='overlap':
                    zones['parent']['box']['x']=300
                elif edit=='outside':
                    zones['parent']['box']['x']=500
                elif edit=='overlong':
                    zones['child']['text']='甲'*300
                elif edit=='reversed':
                    zones['child']['box'],zones['parent']['box']=zones['parent']['box'],zones['child']['box']
                else:
                    del zones['parent']
                target=d/(edit+'.epub')
                with self.assertRaises(ValueError):
                    build_fixed_layout_edition(save(bad),target)
                self.assertFalse(target.exists())
            self.assertEqual(result.read_bytes(),frozen)

    def test_exact_authored_child_ruby_preserves_native_order_and_bounds(self):
        guide=Path("docs/FIXED-LAYOUT-EDITION.md").read_text(encoding="utf8")
        fence=chr(96)*3
        first,second=guide.split(fence+"json\n")[1:3]
        data=json.loads(first.split("\n"+fence,1)[0])
        data["pages"][0].update(json.loads(second.split("\n"+fence,1)[0]))
        child=data["pages"][0]["reading_zones"]["child"]
        child["text"]="潮水到来，石阶露出。"
        child["ruby"]=[{"start":0,"base":"潮","reading":"cháo"},{"start":1,"base":"水","reading":"shuǐ"}]
        with TemporaryDirectory() as scratch:
            d=Path(scratch)
            for page,blob in zip(data["pages"],[png((900,420)),png((600,600))],strict=True):
                (d/page["png"]).write_bytes(blob)
                page["sha256"]=sha256(blob).hexdigest()
            manifest=d/"pages.json"
            def save(payload):
                manifest.write_text(json.dumps(payload,ensure_ascii=False),encoding="utf8")
                return manifest
            artifact=build_fixed_layout_edition(save(data),d/"ruby.epub")
            self.assertTrue(check_epub_structure(str(artifact))["ok"])
            with ZipFile(artifact) as z:
                page=ET.fromstring(z.read("EPUB/chap_0000.xhtml"))
                paragraph=page.find(".//{*}section[@class='abf-fixed-reading-zone abf-fixed-zone-child abf-fixed-with-ruby']/{*}p")
                rubies=paragraph.findall("{*}ruby")
                self.assertEqual([r.text for r in rubies],["潮","水"])
                self.assertEqual([r.findtext("{*}rt") for r in rubies],["cháo","shuǐ"])
                self.assertEqual(rubies[1].tail,"到来，石阶露出。")
                self.assertIsNone(page.find(".//{*}section[@class='abf-fixed-reading-zone abf-fixed-zone-parent']/{*}p/{*}ruby"))
                styles=z.read("EPUB/fixed-layout.css")
                self.assertIn(b".abf-fixed-with-ruby",styles)
                self.assertIn(b".abf-fixed-zone-child { font-size: 20px;",styles)
                self.assertIn(b"ruby-align: center",styles)
                self.assertIn(b"background: #f2f4ef",styles)
            for case in ("wrong-base","overlap","small-box","parent","long-reading"):
                invalid=deepcopy(data);zones=invalid["pages"][0]["reading_zones"]
                if case=="wrong-base": zones["child"]["ruby"][0]["base"]="风"
                elif case=="overlap": zones["child"]["ruby"].append({"start":0,"base":"潮水","reading":"cháo shuǐ"})
                elif case=="small-box": zones["child"]["box"]["height"]=72
                elif case=="parent": zones["parent"]["ruby"]=[{"start":0,"base":"先","reading":"xiān"}]
                else: zones["child"]["ruby"][0]["reading"]="a"*41
                with self.assertRaises(ValueError):
                    build_fixed_layout_edition(save(invalid),d/(case+".epub"))
                self.assertFalse((d/(case+".epub")).exists())
