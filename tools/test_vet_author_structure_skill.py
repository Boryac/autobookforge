import json
from pathlib import Path
from tempfile import TemporaryDirectory
from hashlib import sha256
from unittest import TestCase

from vet_author_structure_skill import evaluate, SKILLS, SKILL_ROOT


def h(data):
    return sha256(data).hexdigest()


class AuthorStructureSkillTest(TestCase):
    def test_each_live_skill_has_bound_declaration_and_strict_schema(self):
        import tomllib
        for name in SKILLS:
            folder=SKILL_ROOT/name
            pack=tomllib.loads((folder/"pack.toml").read_text(encoding="utf8"))
            self.assertEqual(pack["name"],name)
            self.assertEqual(pack["output_schema"],"author-structure-choice-v1")
            schema=json.loads((folder/"schema.json").read_bytes())
            self.assertEqual(schema["required"],["candidate_id"])
            self.assertFalse(schema["additionalProperties"])
            self.assertEqual(json.loads((folder/"fixtures/keep-baseline.json").read_bytes()),{"candidate_id":"keep-baseline"})
            self.assertIn("name: "+name,(folder/"SKILL.md").read_text(encoding="utf8"))

    def test_actual_native_six_skills_and_explicit_baseline_fallback(self):
        with TemporaryDirectory() as d:
            root=Path(d)
            raw=("第一章 河岸札记\n\n这里是原作者写下的正文，河岸渡口记录了这段旅程。\n"
                 "岚\n请翻开书册。\n舟\n已经核对。\n"
                 "纸页轻轻响。\n河风慢慢来。\n\n"
                 "【系统】记录\n状态：纸册完成。\n核对：由作者决定。\n\n"
                 "这里留下最后一段明确的原稿文字。\n\n第二章 归档\n\n另一章只有普通正文。").encode("utf8")
            source=root/"book.txt";source.write_bytes(raw)
            anchor="这里是原作者写下的正文，河岸渡口记录了这段旅程。"
            cases=[
              ("skill-semantic-chapter","literary",{"headings":[{"line":1,"title":"第一章 河岸札记"},{"line":next(i for i,line in enumerate(raw.decode().splitlines(),1) if line=="第二章 归档"),"title":"第二章 归档"}]}),
              ("skill-dialogue-classifier","taleschat",{"chapter_index":0,"turns":[
                {"speaker":"岚","message":"请翻开书册。","side":"left"},{"speaker":"舟","message":"已经核对。","side":"right"}]}),
              ("skill-system-panel","literary",{"chapter_index":0,"chapter_title":"第一章 河岸札记","title":"【系统】记录","rows":["状态：纸册完成。","核对：由作者决定。"]}),
              ("skill-poetry-detector","versefolio",{"chapter_index":0,"stanzas":[["纸页轻轻响。","河风慢慢来。"]]}),
              ("skill-historical-annotator","literary",{"chapter_index":0,"paragraph":anchor,"label":"注1","note":"作者提供的说明，不是核实后的历史断言。"}),
              ("skill-glossary-extractor","literary",{"entries":[{"term":"渡口","definition":"作者指定的术语解释。","references":[{"chapter_index":0,"paragraph":anchor}]}]})
            ]
            manifest=root/"choice.json"; policy=root/"policy.json"; model=root/"model.json"
            for skill,style,typed in cases:
                with self.subTest(skill=skill):
                    blob=json.dumps(typed,ensure_ascii=False).encode()
                    manifest.write_bytes(blob)
                    spec={"schema":"autobookforge.author-structure-policy.v1","source_sha256":h(raw),"skill":skill,
                          "candidates":[{"id":"chosen","style":style,"manifest":{"file":"choice.json","sha256":h(blob)}}]}
                    policy.write_text(json.dumps(spec),encoding="utf8")
                    model.write_text('{"candidate_id":"chosen"}',encoding="utf8")
                    result=evaluate(source,policy,model)
                    self.assertEqual(result["skill"],skill)
                    self.assertTrue(result["dry_run_verified"])
                    self.assertFalse(result["publication_approved"])
                    self.assertEqual(list(root.glob("**/*.epub")),[])
                    model.write_text('{"candidate_id":"keep-baseline"}',encoding="utf8")
                    self.assertEqual(evaluate(source,policy,model)["state"],"baseline_retained")
                    model.write_text('{"candidate_id":"chosen","css":"hidden"}',encoding="utf8")
                    with self.assertRaises(ValueError):
                        evaluate(source,policy,model)
                    model.write_text('{"candidate_id":"chosen"}',encoding="utf8")
                    manifest.write_bytes(blob+b"x")
                    with self.assertRaises(ValueError):
                        evaluate(source,policy,model)
            self.assertEqual(source.read_bytes(),raw)
