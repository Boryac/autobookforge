import unittest
from types import SimpleNamespace
from unittest.mock import patch

from autobookforge.llm import client
from autobookforge.llm.tasks import proofread


class ProofreadFailureWindowTest(unittest.TestCase):
    def run_with(self, results, concurrency):
        submitted, cancelled = [], []

        class Executor:
            def __init__(self, max_workers):
                self.workers = max_workers

            def __enter__(self):
                return self

            def __exit__(self, *_):
                pass

            def submit(self, fn, group):
                submitted.append(group[0].gid)

                class Future:
                    def result(self):
                        return fn(group)

                    def cancel(self):
                        cancelled.append(group[0].gid)

                return Future()

        class Client:
            available = True
            settings = SimpleNamespace(concurrency=concurrency, task_on=lambda _: True, max_tokens=2000)
            iter_parallel = client.LLMClient.iter_parallel

            def chat_json(self, *_args, **_kwargs):
                return next(results)

        chapters = [SimpleNamespace(content="fixture") for _ in range(20)]
        chunk = SimpleNamespace(text="fixture", start=0, end=7)
        with patch.object(proofread, "iter_chunks", return_value=[chunk]), patch.object(client, "ThreadPoolExecutor", Executor):
            report, _ = proofread.proofread_chapters(Client(), chapters, tier=SimpleNamespace(batch_size=1), min_chars=1)
        return submitted, cancelled, report

    def test_consecutive_failures_cancel_remaining_window_before_refill(self):
        sent, cancelled, report = self.run_with(iter([{"__error__": "synthetic failure"}] * 20), 2)
        self.assertEqual(sent, list(range(6)))
        self.assertEqual(cancelled, [3, 4, 5])
        self.assertEqual((report.items_sent, report.calls, report.data["baseline_chars"]), (3, 0, 21))

    def test_success_resets_streak_across_window(self):
        error = {"__error__": "synthetic failure"}
        sent, cancelled, report = self.run_with(iter([error, error, {}, error, error, error] + [{}] * 14), 2)
        self.assertEqual(sent, list(range(9)))
        self.assertEqual(cancelled, [6, 7, 8])
        self.assertEqual((report.items_sent, report.calls), (6, 1))
