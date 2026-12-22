import unittest
from autobookforge.llm.schema import extract_json, validate, SchemaError


class ExactModelJsonTest(unittest.TestCase):
    def test_preserve_authored_strings_and_allow_unambiguous_compatibility_wrappers(self):
        value = '{"a":"她说：“好”，原文不改。","b":[{"x":1}]}'
        expected={"a":"她说：“好”，原文不改。","b":[{"x":1}]}
        self.assertEqual(extract_json(value),expected)
        self.assertEqual(extract_json("前置说明 "+value+" 后置说明"),expected)
        self.assertEqual(extract_json("```json\n"+value+"\n```"),expected)
        for bad in (
              '{“a”:“她说：“好”，原文不改。”}', '{"a"："原文，保留"}',
              '{"a":"first","a":"second"}', '{"a":{"x":1,"x":2}}',
              '{"a":NaN}', '{"a":Infinity}', '{"a":1e999}',
              '{"a":1} {"a":2}', '{"a":1} trailing [1]', '{"a":"bad",}',
              '{"a":"raw\nline"}'):
            with self.subTest(bad=bad),self.assertRaises(SchemaError):
                extract_json(bad)

    def test_numeric_nonfinite_and_nonnullable_optional_fields_fail(self):
        spec={"type":"object","properties":{"x":{"type":"number"},"y":{"type":"string"}}, "no_extra":True}
        self.assertTrue(validate({"x":float("nan")},spec))
        self.assertTrue(validate({"x":float("inf")},spec))
        self.assertTrue(validate({"y":None},spec))
        self.assertEqual(validate({},spec),[])
        self.assertEqual(validate({"y":None},{"type":"object","properties":{"y":{"type":"string","nullable":True}}}),[])
