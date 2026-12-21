from types import SimpleNamespace
import unittest
from unittest.mock import patch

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


if __name__ == "__main__":
    unittest.main()
