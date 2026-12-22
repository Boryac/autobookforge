from pathlib import Path
import unittest

from autobookforge.core.markers import discover, render_title
from autobookforge.core.splitter import split_chapters


PROSE = "石阶旁的灯影被风吹动，行人循着溪边一路走远。" + "远处有微光，谁也没有回头。" * 10
TITLES = ("【第一話】潮声", "第２话：纸桥", "【第四話】　归信")


class EpisodeChapterMarkerTest(unittest.TestCase):
    def test_exact_framed_episode_titles_and_ordinal_gap_preserve_authored_content(self):
        quoted = "“第３話：你只是把它当作谜面。”"
        inline = "第３话：候船"
        inside = "【第三話】源码示例"
        body = f"{PROSE}\n{quoted}\n{inline}\n{PROSE}\n\n\x60\x60\x60txt\n\n{inside}\n\n\x60\x60\x60\n{PROSE}"
        source = (Path(__file__).with_name("fixtures") / "episode-headings.txt").read_text(encoding="utf8")
        self.assertEqual(source, "\n\n".join((f"{TITLES[0]}\n{body}", *(f"{title}\n{PROSE}" for title in TITLES[1:]))))
        marks = discover(source.splitlines(), allow_scene_fallback=False).markers
        self.assertEqual([render_title(mark) for mark in marks], list(TITLES))
        self.assertEqual([mark.num for mark in marks], [1, 2, 4])
        book = split_chapters(source, book_title="潮汐小册", allow_scene_fallback=False)
        self.assertEqual([(chapter.title, chapter.number) for chapter in book.chapters], list(zip(TITLES, (1, 2, 4))))
        self.assertEqual([chapter.content for chapter in book.chapters], [body, PROSE, PROSE])

    def test_single_or_ambiguous_episode_family_does_not_split_or_drop(self):
        for candidates in (
            ("【第一話】毫无旁证",),
            ("【第一話】镜头", "第一话：回顾"),
            ("第２话：纸桥", "【第一話】回头"),
            ("【第一話】桥口", "【第二話：标点不配对", "第三话没有明确分隔"),
        ):
            with self.subTest(candidates=candidates):
                source = "\n\n".join(f"{candidate}\n{PROSE}" for candidate in candidates)
                marks = discover(source.splitlines(), allow_scene_fallback=False).markers
                self.assertFalse(marks)
                book = split_chapters(source, book_title="潮汐小册", allow_scene_fallback=False)
                self.assertEqual(len(book.chapters), 1)
                self.assertEqual(book.chapters[0].content, source)
