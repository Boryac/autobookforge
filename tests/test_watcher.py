from types import SimpleNamespace
from pathlib import Path
import tempfile
import unittest
from unittest.mock import MagicMock, patch

from autobookforge.pipeline import watcher


class WatcherDebounceTests(unittest.TestCase):
    def test_long_running_watch_forgets_expired_paths(self):
        handler = watcher._TxtHandler(lambda _: None)
        ticks = list(range(100, 5100))
        with (
            patch.object(watcher.time, "time", side_effect=ticks),
            patch.object(watcher.time, "monotonic", side_effect=ticks),
        ):
            for i in range(5000):
                handler.on_created(SimpleNamespace(src_path=f"chapter-{i}.txt", is_directory=False))

        self.assertEqual(len(handler._seen), 2)

    def test_same_time_burst_caps_recent_paths_and_keeps_the_newest(self):
        calls = []
        handler = watcher._TxtHandler(calls.append)
        with (
            patch.object(watcher.time, "time", return_value=100.0),
            patch.object(watcher.time, "monotonic", return_value=100.0),
        ):
            for i in range(5000):
                handler.on_created(SimpleNamespace(src_path=f"chapter-{i}.txt", is_directory=False))
            handler.on_modified(SimpleNamespace(src_path="chapter-4999.txt", is_directory=False))

        self.assertEqual(len(handler._seen), 4096)
        self.assertEqual(len(calls), 5000)
        self.assertNotIn("chapter-0.txt", handler._seen)

    def test_debounce_uses_monotonic_time_and_accepts_at_expiry(self):
        calls = []
        handler = watcher._TxtHandler(calls.append)
        event = SimpleNamespace(src_path="chapter.txt", is_directory=False)
        with (
            patch.object(watcher.time, "time", side_effect=[100.0, 200.0, 201.5]),
            patch.object(watcher.time, "monotonic", side_effect=[0.0, 1.0, 1.5]),
        ):
            handler.on_created(event)
            self.assertEqual(calls, ["chapter.txt"])
            handler.on_modified(event)
            self.assertEqual(calls, ["chapter.txt"])
            handler.on_modified(event)

        self.assertEqual(calls, ["chapter.txt", "chapter.txt"])

    def test_real_edit_inside_debounce_is_delivered_but_duplicate_is_not(self):
        with tempfile.TemporaryDirectory() as scratch, patch.object(watcher.time, "monotonic", return_value=0):
            path = Path(scratch) / "book.txt"
            path.write_bytes(b"first")
            processed = []
            handler = watcher._TxtHandler(lambda name: processed.append(Path(name).read_bytes()))
            event = SimpleNamespace(src_path=str(path), is_directory=False)
            handler.on_created(event)
            handler.on_modified(event)
            path.write_bytes(b"second edited version")
            handler.on_modified(event)
            handler.on_modified(event)
        self.assertEqual(processed, [b"first", b"second edited version"])

    def test_failed_callbacks_can_retry_on_next_event_without_timers(self):
        event = SimpleNamespace(src_path="book.txt", is_directory=False)
        with patch.object(watcher.time, "monotonic", return_value=0), patch("builtins.print"), \
             patch.object(watcher.os, "stat", side_effect=FileNotFoundError):
            attempts = []

            def process(path):
                attempts.append(path)
                if len(attempts) == 1:
                    raise ValueError("failure")
                return len(attempts) != 2

            handler = watcher._TxtHandler(process)
            for _ in range(4):
                handler.on_modified(event)
        self.assertEqual(attempts, ["book.txt"] * 3)


class WatcherStartupScanTests(unittest.TestCase):
    def test_only_txt_candidates_get_file_probes_and_keep_sorted_callback_order(self):
        names = [f"output-{i}.epub" for i in range(1000)] + ["z.TXT", "fake.txt", "a.txt"]
        directory = "unused"
        a, fake, z = [watcher.os.path.join(directory, name) for name in ("a.txt", "fake.txt", "z.TXT")]
        scan = MagicMock()
        scan.__enter__.return_value = (SimpleNamespace(name=name) for name in names)
        calls = []
        with patch.object(watcher.os, "listdir", return_value=names), \
             patch.object(watcher.os, "scandir", return_value=scan), \
             patch.object(watcher.os.path, "isfile", side_effect=lambda path: path != fake) as probe:
            self.assertEqual(watcher.process_existing(directory, calls.append), 2)
        self.assertEqual(calls, [a, z])
        self.assertEqual(probe.call_count, 3)
        self.assertEqual([call.args[0] for call in probe.call_args_list], [a, fake, z])


if __name__ == "__main__":
    unittest.main()
