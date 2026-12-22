from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase, mock
from autobookforge.llm.settings import LLMSettings
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class PipelineLLMIsolationTest(TestCase):
    def test_new_configuration_each_run_and_explicit_offline_does_not_reuse_runner(self):
        with TemporaryDirectory() as folder:
            root=Path(folder)
            pipe=AutoBookPipeline(cache_dir=str(root/"cache"))
            caller=LLMSettings(api_key="placeholder",model="fixture",base_url="https://fixture.invalid/v1",enabled=False)
            first,second=mock.Mock(),mock.Mock()
            with mock.patch("autobookforge.pipeline.orchestrator.LLMRunner", side_effect=(first,second)) as constructor:
                run1=pipe._setup_runner(PipelineOptions(llm=True,llm_settings=caller,llm_tasks={"proofread":False}))
                self.assertIs(run1,first)
                self.assertFalse(constructor.call_args.args[0].tasks["proofread"])
                self.assertFalse(caller.enabled)
                self.assertTrue(caller.tasks["proofread"])
                run2=pipe._setup_runner(PipelineOptions(llm=True,llm_settings=caller,llm_tasks={"proofread":True}))
                self.assertIs(run2,second)
                self.assertTrue(constructor.call_args.args[0].tasks["proofread"])
                self.assertEqual(constructor.call_count,2)
                # Actual deterministic export after a prior configured runner.
                second.task_on.side_effect=AssertionError("must not invoke cached model runner")
                source=root/"book.txt"
                source.write_text("第一章 小记\n\n这是合成原文，仅用于核对离线流程。",encoding="utf8")
                result=pipe.run(str(source),PipelineOptions(llm=False,correct_level=0,cover=False,
                    font_embed="none",use_cache=False,output_dir=str(root/"out")))
                self.assertTrue(result.success,result.message)
                self.assertIsNone(pipe.runner)
                self.assertEqual(constructor.call_count,2)
                second.task_on.assert_not_called()
                pipe.runner=first
                self.assertIsNone(pipe._setup_runner(PipelineOptions(llm=True,llm_settings=LLMSettings())))
                self.assertIsNone(pipe.runner)
