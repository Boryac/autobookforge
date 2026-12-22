from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
import subprocess
import sys
import unittest

from extract_saved_html import (MAX_HTML_BYTES, ROW_SCHEMA, extract_html_candidate, extract_html_with_protected_rows,
                                extract_local_html)


HTML = '''<!doctype html>
<html><head><title>隐藏的重复标题</title><script src="https://example.org/code"></script></head>
<body><header>卷首说明</header><nav><div><nav>目录子项</nav>翻页广告</div></nav>
<article><h1>山路 &amp; 河流</h1>
<p>踏上<em>旧桥</em>，见&nbsp;桥碑 <a href="https://archive.example.org/plate?id=1&amp;v=2">影印件</a>。</p>
<aside aria-label="Advertisement"><p>促销广告</p></aside>
<p>第一行<br>第二行<br><br>换节处。
脚注<a href="#footnote">&#49;</a>；禁用链接 <a href="jav&#97;script:alert(1)">可见字样</a>。</p>
<p>行内代码：<code> a  +  b </code>，正文继续。</p>
<pre><code>    first &lt; 2\r
        second &amp; third  \r
\r
    最后一行  </code></pre>
<aside class="ad-looking" id="footnote"><p>校者注：此处原书缺一字。</p></aside>
<p><a href="../plates/p1">相对地址</a>；<a href="https://name:password@example.org/x">只留标签</a>。</p>
<div role="navigation">另一个菜单</div><footer>版权与编校记录</footer></article>
<style>样式不会进入书稿</style><template><p>模板占位</p></template>
<script>网页脚本不是正文</script></body></html>'''.encode("utf-8")


class SavedHtmlTest(unittest.TestCase):
    def test_explicit_sphinx_pilcrow_permalink_removed_but_meaningful_refs_remain(self):
        semantic = '<a href="#intro" class="headerlink" title="Link to this heading">¶</a>'
        older = '<a href="#older" title="Permalink to this headline" class="headerlink">&#182;</a>'
        markup = (f'<section id="intro"><h2>Heading {semantic}</h2><h3>Another{older}</h3>'
                  '<p>Authored ¶ and <a href="#footnote" class="footnote-reference brackets">[1]</a>.</p>'
                  '<pre><code>  one\n\n  two</code></pre>'
                  '<p><a href="#section" class="reference internal">See section</a>.</p></section>').encode("utf8")
        projected, sidecar = extract_html_with_protected_rows(markup)
        self.assertEqual(projected, ("## Heading\n\n### Another\n\nAuthored ¶ and [1] [#footnote].\n\n"
                                     "  one\n\n  two\n\nSee section [#section]."))
        self.assertEqual(projected, extract_html_candidate(markup))
        self.assertEqual(sidecar["ranges"], [{"start_row": 7, "end_row": 9, "kinds": ["pre"]}])
        self.assertEqual(sidecar["txt_sha256"], sha256(projected.encode("utf8")).hexdigest())

    def test_similar_anchors_are_not_removed_without_all_semantic_evidence(self):
        for wrapped, expected in (
            ('<p><a href="#p" class="headerlink" title="Link to this heading">¶</a></p>', '¶ [#p]'),
            ('<h2><a href="#p" class="headerlink">¶</a></h2>', '## ¶ [#p]'),
            ('<h2><a href="https://example.org/#p" class="headerlink" title="Link to this heading">¶</a></h2>',
             '## ¶ [https://example.org/#p]'),
            ('<h2><a href="#p" class="headerlink" title="Link to this heading">Chapter cross-reference</a></h2>',
             '## Chapter cross-reference [#p]'),
            ('<h2><a href="#p" class="headerlink" title="Link to this heading"><em>¶</em></a></h2>', '## ¶ [#p]'),
            ('<h2><a href="#p" class="headerlink" class="reference" title="Link to this heading">¶</a></h2>',
             '## ¶ [#p]'),
            ('<h2><a href="#p" class="headerlink" title="Link to this heading">¶', '## ¶'),
        ):
            with self.subTest(html=wrapped):
                self.assertEqual(extract_html_candidate(wrapped.encode("utf8")), expected)

    def test_actual_literal_rows_keep_multiline_blanks_inline_context_and_terminal_row_count(self):
        raw = (b"<html><body><p>Lead</p><pre><code>  x &lt; y\r\n\r\n"
               b"    return x\r\n</code></pre><p>After <code>  a  </code> and <code>b</code>.</p>"
               b"<pre>   first\rsecond<br>third</pre><p>End<br><br></p></body></html>")
        candidate, report = extract_html_with_protected_rows(raw)
        self.assertEqual(candidate, extract_html_candidate(raw))
        rows = re.split(r"\r\n|\r|\n", candidate)
        self.assertEqual(rows[-1], "")
        self.assertEqual(report, {"schema": ROW_SCHEMA, "html_sha256": sha256(raw).hexdigest(),
                                  "txt_sha256": sha256(candidate.encode("utf8")).hexdigest(),
                                  "row_count": len(rows), "ranges": [
            {"start_row": 3, "end_row": 5, "kinds": ["pre"]},
            {"start_row": 7, "end_row": 7, "kinds": ["code"]},
            {"start_row": 9, "end_row": 11, "kinds": ["pre"]},
        ]})
        self.assertEqual(rows[2:5], ["  x < y", "", "    return x"])
        self.assertEqual(rows[6], "After  a  and b.")
        self.assertEqual(rows[8:11], ["   first", "second", "third"])
        self.assertNotIn("return x", str(report))

    def test_optional_sidecar_cli_writes_no_files_on_invalid_structure_or_existing_output(self):
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            source, target, sidecar = d / "source.html", d / "candidate.txt", d / "rows.json"
            for malformed in (b"<p>Lead</p><pre>unclosed", b"<pre><code>x</pre>", b"<p>lead</p></code>"):
                source.write_bytes(malformed)
                with self.assertRaisesRegex(ValueError, "literal"):
                    extract_local_html(source, target, protected_rows=sidecar)
                self.assertFalse(target.exists())
                self.assertFalse(sidecar.exists())
            source.write_bytes(HTML)
            sidecar.write_bytes(b"existing")
            with self.assertRaises(FileExistsError):
                extract_local_html(source, target, protected_rows=sidecar)
            self.assertFalse(target.exists())
            self.assertEqual(sidecar.read_bytes(), b"existing")
            other = d / "fresh.json"
            tool = Path(__file__).with_name("extract_saved_html.py")
            call = subprocess.run([sys.executable, "-X", "utf8", "-B", str(tool), str(source), str(target),
                                   "--protected-rows", str(other)], capture_output=True)
            self.assertEqual(call.returncode, 0, call.stderr)
            self.assertEqual(target.read_bytes(), extract_html_candidate(HTML).encode("utf8"))
            self.assertEqual(json.loads(other.read_bytes())["txt_sha256"], sha256(target.read_bytes()).hexdigest())
            self.assertEqual(source.read_bytes(), HTML)
    def test_article_and_literal_content_survive_only_semantic_exclusions(self):
        extracted = extract_html_candidate(HTML)
        self.assertEqual(extracted, (
            "卷首说明\n\n# 山路 & 河流\n\n"
            "踏上旧桥，见\xa0桥碑 影印件 [https://archive.example.org/plate?id=1&v=2]。\n\n"
            "第一行\n第二行\n\n换节处。 脚注1 [#footnote]；禁用链接 可见字样。\n\n"
            "行内代码： a  +  b ，正文继续。\n\n"
            "    first < 2\r\n        second & third  \r\n\r\n    最后一行  \n\n"
            "校者注：此处原书缺一字。\n\n"
            "相对地址 [../plates/p1]；只留标签。\n\n版权与编校记录"
        ))

    def test_forgiving_blocks_but_uncertain_exclusion_holds(self):
        self.assertEqual(extract_html_candidate(b"<article><h2>Title</h2><p>First<p>Second</article>"),
                         "## Title\n\nFirst\n\nSecond")
        self.assertEqual(extract_html_candidate(b"<p>First</p><script/>not text</script><p>Last</p>"),
                         "First\n\nLast")
        self.assertEqual(extract_html_candidate(b"<p>before<![bogus]>after"), "beforeafter")
        self.assertEqual(extract_html_candidate(b"<p><br>line<br><br></p>"), "\nline\n\n")
        for value in (b"<article><p>Text<nav>open", b"<nav>only menu</nav>",
                      b"ordinary input with no HTML", b"<p>a\x00b</p>", b"<p>\xff</p>", b"x" * (MAX_HTML_BYTES + 1)):
            with self.subTest(case=value[:40]), self.assertRaises(ValueError):
                extract_html_candidate(value)

    def test_native_tool_creates_fresh_review_artifact_and_leaves_source_untouched(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, output = root / "local.htm", root / "proposal.txt"
            source.write_bytes(HTML)
            before = (sha256(source.read_bytes()).hexdigest(), source.stat().st_mtime_ns)
            tool = Path(__file__).with_name("extract_saved_html.py")
            result = subprocess.run([sys.executable, "-X", "utf8", "-B", str(tool), str(source), str(output)],
                                    capture_output=True, check=False)
            self.assertEqual(result.returncode, 0, result.stderr)
            first = output.read_bytes()
            self.assertEqual(first, extract_html_candidate(HTML).encode("utf-8"))
            self.assertEqual((sha256(source.read_bytes()).hexdigest(), source.stat().st_mtime_ns), before)
            with self.assertRaises(FileExistsError):
                extract_local_html(source, output)
            self.assertEqual(output.read_bytes(), first)
            wrong_input = root / "ordinary.txt"
            wrong_input.write_bytes(HTML)
            with self.assertRaisesRegex(ValueError, "explicit local"):
                extract_local_html(wrong_input, root / "not-written.txt")
            self.assertFalse((root / "not-written.txt").exists())
