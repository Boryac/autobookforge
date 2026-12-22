import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import {
  buildStudioSeriesPlan, buildStudioSeriesPreviewCommand, fingerprintSeriesSource, sealStudioSeriesPlan,
  SERIES_BOOK_EPUB_MAX, SERIES_GROUP_SOURCE_MAX, SERIES_LANGUAGES, SERIES_MAX_BOOKS, SERIES_SOURCE_MAX, SERIES_STYLES,
  validSeriesSourceName, type StudioSeriesJob, type StudioSeriesPreview,
} from '../core/studioLocalEpubSeries';

type Preview = { plan: StudioSeriesPreview; text: string; sha256: string };
type Editable = Pick<StudioSeriesJob,'id' | 'title' | 'author' | 'language' | 'style'>;
const MiB = 1024 * 1024;

export function StudioLocalEpubSeries() {
  const { busy } = useStudio();
  const [open, setOpen] = useState(false);
  const [reading, setReading] = useState(false);
  const [series, setSeries] = useState('');
  const [jobs, setJobs] = useState<StudioSeriesJob[]>([]);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [sourceRoot, setSourceRoot] = useState('');
  const [outputRoot, setOutputRoot] = useState('');
  const [status, setStatus] = useState('');
  const generation = useRef(0), output = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => () => { generation.current++; }, []);
  const locked = busy || reading;
  const command = preview && buildStudioSeriesPreviewCommand(sourceRoot, outputRoot, preview.sha256);
  const clearPreview = () => { generation.current++; setPreview(null); setStatus(''); };

  async function read(files: File[]) {
    if (!files.length || locked) return;
    clearPreview();
    const token = generation.current;
    const names = [...jobs.map(job => job.source), ...files.map(file => file.name)];
    if (names.length > SERIES_MAX_BOOKS || new Set(names.map(name => name.toLowerCase())).size !== names.length ||
        files.some(file => !validSeriesSourceName(file.name) || !file.size || file.size > SERIES_SOURCE_MAX)) {
      setStatus('每份文件须为 256 KiB 内的本地 TXT，文件名安全且不重复；整份清单最多 16 本。');
      return;
    }
    setReading(true);
    try {
      const staged: StudioSeriesJob[] = [];
      // Process one input at a time; state contains only names, sizes, and SHA.
      for (const file of files) {
        const fingerprint = await fingerprintSeriesSource(file.name, await file.arrayBuffer());
        if (token !== generation.current) return;
        if (!fingerprint) { setStatus('至少一份 TXT 不符合 UTF-8 或原稿限制，未添加此次选择。'); return; }
        staged.push({ ...fingerprint, id: '', title: '', author: '', language: '', style: '' });
      }
      setJobs(items => [...items, ...staged]);
      setStatus('已核对本次文件字节；请填写每本书的元数据。');
    } catch {
      if (token === generation.current) setStatus('无法读取本次所选文件；未添加。');
    } finally {
      if (token === generation.current) setReading(false);
    }
  }

  function edit(job: StudioSeriesJob, key: keyof Editable, value: string) {
    if (locked) return;
    clearPreview();
    setJobs(items => items.map(current => current === job ? { ...current, [key]: value } : current));
  }

  function move(from: number, to: number) {
    if (locked || to < 0 || to >= jobs.length) return;
    clearPreview();
    setJobs(items => {
      const next = [...items];
      const [item] = next.splice(from, 1);
      next.splice(to, 0, item);
      return next;
    });
  }

  async function prepare() {
    if (locked) return;
    clearPreview();
    const token = generation.current;
    const plan = buildStudioSeriesPlan(series, jobs);
    if (!plan) {
      setStatus('请核对系列/图书 ID、每本书的元数据与组限额。每组原稿不得超过 768 KiB；不会自动删减原稿。');
      return;
    }
    try {
      const sealed = await sealStudioSeriesPlan(plan);
      if (token === generation.current) {
        if (sealed) setPreview({ plan, ...sealed });
        else setStatus('计划超出大小上限。');
      }
    } catch { if (token === generation.current) setStatus('无法计算计划文件摘要。'); }
  }

  function download() {
    if (!preview || locked) return;
    const link = document.createElement('a');
    const url = URL.createObjectURL(new Blob([preview.text], { type: 'application/json;charset=utf-8' }));
    link.href = url; link.download = 'series.json'; document.body.append(link);
    try { link.click(); }
    finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
    setStatus('已请求下载计划，不是已运行或接受的批处理。');
  }

  async function copy() {
    if (!command || locked) return;
    const token = generation.current;
    try {
      await navigator.clipboard.writeText(command);
      if (token === generation.current) setStatus('已复制预览命令，未运行。');
    } catch {
      if (token === generation.current) {
        output.current?.focus(); output.current?.select();
        setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }

  return <section aria-label="离线多书批量计划" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      clearPreview(); setOpen(!open); setReading(false); setJobs([]); setSeries(''); setSourceRoot(''); setOutputRoot('');
    }}>准备离线多书 EPUB 计划</button>
    {open && <>
      <p>手选 2–16 份本地 TXT，为每本书填写元数据。Studio 只核对字节和计划，不会启动任务、使用 LLM、生成封面或修改原稿。</p>
      <label>系列 ID <input value={series} maxLength={24} disabled={locked} placeholder="river-2026"
        onChange={event => { clearPreview(); setSeries(event.currentTarget.value); }} /></label>
      <label>添加原稿 TXT <input type="file" accept=".txt,text/plain" multiple disabled={locked || jobs.length === SERIES_MAX_BOOKS}
        onChange={event => { void read(Array.from(event.currentTarget.files ?? [])); event.currentTarget.value = ''; }} /></label>
      {reading && <p role="status">逐个核对文件摘要…</p>}
      {!!jobs.length && <ol aria-label="图书计划顺序">
        {jobs.map((job,index) => <li key={job.source}><fieldset disabled={locked}>
          <legend>{index + 1}. {job.source}（{job.bytes} 字节）</legend>
          <label>图书 ID <input value={job.id} maxLength={32} onChange={event => edit(job,'id',event.currentTarget.value)} /></label>
          <label>书名 <input maxLength={240} value={job.title} onChange={event => edit(job,'title',event.currentTarget.value)} /></label>
          <label>作者 <input maxLength={240} value={job.author} onChange={event => edit(job,'author',event.currentTarget.value)} /></label>
          <label>语言 <select value={job.language} onChange={event => edit(job,'language',event.currentTarget.value)}>
            <option value="">请选择语言</option>
            {SERIES_LANGUAGES.map(value => <option key={value} value={value}>{value}</option>)}
          </select></label>
          <label>版式 <select value={job.style} onChange={event => edit(job,'style',event.currentTarget.value)}>
            <option value="">请选择版式</option>
            {SERIES_STYLES.map(value => <option key={value} value={value}>{value}</option>)}
          </select></label>
          <button type="button" disabled={index === 0} onClick={() => move(index,index-1)}>上移</button>
          <button type="button" disabled={index === jobs.length-1} onClick={() => move(index,index+1)}>下移</button>
          <button type="button" onClick={() => { clearPreview(); setJobs(items => items.filter(item => item !== job)); }}>移除此书</button>
        </fieldset></li>)}
      </ol>}
      <button type="button" disabled={locked || jobs.length < 2} onClick={() => void prepare()}>预览分组与容量限制</button>
      {preview && <section aria-label="离线多书计划预览">
        <p>{preview.plan.plan.jobs.length} 本，{preview.plan.groups.length} 组；总输入 {preview.plan.totalSourceBytes} 字节。每书成品上限 {SERIES_BOOK_EPUB_MAX / MiB} MiB，每组原稿上限 {SERIES_GROUP_SOURCE_MAX / 1024} KiB。</p>
        <p>成品合计上限 {preview.plan.maxRetainedEpubBytes / MiB} MiB；Python 另要求 256 MiB 余量。这里只显示边界，不是磁盘预留。</p>
        <ol>{preview.plan.groups.map((group, index) => <li key={index}>第 {index+1} 组 · {group.sourceBytes} 字节
          <ul>{group.jobs.map(job => <li key={job.id}>{job.id} · {job.title} · {job.author} · {job.language} · {job.style} · {job.source}</li>)}</ul>
        </li>)}</ol>
        <p>计划 SHA-256：<code>{preview.sha256}</code></p>
        <button type="button" disabled={locked} onClick={download}>下载 series.json</button>
        <p>把计划放到 Python 项目根目录，并把这些同名 TXT 放在原稿目录。输入两条已有的绝对本地目录，以复制只预览、不接受任务的 PowerShell 命令。</p>
        <label>原稿目录 <input maxLength={250} value={sourceRoot} disabled={locked} placeholder="C:/books/source"
          onChange={event => { setSourceRoot(event.currentTarget.value); setStatus(''); }} /></label>
        <label>输出目录 <input maxLength={250} value={outputRoot} disabled={locked} placeholder="C:/books/output"
          onChange={event => { setOutputRoot(event.currentTarget.value); setStatus(''); }} /></label>
        {sourceRoot && outputRoot && !command && <p>请填写两个绝对 Windows 目录，不能使用网络路径、父级跳转或特殊文件名。</p>}
        {command && <>
          <label>PowerShell 预览命令 <textarea ref={output} value={command} readOnly rows={3} spellCheck={false} /></label>
          <button type="button" disabled={locked} onClick={() => void copy()}>复制本地分组预览命令</button>
        </>}
      </section>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
