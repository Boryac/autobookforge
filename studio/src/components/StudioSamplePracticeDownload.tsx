import { useLayoutEffect, useRef, useState } from 'react';
import { readSamplePracticeTxt, SAMPLE_PRACTICE_FILENAME } from '../samples';

export function StudioSamplePracticeDownload() {
  const [status,setStatus] = useState('');
  const generation = useRef(0);
  useLayoutEffect(() => () => { generation.current++; }, []);
  async function download() {
    const token = ++generation.current;
    setStatus('');
    try {
      const source = await readSamplePracticeTxt();
      if (generation.current !== token) return;
      const url = URL.createObjectURL(new Blob([source], { type: 'text/plain;charset=utf-8' }));
      const anchor = document.createElement('a');
      anchor.href = url; anchor.download = SAMPLE_PRACTICE_FILENAME; document.body.append(anchor);
      try { anchor.click(); }
      finally { anchor.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
      setStatus('已请求下载两章练习原稿，不会替换当前书稿。');
    } catch {
      if (generation.current === token) setStatus('无法下载示例原稿；当前书稿未改变。');
    }
  }
  return <div>
    <button type="button" className="abf-btn tiny" onClick={() => void download()}>下载示例原稿 TXT</button>
    <p className="abf-hint">桌面端可在本地路径处输入已保存的示例文件，练习真实 TXT 导入；网页演示不会读取本地路径。</p>
    {status && <p role="status">{status}</p>}
  </div>;
}
