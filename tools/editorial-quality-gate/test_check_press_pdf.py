import unittest

import pymupdf
from check_press_pdf import inspect_document


class PressPdfTests(unittest.TestCase):
    def test_media_box_substitutes_do_not_count_and_builtin_font_is_not_embedded(self):
        with pymupdf.open() as doc:
            page = doc.new_page(width=100, height=150)
            page.insert_text((26, 40), "Proof")
            row, = inspect_document(doc)
            self.assertEqual(row["explicit_boxes"], {"TrimBox": False, "BleedBox": False})
            self.assertFalse(row["ordered_boxes"])
            self.assertEqual(row["font_resources_without_nonempty_embedded_stream"], 1)

    def test_explicit_ordered_boxes_and_embedded_font_stream(self):
        with pymupdf.open() as doc:
            page = doc.new_page(width=100, height=150)
            page.set_bleedbox(pymupdf.Rect(2, 2, 98, 148))
            page.set_trimbox(pymupdf.Rect(5, 5, 95, 145))
            page.insert_font(fontname="Exact", fontbuffer=pymupdf.Font("hebo").buffer)
            page.insert_text((26, 40), "Proof", fontname="Exact")
            row, = inspect_document(doc)
            self.assertTrue(row["ordered_boxes"])
            self.assertEqual(row["font_resources"], 1)
            self.assertEqual(row["font_resources_without_nonempty_embedded_stream"], 0)
            page.set_bleedbox(pymupdf.Rect(8, 8, 92, 142))
            self.assertFalse(inspect_document(doc)[0]["ordered_boxes"])
