import unittest
from xml.etree import ElementTree as ET

from autobookforge.core.epub_builder import chapter_to_xhtml
from autobookforge.core.splitter import Chapter


class ChapterOpenerWrapperTest(unittest.TestCase):
    def test_class_is_only_on_existing_horizontal_opener_wrapper(self):
        chapter = Chapter(0, 'Heading', 'Signed body.')
        figure = '<figure><figcaption>Caption.</figcaption></figure>'
        for vertical, anchor, expected in (
            (False, None, 'abf-indent-space abf-chapter-opener'),
            (True, None, 'abf-indent-space abf-vertical'),
            (False, 0, 'abf-indent-space'),
            (True, 0, 'abf-indent-space abf-vertical'),
            (False, -1, 'abf-indent-space'),
        ):
            with self.subTest(vertical=vertical,anchor=anchor):
                selection = (anchor, figure) if anchor != -1 else None
                root=ET.fromstring(chapter_to_xhtml(chapter,vertical=vertical,_figure=selection))
                self.assertEqual(root.get('class'),expected)
                body=root.find("div[@class='chapter-body']")
                self.assertEqual(body.find('p').text,'Signed body.')
                self.assertEqual([child.tag for child in root],['h1','figure','div'] if anchor is None else ['h1','div'])
                if anchor==0:
                    self.assertEqual([child.tag for child in body],['p','figure'])
