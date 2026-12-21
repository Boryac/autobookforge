import unittest

import pymupdf
from check_digital_trim import PT, compare


class DigitalTrimTests(unittest.TestCase):
    def test_absent_bleed_allowed_only_and_translated_words_are_required(self):
        with pymupdf.open() as old, pymupdf.open() as new:
            a=old.new_page(width=100*PT,height=120*PT)
            b=new.new_page(width=106*PT,height=126*PT)
            a.insert_text((20,30),"Digital trim")
            b.insert_text((20+3*PT,30+3*PT),"Digital trim")
            self.assertIn("unexpected-box-facts",compare(old,new,100,120,3)[0]["issues"])
            b.set_trimbox(pymupdf.Rect(3*PT,3*PT,103*PT,123*PT))
            self.assertEqual(compare(old,new,100,120,3)[0]["issues"],[])
            b.insert_text((25,70),"Stale")
            self.assertIn("ordered-words-or-translation",compare(old,new,100,120,3)[0]["issues"])
            b.set_bleedbox(b.mediabox)
            self.assertIn("unexpected-box-facts",compare(old,new,100,120,3)[0]["issues"])
