import json
from pathlib import Path
import tempfile
import unittest
from xml.etree import ElementTree as ET

from autobookforge.core.authored_interview import (
    AuthoredInterview, InterviewExchange, expected_interview_rows, load_authored_interview,
    prepare_authored_interview
)
from autobookforge.core.splitter import BookSplit, Chapter


class AuthoredInterviewTest(unittest.TestCase):
    def test_exact_qa_semantics_and_missing_or_duplicate_refused(self):
        spec=AuthoredInterview(0, (InterviewExchange("问：雨停了吗？",("答：停了。","河岸还湿。")),
                                  InterviewExchange("问：何时出发？",("答：现在。",))))
        seq=expected_interview_rows(spec)
        content="前记。\n"+"\n\n".join(seq)+"\n尾记。"
        book=BookSplit("采访",[Chapter(0,"访谈",content)])
        result=prepare_authored_interview(book,spec)
        start=min(result)
        root=ET.fromstring(result[start])
        dl=root.find("dl")
        self.assertEqual([el.tag for el in dl],["dt","dd","dt","dd"])
        self.assertEqual([dl[0].text, *[p.text for p in dl[1]], dl[2].text,*[p.text for p in dl[3]]],list(seq))
        self.assertEqual(len(result),len(seq))
        self.assertEqual(sum(bool(v) for v in result.values()),1)
        for bad in (content + "\n" + "\n".join(seq),content.replace("停了。","还没有。")):
            with self.assertRaises(ValueError):
                prepare_authored_interview(BookSplit("采访",[Chapter(0,"访谈",bad)]),spec)

    def test_strict_local_declaration(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)/"interview.json"
            data={"chapter_index":1,"exchanges":[{"question":"第一问","answer":["第一答"]},
                                                {"question":"第二问","answer":["第二答","补充"]}]}
            p.write_text(json.dumps(data,ensure_ascii=False),encoding="utf8")
            self.assertEqual(expected_interview_rows(load_authored_interview(p)),("第一问","第一答","第二问","第二答","补充"))
            data["exchanges"][1]["question"]="第一问"
            p.write_text(json.dumps(data),encoding="utf8")
            with self.assertRaises(ValueError):
                load_authored_interview(p)


if __name__=="__main__":
    unittest.main()