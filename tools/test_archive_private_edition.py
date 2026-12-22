from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase, skipUnless
from unittest.mock import patch
import warnings
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile, ZipInfo

from archive_private_edition import create_snapshot, inspect_snapshot, restore_snapshot
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


def digest(data):
    return sha256(data).hexdigest()


def fixture(root):
    source, configuration, epub = root/"原稿.txt", root/"Bookfile.toml", root/"交付.epub"
    source.write_bytes("原稿保留 UTF-8、空行和行尾。\r\n\r\n".encode("utf-8"))
    configuration.write_bytes(b'[book]\r\ntitle = "Private proof"\r\n[assets]\r\ncover = "not-collected.png"\r\n')
    build_epub(BookSplit("Proof", [Chapter(0, "Chapter", "Original EPUB bytes.")]), str(epub))
    pins = dict(zip(("source_sha256", "configuration_sha256", "epub_sha256"),
                    (digest(p.read_bytes()) for p in (source, configuration, epub)), strict=True))
    return source, configuration, epub, pins


class PrivateEditionSnapshotTest(TestCase):
    def test_roundtrip_exact_fresh_only_with_real_epub_and_cli(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source, config, epub, pins = fixture(root)
            snapshot = root/"私有版本.zip"
            tool = Path(__file__).with_name("archive_private_edition.py").resolve()
            cmd = [sys.executable, "-X", "utf8", "-B", str(tool)]
            env = {k:v for k,v in os.environ.items() if k not in {"PYTHONPATH", "PYTHONHOME"}}
            switches = [arg for key,value in pins.items() for arg in ("--"+key.replace("_", "-"), value)]
            created = subprocess.run(cmd+["create", str(source), str(config), str(epub), str(snapshot), *switches],
                                     cwd=root, capture_output=True, env=env, check=False)
            self.assertEqual(created.returncode, 0, created.stderr)
            report = json.loads(created.stdout)
            saved = snapshot.read_bytes()
            self.assertEqual(report["archive_sha256"], digest(saved))
            self.assertFalse(report["source_export_lineage_verified"])
            self.assertFalse(report["publication_approved"])
            self.assertNotIn("Original EPUB", created.stdout.decode())
            self.assertNotIn("not-collected.png", created.stdout.decode())
            with ZipFile(snapshot) as archive:
                self.assertEqual(set(archive.namelist()), {"source.bin", "configuration.bin", "book.epub", "receipt.json"})
                self.assertTrue(all(member.compress_type == ZIP_STORED for member in archive.infolist()))
            self.assertEqual(inspect_snapshot(snapshot)["members"], report["members"])
            copies = {file.name:file.read_bytes() for file in (source, config, epub)}
            config.write_text("a changed live configuration", encoding="utf-8")
            with self.assertRaises(ValueError):
                create_snapshot(source, config, epub, root/"stale.zip", **pins)
            self.assertFalse((root/"stale.zip").exists())
            with self.assertRaises(ValueError):
                create_snapshot(source, config, epub, snapshot, **pins)
            with self.assertRaises(ValueError):
                restore_snapshot(snapshot, root/"wrong", archive_sha256="0"*64)
            self.assertFalse((root/"wrong").exists())
            restored = root/"恢复目录"
            run = subprocess.run(cmd+["restore", str(snapshot), str(restored), "--archive-sha256", digest(saved)],
                                 cwd=root, capture_output=True, env=env, check=False)
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertEqual({file.name:file.read_bytes() for file in restored.iterdir()}, copies)
            with self.assertRaises(FileExistsError):
                restore_snapshot(snapshot, restored, archive_sha256=digest(saved))
            self.assertFalse((restored/"not-collected.png").exists())
            self.assertEqual(snapshot.read_bytes(), saved)
            self.assertEqual(source.read_bytes(), copies[source.name])
            self.assertEqual(epub.read_bytes(), copies[epub.name])
            self.assertEqual(config.read_text(encoding="utf-8"), "a changed live configuration")
            self.assertFalse(any(p.name.startswith(".abf-") for p in root.iterdir()))

    def test_malformed_members_receipts_and_destination_never_extract(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source, config, epub, pins = fixture(root)
            good = root/"good.zip"
            created = create_snapshot(source, config, epub, good, **pins)
            with ZipFile(good) as bundle:
                originals = [(name, bundle.read(name)) for name in bundle.namelist()]
            receipt = json.loads(dict(originals)["receipt.json"])
            for case in ("traversal", "duplicate", "bad_name", "device_name", "wrong_hash", "symlink", "compressed"):
                bad = root/(case+".zip")
                with warnings.catch_warnings(), ZipFile(bad, "x") as writer:
                    warnings.simplefilter("ignore", UserWarning)
                    for name, raw in originals:
                        if name == "source.bin" and case == "traversal":
                            name = "../outside.txt"
                        if name == "source.bin" and case == "duplicate":
                            name = "configuration.bin"
                        if name == "source.bin" and case == "symlink":
                            name = ZipInfo("source.bin")
                            name.create_system = 3
                            name.external_attr = stat.S_IFLNK << 16
                        if name == "receipt.json" and case in {"bad_name", "device_name", "wrong_hash"}:
                            field = dict(receipt["members"]["source"])
                            if case == "bad_name":
                                field["name"] = "safe.txt:stream"
                            elif case == "device_name":
                                field["name"] = "COM¹.txt"
                            else:
                                field["sha256"] = "0"*64
                            raw = json.dumps(receipt | {"members": receipt["members"] | {"source": field}}).encode()
                        writer.writestr(name, raw, compress_type=ZIP_DEFLATED if case == "compressed" else ZIP_STORED)
                destination = root/("held-"+case)
                with self.subTest(case=case), self.assertRaises(ValueError):
                    restore_snapshot(bad, destination, archive_sha256=digest(bad.read_bytes()))
                self.assertFalse(destination.exists())
                self.assertFalse((root/"outside.txt").exists())
            existing = root/"existing"
            existing.mkdir()
            sentinel = existing/"keep.txt"
            sentinel.write_text("untouched", encoding="utf-8")
            with self.assertRaises(FileExistsError):
                restore_snapshot(good, existing, archive_sha256=created["archive_sha256"])
            self.assertEqual(sentinel.read_text(encoding="utf-8"), "untouched")
            self.assertFalse(any(p.name.startswith(".abf-") for p in root.iterdir()))

    @skipUnless(os.name == "nt", "Windows native no-clobber rename semantics")
    def test_preexisting_target_race_wins_without_replacing_files(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source, config, epub, pins = fixture(root)
            snapshot = root/"private.zip"
            created = create_snapshot(source, config, epub, snapshot, **pins)
            target = root/"racing"
            rename = os.rename

            def plant_after_staging(staged, destination):
                self.assertEqual(len(list(staged.iterdir())), 3)
                self.assertEqual(destination, target)
                destination.mkdir()
                (destination/"owner.txt").write_bytes(b"belongs to the directory winner")
                rename(staged, destination)

            with patch("archive_private_edition.os.rename", side_effect=plant_after_staging), self.assertRaises(OSError):
                restore_snapshot(snapshot, target, archive_sha256=created["archive_sha256"])
            self.assertEqual([(p.name, p.read_bytes()) for p in target.iterdir()],
                             [("owner.txt", b"belongs to the directory winner")])
            self.assertFalse(any(p.name.startswith(".abf-") for p in root.iterdir()))

    def test_bounded_role_and_explicit_destination_refuse_cleanly(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            source, config, epub, pins = fixture(root)
            safe = root/"safe.zip"
            created = create_snapshot(source, config, epub, safe, **pins)
            config.write_bytes(b"x" * (256 * 1024 + 1))
            pins["configuration_sha256"] = digest(config.read_bytes())
            with self.assertRaises(ValueError):
                create_snapshot(source, config, epub, root/"oversize.zip", **pins)
            self.assertFalse((root/"oversize.zip").exists())
            with self.assertRaises(ValueError):
                restore_snapshot(safe, root/"sub"/".."/"traversal", archive_sha256=created["archive_sha256"])
            self.assertFalse((root/"traversal").exists())
