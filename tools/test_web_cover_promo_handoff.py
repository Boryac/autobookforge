from base64 import b64encode
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase

from PIL import Image


CLI = Path(__file__).with_name("prepare_cover_promos.py")


class PromoWebHandoffTest(TestCase):
    def test_exact_web_style_command_reuses_renderer_and_preserves_authored_scope(self):
        scope = '试读样图 "草稿" ／ & 留在本机'
        with TemporaryDirectory() as scratch:
            directory = Path(scratch)
            original = directory / "cover.png"
            with Image.new("RGB", (120,180), (27,88,109)) as image:
                image.save(original)
            source = original.read_bytes()
            pin = sha256(source).hexdigest()
            prepared = subprocess.run([sys.executable,"-X","utf8","-B",str(CLI),"--sha256",pin,
                "--use-utf8-base64",b64encode(scope.encode()).decode(),"--hero","--story","--",str(original),"preview"],
                capture_output=True,check=True,timeout=30)
            result=json.loads(prepared.stdout)
            destination=directory/"preview"
            self.assertEqual(result,json.loads((destination/"receipt.json").read_text("utf8")))
            self.assertEqual((result["recorded_intended_use"],result["source_sha256"]),(scope,pin))
            self.assertFalse(result["publication_approved"])
            self.assertEqual(len(result["outputs"]),4)
            story=result["outputs"][-1]
            self.assertEqual(story["verified_center_crops"][0]["rect_xywh"],[0,420,1080,1080])
            for row in result["outputs"]:
                file=destination/row["file"]
                self.assertEqual(sha256(file.read_bytes()).hexdigest(),row["sha256"])
                with Image.open(file) as art:
                    self.assertEqual(list(art.size),row["canvas_pixels"])
                    x,y,w,h=row["cover_rect_xywh"]
                    self.assertEqual((w,h),(120,180))
                    self.assertEqual(art.getpixel((x,y)),(27,88,109))
            self.assertEqual(original.read_bytes(),source)
            conflict=subprocess.run([sys.executable,"-X","utf8","-B",str(CLI),"--sha256",pin,
                "--use-utf8-base64",b64encode(b"\xff").decode(),"--",str(original),"invalid"],
                capture_output=True,check=False,timeout=20)
            self.assertNotEqual(conflict.returncode,0)
            self.assertFalse((directory/"invalid").exists())

    def test_link_reaches_static_page_and_script_over_loopback(self):
        from functools import partial
        from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
        import re
        from threading import Thread
        from urllib.request import urlopen
        from urllib.parse import urljoin

        project=CLI.resolve().parents[1]
        index=(project/"web/index.html").read_text("utf8")
        href=re.search(r'href="(/web/cover-promo[.]html)"',index)
        self.assertIsNotNone(href)
        self.assertIn('src="../assets/app-icon.png"',index)

        class QuietHandler(SimpleHTTPRequestHandler):
            def log_message(self,*_):
                pass

        with ThreadingHTTPServer(("127.0.0.1",0),partial(QuietHandler,directory=str(project))) as server:
            worker=Thread(target=server.serve_forever,daemon=True)
            worker.start()
            try:
                page_url=f"http://127.0.0.1:{server.server_port}"+href.group(1)
                with urlopen(page_url,timeout=5) as response:
                    page=response.read(32*1024).decode("utf8")
                    self.assertEqual(response.headers.get_content_type(),"text/html")
                script=re.search(r'<script defer src="([^"]+)"></script>',page)
                self.assertIsNotNone(script)
                with urlopen(urljoin(page_url,script.group(1)),timeout=5) as response:
                    self.assertEqual(response.read(32*1024),(project/"web/cover-promo.js").read_bytes())
            finally:
                server.shutdown()
                worker.join(timeout=5)
