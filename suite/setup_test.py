"""setup.py makes its folders anew, and never one that it didn't make itself."""
import pathlib, tempfile, unittest

import setup


class Part(unittest.TestCase):
    def test_a_folder_of_somebody_else_stays(self):
        with tempfile.TemporaryDirectory() as d:
            out = pathlib.Path(d)
            theirs = out / "pictures" / "holiday.jpg"
            theirs.parent.mkdir()
            theirs.write_text("made up")
            with self.assertRaises(SystemExit) as stop:
                setup.part(out, "pictures", b"list", lambda new: None)
            self.assertIn(str(theirs.parent), str(stop.exception))
            self.assertTrue(theirs.exists())

    def test_its_own_folder_is_made_again_when_the_list_changes(self):
        with tempfile.TemporaryDirectory() as d:
            for text in ("old", "new"):
                setup.part(pathlib.Path(d), "pages", text.encode(), lambda new: (new / text).write_text(text))
            self.assertEqual(sorted(p.name for p in pathlib.Path(d, "pages").iterdir()), ["made-from", "new"])


if __name__ == "__main__":
    unittest.main()
