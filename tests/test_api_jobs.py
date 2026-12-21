import unittest
from unittest.mock import patch

from autobookforge.api.jobs import JobManager
from autobookforge.pipeline.orchestrator import PipelineResult


class JobHistoryTests(unittest.TestCase):
    def test_enqueue_evicts_oldest_completed_without_hiding_active_jobs(self):
        manager = JobManager(max_jobs=3)
        active = manager.create("running", "running", {})
        active.status = "running"
        first_done = manager.create("first-done", "first-done", {})
        first_done.status = "done"
        latest_error = manager.create("latest-error", "latest-error", {})
        latest_error.status = "error"
        queued = manager.create("queued", "queued", {})

        self.assertIsNone(manager.get(first_done.id))
        self.assertEqual([job.id for job in manager.list()], [queued.id, latest_error.id, active.id])
        self.assertEqual(manager.get(active.id).as_dict()["status"], "running")
        self.assertEqual(manager.get(queued.id).as_dict()["status"], "pending")

    def test_worker_completion_drains_burst_without_hiding_just_finished_job(self):
        manager = JobManager(max_jobs=1)
        first, second, last = (manager.create(name, name, {}) for name in ("first", "second", "last"))
        self.assertEqual(len(manager.list()), 3)

        with patch("autobookforge.api.jobs.AutoBookPipeline") as pipeline:
            pipeline.return_value.run.side_effect = [
                PipelineResult(True, "first", "First", "", message="complete"),
                PipelineResult(False, "second", "", "", message="conversion failed"),
                RuntimeError("worker failed"),
            ]
            manager._run(first)
            first_status = manager.get(first.id).as_dict()
            self.assertEqual(first_status["status"], "done")
            self.assertTrue(first_status["result"]["success"])
            self.assertIsNotNone(first_status["finished_at"])
            self.assertEqual(manager.get(second.id).status, "pending")
            self.assertEqual(manager.get(last.id).status, "pending")

            manager._run(second)
            self.assertIsNone(manager.get(first.id))
            second_status = manager.get(second.id).as_dict()
            self.assertEqual(second_status["status"], "error")
            self.assertEqual(second_status["error"], "conversion failed")

            manager._run(last)
            self.assertEqual([job.id for job in manager.list()], [last.id])
            last_status = manager.get(last.id).as_dict()
            self.assertEqual(last_status["status"], "error")
            self.assertEqual(last_status["error"], "worker failed")
            self.assertIsNotNone(last_status["finished_at"])

    def test_thread_start_failure_publishes_safe_terminal_status_without_hiding_downloads(self):
        manager = JobManager(max_jobs=3)
        earlier = manager.create("finished", "finished", {})
        earlier.status = "done"
        earlier.result = {"output_files": {"epub": "held.epub"}}
        job = manager.create("queued", "queued", {})

        with patch("autobookforge.api.jobs.threading.Thread.start", side_effect=RuntimeError("private traceback")):
            manager.run_async(job)

        snapshot = manager.get(job.id).as_dict()
        self.assertEqual(snapshot["status"], "error")
        self.assertIsNotNone(snapshot["finished_at"])
        self.assertNotIn("result", snapshot)
        self.assertTrue(snapshot["error"])
        self.assertNotIn("private", snapshot["error"] + snapshot["message"])
        self.assertEqual(manager.get(earlier.id).result["output_files"], {"epub": "held.epub"})
