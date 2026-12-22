from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import tracemalloc
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from archive_epub_delivery import create_archive, inspect_archive, restore_archive, _read_bundle
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class OfflineArchiveTest(TestCase):
    def test_small_actual_snapshot_reads_verified_size_not_ceiling(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, snapshot = root / 'book.epub', root / 'snapshot.zip'
            build_epub(BookSplit('Archive', [Chapter(0, 'First', 'Short text.')]), str(source))
            create_archive(source, snapshot, sha256(source.read_bytes()).hexdigest())
            expected = snapshot.read_bytes()
            self.assertLess(len(expected), 128 * 1024)
            tracemalloc.start()
            try:
                actual = _read_bundle(snapshot)
                _, peak = tracemalloc.get_traced_memory()
            finally:
                tracemalloc.stop()
            self.assertEqual(actual, expected)
            self.assertLess(peak, 2 * 1024 * 1024, f'peak allocation: {peak}')
            self.assertEqual(inspect_archive(snapshot)[1], source.read_bytes())

    def test_exact_roundtrip_no_overwrite_and_direct_cli_compare(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/'book.epub'
            current=root/'current.epub'
            snapshot=root/'snapshot.zip'
            restored=root/'restored.epub'
            book=BookSplit('Private source',[Chapter(0,'Opening','First exact body.')])
            build_epub(book,str(source))
            build_epub(BookSplit('New book',[Chapter(0,'Opening','Different body.')]),str(current))
            payload=source.read_bytes()
            digest=sha256(payload).hexdigest()
            receipt=create_archive(source,snapshot,digest)
            self.assertEqual(inspect_archive(snapshot),(receipt,payload))
            self.assertNotIn('Private',str(receipt))
            original_archive=snapshot.read_bytes()
            with self.assertRaises(FileExistsError):
                create_archive(source,snapshot,digest)
            self.assertEqual(snapshot.read_bytes(),original_archive)
            with self.assertRaises(ValueError):
                restore_archive(snapshot,restored,'0'*64)
            self.assertFalse(restored.exists())
            restore_archive(snapshot,restored,digest)
            with self.assertRaises(FileExistsError):
                restore_archive(snapshot,restored,digest)
            self.assertEqual(restored.read_bytes(),payload)
            self.assertEqual(source.read_bytes(),payload)
            cli_env={k:v for k,v in os.environ.items() if k not in {'PYTHONPATH','PYTHONHOME'}}
            tool=Path(__file__).with_name('archive_epub_delivery.py').resolve()
            result=subprocess.run([sys.executable,'-X','utf8','-B',str(tool),'inspect',str(snapshot),
                                   '--current',str(current),'--current-sha256',sha256(current.read_bytes()).hexdigest()],
                                  cwd=root,env=cli_env,capture_output=True,check=False)
            self.assertEqual(result.returncode,0,result.stderr)
            self.assertFalse(json.loads(result.stdout)['current_matches'])
            self.assertEqual(len(list(root.iterdir())),4)

    def test_bad_receipt_and_unexpected_members_never_restore(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            source=root/'book.epub'
            build_epub(BookSplit('Evidence',[Chapter(0,'Chapter','Synthetic paragraph.')]),str(source))
            digest=sha256(source.read_bytes()).hexdigest()
            good=root/'good.zip'
            create_archive(source,good,digest)
            for i,member in enumerate(('receipt.json','../outside.epub')):
                broken=root/('broken-'+str(i)+'.zip')
                with ZipFile(good) as original,ZipFile(broken,'w') as output:
                    for name in original.namelist():
                        content=original.read(name)
                        if name==member:
                            content=content.replace(digest.encode(),b'0'*64)
                        if member.startswith('../') and name=='receipt.json':
                            name=member
                        output.writestr(name,content)
                target=root/'never-restored.epub'
                with self.assertRaises(ValueError):
                    restore_archive(broken,target,digest)
                self.assertFalse(target.exists())
