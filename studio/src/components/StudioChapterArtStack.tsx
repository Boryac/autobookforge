import { useLayoutEffect, useRef, useState } from 'react';
import { stackPreviewCommand, verifyChapterArtStack, type StackInputs, type StackProof } from '../core/studioChapterArtStack';
import type { BookAst } from '../types';
import { useStudio } from '../state/store';

export function StudioChapterArtStack({ ast }: { ast: BookAst }) {
  const { busy, dirty, importOrigin, captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt';
  const [open, setOpen] = useState(false), [status, setStatus] = useState(''), [working, setWorking] = useState(false);
  const [inputs, setInputs] = useState<Partial<StackInputs>>({});
  const [verified, setVerified] = useState<{ proof: StackProof; current: () => boolean } | null>(null);
  const [confirm, setConfirm] = useState(false);
  const generation = useRef(0), commandField = useRef<HTMLTextAreaElement>(null);

  function reset() { setInputs({}); setVerified(null); setConfirm(false); setWorking(false); setStatus(''); }
  useLayoutEffect(() => { reset(); return () => { generation.current++; }; }, [ast, allowed]);

  function change<K extends keyof StackInputs>(field: K, value: StackInputs[K] | undefined) {
    generation.current++; setVerified(null); setConfirm(false); setWorking(false); setStatus('');
    setInputs(prev => ({ ...prev, [field]: value }));
  }
  const complete = inputs.source && inputs.parent && inputs.openers && inputs.watermarks &&
    inputs.children && inputs.children.length >= 2 && inputs.children.length <= 12 &&
    inputs.images && inputs.images.length >= 2 && inputs.images.length <= 12;
  async function verify() {
    if (!complete || !allowed || working || busy) return;
    const token = ++generation.current, captured = captureStudioBuild();
    const current = () => token === generation.current && captured();
    setVerified(null); setConfirm(false); setWorking(true); setStatus('');
    const proof = await verifyChapterArtStack(ast, inputs as StackInputs, current);
    if (token === generation.current) setWorking(false);
    if (!current()) return;
    if (!proof) {
      setStatus('未通过：请检查完整原稿、全部清单及相邻文件、最终章题和各图摘要，并确认至少一个章节使用两张不同图片。未生成命令。');
      return;
    }
    setVerified({ proof, current });
  }

  if (!allowed) return null;
  const active = verified?.current() ? verified : null;
  const command = active && confirm ? stackPreviewCommand(active.proof) : null;
  async function copy() {
    if (!command || !active?.current() || busy) return;
    try {
      await navigator.clipboard.writeText(command);
      if (active.current()) setStatus('已复制预览命令，未运行。');
    } catch {
      if (!active.current()) return;
      commandField.current?.focus(); commandField.current?.select(); setStatus('已选中命令，请手动复制。');
    }
  }
  return <section aria-label="核对同章插图与底纹">
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={open} onClick={() => {
      generation.current++; reset(); setOpen(!open);
    }}>核对同章插图与底纹</button>
    {open && <>
      <p>核对已有清单，不改变排版选择。底纹只装饰章题，插图另起一块；匹配不是图源授权或出版验收。</p>
      <fieldset disabled={busy}>
        <legend>选择完整本地文件</legend>
        {([
          ['source','完整原始 TXT'], ['parent','组合主清单 design.json'],
          ['openers','原章首插图 JSON'], ['watermarks','原章题底纹 JSON'],
        ] as const).map(([key,label]) => <label key={key}>{label} <input type="file"
          accept={key === 'source' ? '.txt,text/plain' : '.json,application/json'} onChange={event =>
            change(key, event.currentTarget.files?.[0])} /></label>)}
        <label>主清单中的全部子 JSON <input type="file" multiple accept=".json,application/json" onChange={event =>
          change('children', Array.from(event.currentTarget.files ?? []))} /></label>
        <label>两个图像清单中的全部 PNG <input type="file" multiple accept=".png,image/png" onChange={event =>
          change('images', Array.from(event.currentTarget.files ?? []))} /></label>
        <button type="button" disabled={!complete || working} onClick={() => void verify()}>{working ? '正在核对…' : '核对清单与原图'}</button>
      </fieldset>
      {active && <>
        <ul aria-label="核对通过的同章图像角色" style={{ overflowWrap: 'anywhere' }}>{active.proof.overlap.map(row => <li key={row.index}>
          {row.index} · {row.title}<dl>
            <dt>章首插图</dt><dd>{row.opener.name} · {row.opener.caption} · SHA-256 {row.opener.hash}</dd>
            <dt>章题底纹</dt><dd>{row.watermark.name} · {row.watermark.caption} · SHA-256 {row.watermark.hash}</dd>
          </dl>
        </li>)}</ul>
        <label><input type="checkbox" checked={confirm} disabled={busy} onChange={event =>
          setConfirm(event.currentTarget.checked)} /> 确认让上述章节同时保留两种图像角色</label>
        {command && <>
          <p>在全部已核对文件所在的同一个本地目录运行。命令先重核每个文件的 SHA-256，再建立新的预览目录；Studio 不执行它。</p>
          <label>同章图像预览命令 <textarea ref={commandField} readOnly value={command} rows={10} spellCheck={false} /></label>
          <button type="button" disabled={busy} onClick={() => void copy()}>复制同章图像预览命令</button>
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
