import unittest

from probe_epub_pagination import regression_issues


class RegressionIssuesTests(unittest.TestCase):
    def test_caption_may_continue_after_it_starts_on_its_image_page(self):
        row = {
            "height": 610, "emptyReachable": [],
            "scene": {"sourceImageDecodedWidth": 200, "imageBottomBeyondPagePx": 0,
                      "imagePages": [1], "captionTextPages": [1, 2]},
            "noteLinks": [{"exactBacklink": True, "simulatedRoundTrip": True}],
        }
        self.assertEqual(regression_issues(row), [])
        row["emptyReachable"] = [3]
        self.assertEqual(regression_issues(row), ["empty-reachable-pages"])

    def test_bad_or_missing_measurements_do_not_pass(self):
        row = {
            "height": 850, "emptyReachable": [3],
            "scene": {"sourceImageDecodedWidth": 200, "imageBottomBeyondPagePx": 12,
                      "imagePages": [1], "captionTextPages": [2]},
            "noteLinks": [{"exactBacklink": False, "simulatedRoundTrip": True}],
        }
        self.assertEqual(regression_issues(row), [
            "wrong-model-height", "empty-reachable-pages", "art-not-decoded-or-over-page",
            "caption-start-not-on-art-page", "note-link-round-trip",
        ])
        self.assertEqual(regression_issues({}), regression_issues(row))


if __name__ == "__main__":
    unittest.main()
