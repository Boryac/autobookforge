from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from unittest.mock import patch
from zipfile import ZIP_DEFLATED, ZipFile

from autobookforge.api.artifact_channel import check_local_editorial_channel
from autobookforge.api.artifact_spine import ArtifactSpineError
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class LocalEditorialChannelTest(TestCase):
    def test_real_archive_pass_and_bounded_fixed_rule_holds(self):
        with TemporaryDirectory() as scratch:
            path = Path(scratch,'delivery.epub')
            build_epub(BookSplit('Editorial test',[Chapter(0,'Opening','Synthetic editorial body.')]),str(path))
            payload = path.read_bytes()
        def check(data):
            result = check_local_editorial_channel(data,sha256(data).hexdigest())
            return result,{rule['id']:rule['state'] for rule in result['checks']}
        passed,rules = check(payload)
        self.assertEqual(passed['state'],'pass')
        self.assertEqual(set(rules.values()),{'pass'})
        self.assertNotIn('Synthetic editorial body',str(passed))
        with self.assertRaises(ArtifactSpineError):
            check_local_editorial_channel(payload,'0'*64)
        with patch('autobookforge.api.artifact_channel._LOCAL_REVIEW_MAX_BYTES',len(payload)-1):
            status,rules=check(payload)
        self.assertEqual(status['state'],'hold')
        self.assertEqual(rules['size_at_most_16_mib'],'hold')
        out=BytesIO()
        with ZipFile(BytesIO(payload)) as src, ZipFile(out,'w',compression=ZIP_DEFLATED) as dst:
            for name in src.namelist():
                dst.writestr(name,src.read(name))
        status,rules=check(out.getvalue())
        self.assertEqual(status['state'],'hold')
        self.assertEqual(rules,{'size_at_most_16_mib':'pass','first_stored_mimetype':'hold','local_xhtml_spine':'pass'})
