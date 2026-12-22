import { useEffect, useMemo, useRef, useState } from 'react';
import { buildCodeExamplePowerShell } from '../core/authoredPythonHandoff';
import { CODE_EXAMPLE_STYLES, codeExampleDigest, codeExampleJson, prepareCodeExample, readCodeExampleSource,
  type CodeExampleStyle } from '../core/authoredCodeExampleManifest';

type Source = Awaited<ReturnType<typeof readCodeExampleSource>>;
const unsigned = /^(?:0|[1-9]\d{0,7})$/;
export function StudioAuthoredCodeExample() {
  const [open, setOpen] = useState(false), [source, setSource] = useState<Source>(null);
  const [opener, setOpener] = useState(''), [chapter, setChapter] = useState('');
  const [style, setStyle] = useState<CodeExampleStyle>('literary');
  const [confirmed, setConfirmed] = useState(false), [command, setCommand] = useState(''), [status, setStatus] = useState('');
  const generation = useRef(0);
  useEffect(() => () => { generation.current++; }, []);
  const selection = useMemo(() => source && unsigned.test(opener) && unsigned.test(chapter) ?
    prepareCodeExample(source.rows, source.fences, Number(opener) - 1, Number(chapter)) : null, [source, opener, chapter]);

  function reset() { setConfirmed(false); setCommand(''); setStatus(''); return ++generation.current; }
  async function read(file?: File) {
    const token = reset();
    setSource(null); setOpener(''); setChapter(''); setStyle('literary');
    if (!file) return;
    const result = await readCodeExampleSource(file);
    if (token !== generation.current) return;
    setSource(result);
    if (!result) setStatus('无法核验原稿，请选 4 MiB 以内的 UTF-8 TXT。');
    else if (!result.fences.length) setStatus('没有发现完整的显式代码围栏。');
  }
  async function approve(checked: boolean) {
    const token = reset();
    if (!checked || !selection || !source) return;
    setConfirmed(true);
    try {
      const pin = await codeExampleDigest(new TextEncoder().encode(codeExampleJson(selection.manifest)));
      const preview = buildCodeExamplePowerShell(source.name, source.sha, pin, style);
      if (token !== generation.current) return;
      if (preview) setCommand(preview);
      else throw new Error();
    } catch {
      if (token === generation.current) { setConfirmed(false); setStatus('文件名或摘要无法核验，未生成命令。'); }
    }
  }
  function save() {
    if (!selection || !command || !confirmed) return;
    const url = URL.createObjectURL(new Blob([codeExampleJson(selection.manifest)], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = 'code-example.json'; document.body.append(link);
    try { link.click(); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
  }

  return <section aria-label="代码例清单">
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      void read(); setOpen(!open);
    }}>准备代码例清单</button>
    {open && <>
      <p>选原始 TXT 中的一段完整代码围栏。题签与说明须分别是围栏前后最近的非空原文行。保留代码空行、制表符、缩进和尾随空格；不会执行代码。</p>
      <label>核对原始 TXT <input type="file" name="code-example-source" accept=".txt,text/plain" onChange={event => {
        void read(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {source && source.fences.length > 0 && <>
        <p>{source.name}：找到 {source.fences.length} 个完整围栏。请输入你要选的围栏起始物理行。</p>
        <label>围栏起始行（从 1 开始） <input name="code-example-opener" value={opener} inputMode="numeric" maxLength={8} onChange={event => {
          reset(); setOpener(event.currentTarget.value);
        }} /></label>
        <label>原稿章节编号（首章为 0） <input name="code-example-chapter" value={chapter} inputMode="numeric" maxLength={8} onChange={event => {
          reset(); setChapter(event.currentTarget.value);
        }} /></label>
        <p>Studio 只校验整份原稿中的唯一完整选段，不推断分章。命令还会核对原生分章中是否存在同一题签、代码和说明。</p>
        {opener && chapter && !selection && <p role="status">未能核对唯一完整原文。请检查行号、围栏边界、题签及说明；超长或重复块不会生成清单。</p>}
        {selection && <section aria-label="代码例选段预览">
          <p>原稿第 {selection.span.first + 1}–{selection.span.last + 1} 行，申报章 {selection.manifest.chapter_index}</p>
          <h4>{selection.manifest.caption}</h4>
          <pre style={{ maxHeight: '18rem', overflow: 'auto', whiteSpace: 'pre' }} tabIndex={0}
            aria-label="逐行代码原文"><code>{selection.manifest.code_rows.join('\n') + '\n'}</code></pre>
          <p>{selection.manifest.note}</p>
          <label>代码例预览样式 <select name="code-example-style" value={style} onChange={event => {
            const next = CODE_EXAMPLE_STYLES.find(value => value === event.currentTarget.value);
            if (next) { reset(); setStyle(next); }
          }}><option value="literary">文艺（默认）</option><option value="codefolio">代码例（候选）</option></select></label>
          <label><input type="checkbox" name="code-example-consent" checked={confirmed}
            onChange={event => { void approve(event.currentTarget.checked); }} /> 我已核对原稿、申报章节、完整代码、说明和样式</label>
          {command && <>
            <p>保留下载清单的原名和字节。原稿与清单放在同一文件夹，手动运行命令才会在新目录生成预览。Studio 不改原稿、不发布、不执行书中代码。</p>
            <button type="button" onClick={save}>下载代码例 JSON</button>
            <label>PowerShell 预览命令 <textarea name="code-example-command" readOnly rows={6} value={command}
              onFocus={event => event.currentTarget.select()} /></label>
          </>}
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
