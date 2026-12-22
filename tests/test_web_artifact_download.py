import asyncio
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import BoundedSemaphore, Event
import unittest
from unittest.mock import patch

from autobookforge.api.artifact_download import send_receipt_bound_epub
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class VerifiedDownloadTest(unittest.IsolatedAsyncioTestCase):
    def fixture(self,path,title):
        build_epub(BookSplit(title,[Chapter(0,"Chapter",title+" text."*20)]),str(path))
        data=path.read_bytes()
        return data,sha256(data).hexdigest()

    async def test_real_epub_snapshot_cannot_be_swapped_during_send_and_busy_is_finite(self):
        with TemporaryDirectory() as temp:
            path=Path(temp)/"private original.epub"
            raw,requested=self.fixture(path,"Expected content")
            slot=BoundedSemaphore(1)
            receiving=asyncio.Event()
            allow_send=asyncio.Event()
            captured=[]
            async def send(event):
                captured.append(event)
                if event["type"]=="http.response.start":
                    receiving.set()
                    await allow_send.wait()
            kwargs=dict(job_id="current",digest=requested,path_for_job=lambda key:str(path),slot=slot)
            transfer=asyncio.create_task(send_receipt_bound_epub(send,**kwargs))
            try:
                await asyncio.wait_for(receiving.wait(),3)
                newer,new_sha=self.fixture(path,"Changed after read")
                self.assertNotEqual(requested,new_sha)
                busy=[]
                async def log_busy(event):
                    busy.append(event)
                await send_receipt_bound_epub(log_busy,**kwargs)
                self.assertEqual(busy[0]["status"],429)
            finally:
                allow_send.set()
                await transfer
            headers=dict(captured[0]["headers"])
            blob=b"".join(event["body"] for event in captured[1:])
            self.assertEqual((captured[0]["status"],blob),(200,raw))
            self.assertEqual(headers[b"x-autobookforge-sha256"],requested.encode())
            self.assertFalse(captured[-1]["more_body"])
            self.assertEqual(int(headers[b"content-length"]),len(raw))
            self.assertNotIn(b"private",headers[b"content-disposition"])
            self.assertEqual(headers[b"cache-control"],b"no-store")
            self.assertNotEqual(blob,newer)
            for overrides,code in [({},409),({"digest":"not-valid"},400),({"path_for_job":lambda key: None},404)]:
                failed=[]
                async def capture(event):
                    failed.append(event)
                await send_receipt_bound_epub(capture,**{**kwargs,**overrides})
                self.assertEqual(failed[0]["status"],code)
                self.assertNotIn(b"application/epub+zip",dict(failed[0]["headers"]).values())
                self.assertNotIn(b"private",failed[-1]["body"])

    async def test_cancelled_response_keeps_slot_until_actual_reader_ends(self):
        entered,allow=Event(),Event()
        slot=BoundedSemaphore(1)
        posted=[]
        async def send(event):
            posted.append(event)
        def blocked(*args):
            entered.set()
            if not allow.wait(5):
                raise RuntimeError("test did not release reader")
            return b"exact"
        kwargs=dict(job_id="current",digest="a"*64,path_for_job=lambda key:"ordinary.epub",slot=slot)
        with patch("autobookforge.api.artifact_download._read",side_effect=blocked):
            task=asyncio.create_task(send_receipt_bound_epub(send,**kwargs))
            try:
                self.assertTrue(await asyncio.to_thread(entered.wait,3))
                task.cancel()
                with self.assertRaises(asyncio.CancelledError):
                    await task
                self.assertFalse(posted)
                await send_receipt_bound_epub(send,**kwargs)
                self.assertEqual(posted[0]["status"],429)
            finally:
                allow.set()
            self.assertTrue(await asyncio.to_thread(slot.acquire,timeout=3))
            slot.release()
