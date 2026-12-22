import ast
from pathlib import Path
from threading import Event, Thread
import unittest
from unittest.mock import patch

from autobookforge.api.jobs import ConversionBusyError, JobManager
from autobookforge.pipeline.orchestrator import PipelineResult


class ConversionAdmissionTest(unittest.TestCase):
    def test_reserved_during_prepare_and_real_worker_then_available(self):
        manager=JobManager()
        preparing,allow_prepare,working,allow_work=(Event() for _ in range(4))
        workers,submission=[],[]
        self.addCleanup(allow_prepare.set)
        self.addCleanup(allow_work.set)

        def launch_capture(*args,**kwargs):
            thread=Thread(*args,**kwargs)
            workers.append(thread)
            return thread

        def prepare():
            preparing.set()
            if not allow_prepare.wait(5):
                raise RuntimeError("test did not release preparation")
            return manager.create("first","first",{}),9

        def process(input_path,*args):
            if input_path=="first":
                working.set()
                if not allow_work.wait(5):
                    raise RuntimeError("test did not release worker")
            return PipelineResult(True,input_path,input_path,"",message="done")

        never_prepare=lambda: self.fail("Saturated requests must not create dirs or jobs")
        with patch("autobookforge.api.jobs.AutoBookPipeline") as pipeline, \
                patch("autobookforge.api.jobs.threading.Thread",side_effect=launch_capture):
            pipeline.return_value.run.side_effect=process
            caller=Thread(target=lambda:submission.append(manager.submit(prepare)),daemon=True)
            caller.start()
            try:
                self.assertTrue(preparing.wait(5))
                self.assertEqual(manager.list(),[])
                self.assertRaises(ConversionBusyError,manager.submit,never_prepare)
                allow_prepare.set()
                self.assertTrue(working.wait(5))
                self.assertEqual([x.filename for x in manager.list()],["first"])
                self.assertRaises(ConversionBusyError,manager.submit,never_prepare)
                self.assertEqual(len(workers),1)
            finally:
                allow_prepare.set()
                allow_work.set()
                caller.join(5)
                for worker in workers:
                    worker.join(5)
            self.assertFalse(caller.is_alive())
            self.assertTrue(submission)
            job,prepared=submission[0]
            self.assertEqual((job.status,prepared),("done",9))
            second,_=manager.submit(lambda: (manager.create("second","second",{}),None))
            workers[-1].join(5)
            self.assertEqual(second.status,"done")
            self.assertEqual(len(workers),2)

    def test_preparation_start_and_worker_errors_release_slot(self):
        manager=JobManager()
        def failure():
            raise OSError("no staging")
        self.assertRaises(OSError,manager.submit,failure)
        self.assertEqual(manager.list(),[])
        with patch("autobookforge.api.jobs.threading.Thread.start",side_effect=RuntimeError("private startup data")):
            failed,payload=manager.submit(lambda: (manager.create("startup","startup",{}),2))
        self.assertEqual((failed.status,payload),("error",2))
        self.assertNotIn("private",failed.message)
        self.assertIsNotNone(failed.finished_at)
        workers=[]
        def launch_capture(*args,**kwargs):
            worker=Thread(*args,**kwargs)
            workers.append(worker)
            return worker
        with patch("autobookforge.api.jobs.AutoBookPipeline") as pipeline, \
                patch("autobookforge.api.jobs.threading.Thread",side_effect=launch_capture):
            pipeline.return_value.run.side_effect=[RuntimeError("synthetic worker failure"),
                PipelineResult(True,"success","Success","",message="done")]
            runtime,_=manager.submit(lambda: (manager.create("runtime","runtime",{}),None))
            workers[-1].join(5)
            self.assertEqual(runtime.status,"error")
            recovered,_=manager.submit(lambda: (manager.create("success","success",{}),None))
            workers[-1].join(5)
            self.assertEqual(recovered.status,"done")
            self.assertRaises(ValueError,manager.run_async,recovered)
            self.assertEqual(len(workers),2)

    def test_routes_only_stage_inside_admitted_preparation_and_keep_result_fields(self):
        route_file=Path(__file__).resolve().parents[1]/"src"/"autobookforge"/"api"/"routes.py"
        nodes=ast.parse(route_file.read_text(encoding="utf-8")).body
        for name,fields in (("upload_file",{"job_id","filename","size"}),("convert_local",{"job_id","filename"})):
            if name=="upload_file":
                routes=[n for n in nodes if isinstance(n,ast.FunctionDef) and any(
                    isinstance(d,ast.Call) and getattr(d.func,"attr",None)=="post" and d.args[0].value=="/upload"
                    for d in n.decorator_list)]
                fn=routes[0]
            else:
                fn=next(n for n in nodes if isinstance(n,ast.FunctionDef) and n.name==name)
            prep=next(n for n in fn.body if isinstance(n,ast.FunctionDef) and n.name=="prepare")
            other=[n for n in fn.body if n is not prep]
            route_text=ast.unparse(ast.Module(body=other,type_ignores=[]))
            self.assertIn("manager.submit(prepare)",route_text)
            self.assertIn("status_code=503",route_text)
            self.assertNotIn("manager.create(",route_text)
            self.assertNotIn("stage_uploaded_manuscript(",route_text)
            self.assertIn("manager.create(",ast.unparse(prep))
            self.assertEqual({element.value for element in fn.body[-1].value.keys},fields)
