"""Synthetic policy tests; no OS jobs, subprocesses or file-system measurements."""
from pathlib import Path
import sys
import unittest

if str(Path(__file__).resolve().parent) not in sys.path:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import local_rust_watch_policy as watch


BASE = watch.Sample(12 * watch.GIB, 0, 3)


class FakeJob:
    def __init__(self, *statuses, stop_confirmed=True):
        self.statuses = iter(statuses)
        self.stop_confirmed = stop_confirmed
        self.actions = []
        self.time = 0.0

    def poll(self):
        self.actions.append("poll")
        return next(self.statuses, None)

    def wait(self, seconds):
        self.actions.append(("wait", seconds))
        self.time += seconds

    def stop(self):
        self.actions.append("stop")
        return self.stop_confirmed


def samples(*values):
    stream = iter(values)

    def measure():
        v = next(stream)
        if isinstance(v, OSError):
            raise v
        return v

    return measure


class WatchPolicyTests(unittest.TestCase):
    def test_live_budget_violations_stop_only_owned_job_once_and_record_post(self):
        cases = [
            ("low_free", watch.Sample(9 * watch.GIB - 1, 0, 3)),
            ("logical_budget", watch.Sample(12 * watch.GIB, 7 * watch.GIB // 2, 3)),
            ("entry_limit", watch.Sample(12 * watch.GIB, 0, watch.MAX_ENTRIES + 1)),
            ("unreadable", OSError("scoped disk sample failed")),
        ]
        for reason, sample in cases:
            with self.subTest(reason=reason):
                owner = FakeJob()
                result = watch.supervise(owner, samples(sample, BASE), lambda: owner.time, timeout_seconds=3)
                self.assertEqual((result.reason, result.stop_attempted, result.stop_confirmed),
                                 (reason, True, True))
                self.assertEqual(result.post_sample, BASE)
                self.assertEqual(owner.actions, ["poll", "stop"])

    def test_clean_completion_takes_only_final_sample_and_preserves_child_code(self):
        for code in (0, 101):
            with self.subTest(code=code):
                owner = FakeJob(0 if code == 0 else 101)
                result = watch.supervise(owner, samples(BASE), lambda: owner.time, timeout_seconds=3)
                self.assertEqual(result.reason, "completed" if code == 0 else "child_failed")
                self.assertEqual((result.child_code, result.post_sample, result.stop_attempted), (code, BASE, False))
                self.assertEqual(owner.actions, ["poll"])

    def test_successful_child_does_not_clear_bad_postflight(self):
        owner = FakeJob(None, 0)
        bad = watch.Sample(watch.MIN_FREE - 1, 0, 2)
        result = watch.supervise(owner, samples(BASE, bad), lambda: owner.time, timeout_seconds=3)
        self.assertEqual((result.reason, result.child_code, result.last_sample, result.post_sample),
                         ("low_free", 0, BASE, bad))
        self.assertEqual(owner.actions, ["poll", ("wait", 1.0), "poll"])

    def test_timeout_stops_owned_job_even_if_clock_stalls(self):
        owner = FakeJob()
        result = watch.supervise(owner, samples(BASE, BASE, BASE), lambda: 0.0, timeout_seconds=2)
        self.assertEqual(result.reason, "timeout")
        self.assertTrue(result.stop_confirmed)
        self.assertEqual(owner.actions, ["poll", ("wait", 1.0), "poll", ("wait", 1.0), "poll", "stop"])

    def test_failed_stop_is_not_reported_as_confirmed_and_no_postsample(self):
        owner = FakeJob(stop_confirmed=False)
        result = watch.supervise(owner, samples(OSError("unreadable")), lambda: 0.0, timeout_seconds=2)
        self.assertEqual((result.reason, result.stop_attempted, result.stop_confirmed, result.post_sample),
                         ("unreadable", True, False, None))
        self.assertEqual(owner.actions, ["poll", "stop"])
