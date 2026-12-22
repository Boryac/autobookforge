"""Check the optional CLI contract without requiring the Typer runtime."""
import ast
from pathlib import Path
import unittest


class NativeCliSourceLimitContractTests(unittest.TestCase):
    def test_only_convert_exposes_validated_optional_source_byte_budget(self):
        path = Path(__file__).resolve().parents[1] / "src" / "autobookforge" / "cli.py"
        source = path.read_text(encoding="utf-8")
        compile(source, str(path), "exec")
        tree = ast.parse(source)
        functions = {node.name: node for node in tree.body if isinstance(node, ast.FunctionDef)}
        convert = functions["convert"]
        args = convert.args
        defaults = {arg.arg: value for arg, value in zip(args.args[-len(args.defaults):], args.defaults)}
        option = defaults["max_source_bytes"]
        self.assertIsInstance(option, ast.Call)
        self.assertEqual(ast.unparse(option.func), "typer.Option")
        self.assertIsNone(ast.literal_eval(option.args[0]))
        self.assertEqual(ast.literal_eval(option.args[1]), "--max-source-bytes")
        self.assertEqual(ast.literal_eval(next(k.value for k in option.keywords if k.arg == "min")), 1)
        constructor = next(node for node in ast.walk(convert)
                           if isinstance(node, ast.Call) and ast.unparse(node.func) == "PipelineOptions")
        mapped = next((k.value for k in constructor.keywords if k.arg == "max_source_bytes"), None)
        self.assertIsInstance(mapped, ast.Name)
        self.assertEqual(mapped.id, "max_source_bytes")
        for separate in ("watch", "info", "serve", "fixed_layout_edition"):
            keys = [arg.arg for arg in functions[separate].args.args]
            self.assertNotIn("max_source_bytes", keys)
