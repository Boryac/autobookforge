import threading
import unittest
from unittest.mock import patch

from autobookforge.llm import client
from autobookforge.llm.settings import LLMSettings


class LLMParallelWindowTests(unittest.TestCase):
    def test_input_order_is_preserved_with_bounded_submissions(self):
        class RecordingExecutor:
            pending = peak = 0

            def __init__(self, max_workers):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *_):
                pass

            def submit(self, function, item):
                self.pending += 1
                type(self).peak = max(self.pending, self.peak)

                class Future:
                    def result(inner):
                        self.pending -= 1
                        return function(item)

                return Future()

            def map(self, function, items):
                futures = [self.submit(function, item) for item in items]
                return (future.result() for future in futures)

        llm = client.LLMClient(LLMSettings())
        with patch.object(client, "ThreadPoolExecutor", RecordingExecutor):
            result = llm.map_parallel(lambda n: n * 2, range(1000), workers=4)
        self.assertEqual(result, list(range(0, 2000, 2)))
        self.assertLessEqual(RecordingExecutor.peak, 8)

    def test_actual_workers_run_together_and_return_in_input_order(self):
        ready = threading.Barrier(2)

        def work(n):
            ready.wait(timeout=5)
            return -n

        llm = client.LLMClient(LLMSettings())
        self.assertEqual(llm.map_parallel(work, range(12), workers=2), [-n for n in range(12)])

    def test_first_ordered_failure_cancels_pending_without_refilling_window(self):
        submitted, cancelled = [], []

        class Future:
            def __init__(self, item):
                self.item = item

            def result(self):
                raise ValueError("first ordered failure")

            def cancel(self):
                cancelled.append(self.item)

        class Executor:
            def __init__(self, max_workers):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *_):
                pass

            def submit(self, function, item):
                submitted.append(item)
                return Future(item)

        llm = client.LLMClient(LLMSettings())
        with patch.object(client, "ThreadPoolExecutor", Executor):
            with self.assertRaisesRegex(ValueError, "first ordered failure"):
                llm.map_parallel(str, range(1000), workers=4)
        self.assertEqual(submitted, list(range(8)))
        self.assertEqual(cancelled, list(range(1, 8)))
