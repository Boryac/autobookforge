from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import os
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from PIL import Image

from prepare_public_sample_epub import create_sample, preview
from autobookforge.api.artifact_spine import inspect_epub_spine, read_epub_package_metadata
from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class PublicSampleTest(TestCase):
    def test_explicit_editorial_trial_marker_is_live_and_acceptance_bound(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/"private.epub"; selection=root/"select.json"; public=root/"public.json"; output=root/"sample.epub"
            build_epub(BookSplit("Internal",[Chapter(0,"Opening","Selected public original.\nInternal adjacent paragraph."),Chapter(1,"Internal chapter","Hidden source prose.")]),str(source),author="Internal author")
            raw=source.read_bytes(); pin=sha256(raw).hexdigest()
            order=inspect_epub_spine(raw,pin)["spine"]
            ordinal=next(r["ordinal"] for r in order if r["title"]=="Opening")
            selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1","chapters":[{"ordinal":ordinal,"title":"Opening","paragraphs":["Selected public original."]}]}),encoding="utf8")
            info={"schema":"autobookforge.epub-public-sample.v1","title":"Public sample","author":"Public author","language":"en-GB","notice":"Selected excerpt only."}
            public.write_text(json.dumps(info),encoding="utf8")
            plain=preview(source,selection,public,pin)
            info["presentation"]={"style":"editorial","sample_label":"Sample <only>"}
            public.write_text(json.dumps(info),encoding="utf8")
            plan=preview(source,selection,public,pin)
            self.assertNotEqual(plain["accept"],plan["accept"])
            with self.assertRaises(ValueError):
                create_sample(source,selection,public,pin,plain["accept"],output)
            self.assertFalse(output.exists())
            result=create_sample(source,selection,public,pin,plan["accept"],output)
            self.assertEqual(result["output_sha256"],sha256(output.read_bytes()).hexdigest())
            with ZipFile(output) as archive:
                files=archive.namelist()
                self.assertIn("EPUB/styles/sample.css",files)
                data=b"\n".join(archive.read(name) for name in files)
                self.assertNotIn(b"Internal",data)
                self.assertIn(b"Selected public original.",data)
                for name in ("EPUB/notice.xhtml","EPUB/sample-01.xhtml"):
                    doc=archive.read(name)
                    self.assertIn(b'class="abf-public-sample-label">Sample &lt;only&gt;<',doc)
                    self.assertIn(b'styles/sample.css',doc)
                self.assertNotIn(b"position:fixed",archive.read("EPUB/styles/sample.css"))
            self.assertEqual(raw,source.read_bytes())

    def test_real_standalone_public_metadata_exact_excerpts_and_one_approved_cta(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/'private.epub'
            selection=root/'selection.json'
            public=root/'public.json'
            output=root/'sample.epub'
            exact='Public <literal> paragraph.'
            image=BytesIO()
            Image.new("RGB",(24,24),(50,100,150)).save(image,format="PNG")
            png=image.getvalue()
            build_epub(BookSplit("Private source title",[
                Chapter(0,"Public opening",exact+"\nPrivate adjacent words."),
                Chapter(1,"Private chapter","Private omitted chapter prose."),
                Chapter(2,"Public closing","Second public paragraph."),
            ]),str(source), author="Private author", publisher="Private publisher",
              inline_figure=InlineFigureSpec(0,exact,png,sha256(png).hexdigest(),"Private alt","Private caption"))
            payload=source.read_bytes()
            digest=sha256(payload).hexdigest()
            order=inspect_epub_spine(payload,digest)["spine"]
            ordinals={r["title"]:r["ordinal"] for r in order}
            selection.write_text(json.dumps({"schema":"autobookforge.epub-public-excerpt-selection.v1","chapters":[
                {"ordinal":ordinals["Public opening"],"title":"Public opening","paragraphs":[exact]},
                {"ordinal":ordinals["Public closing"],"title":"Public closing","paragraphs":["Second public paragraph."]},
            ]}),encoding="utf-8")
            info={"schema":"autobookforge.epub-public-sample.v1","title":"Sample & title","author":"Public pseudonym",
                  "language":"en-GB","notice":"Only these passages are offered as a sample.",
                  "cta":{"label":"Read the release information","url":"https://example.org/read"}}
            public.write_text(json.dumps(info),encoding="utf-8")
            plan=preview(source,selection,public,digest)
            self.assertFalse(output.exists())
            env={k:v for k,v in os.environ.items() if k not in {"PYTHONPATH","PYTHONHOME"}}
            tool=Path(__file__).with_name("prepare_public_sample_epub.py").resolve()
            cli=subprocess.run([sys.executable,"-X","utf8","-B",str(tool),"preview",str(source),
                                str(selection),str(public),"--sha256",digest],cwd=root,env=env,capture_output=True)
            self.assertEqual(cli.returncode,0,cli.stderr)
            self.assertEqual(json.loads(cli.stdout),plan)
            altered=dict(info,notice="A different public notice.")
            public.write_text(json.dumps(altered),encoding="utf-8")
            with self.assertRaises(ValueError):
                create_sample(source,selection,public,digest,plan["accept"],output)
            self.assertFalse(output.exists())
            public.write_text(json.dumps(info),encoding="utf-8")
            result=create_sample(source,selection,public,digest,plan["accept"],output)
            sample=output.read_bytes()
            self.assertEqual(result["output_sha256"],sha256(sample).hexdigest())
            meta=read_epub_package_metadata(sample,result["output_sha256"])
            self.assertEqual(meta.find("{http://purl.org/dc/elements/1.1/}creator").text,"Public pseudonym")
            with ZipFile(output) as archive:
                data=b"\n".join(archive.read(name) for name in archive.namelist())
                self.assertFalse(any(name.endswith('.png') for name in archive.namelist()))
            for excluded in (b"Private",digest.encode(),b"Selection",b"Private alt"):
                self.assertNotIn(excluded,data)
            self.assertIn(b"Public &lt;literal&gt; paragraph.",data)
            self.assertIn(b"Second public paragraph.",data)
            self.assertEqual(data.count(b'https://example.org/read'),1)
            self.assertEqual(source.read_bytes(),payload)
            with self.assertRaises(FileExistsError):
                create_sample(source,selection,public,digest,plan["accept"],output)
            self.assertEqual(output.read_bytes(),sample)
            no_link=dict(info)
            del no_link["cta"]
            public.write_text(json.dumps(no_link),encoding="utf-8")
            no_link_plan=preview(source,selection,public,digest)
            another=root/'sample-no-link.epub'
            create_sample(source,selection,public,digest,no_link_plan["accept"],another)
            with ZipFile(another) as archive:
                self.assertFalse(any(b'https://example.org/read' in archive.read(name) for name in archive.namelist()))
            public.write_text(json.dumps(dict(info,cta={"label":"Description","url":"https://example.org/read?secret=token"})),encoding="utf-8")
            with self.assertRaises(ValueError):
                preview(source,selection,public,digest)
