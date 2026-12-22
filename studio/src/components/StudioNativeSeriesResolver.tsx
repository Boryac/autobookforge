import { useEffect, useRef, useState, type FormEvent } from 'react';
import { prepareNativeSeriesResolver, type SeriesResolverFields } from '../core/studioNativeSeriesResolver';

const empty: SeriesResolverFields = { directory: '', seriesBlake3: '', bookId: '' };
export function StudioNativeSeriesResolver() {
  const [open, setOpen] = useState(false), [fields, setFields] = useState(empty);
  const [preview, setPreview] = useState<ReturnType<typeof prepareNativeSeriesResolver>>(null);
  const [status, setStatus] = useState('');
  const generation = useRef(0), output = useRef<HTMLTextAreaElement>(null);
  useEffect(() => () => { generation.current++; }, []);

  function reset() { generation.current++; setPreview(null); setStatus(''); }
  function change<K extends keyof SeriesResolverFields>(key: K, value: string) {
    reset(); setFields(previous => ({ ...previous, [key]: value }));
  }
  function prepare(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); reset();
    const result = prepareNativeSeriesResolver(fields);
    if (result) setPreview(result);
    else setStatus('请填写 Windows 本地绝对目录、64 位小写十六进制 BLAKE3，以及 Series.toml 中确切的图书 ID。');
  }
  async function copy() {
    if (!preview) return;
    const token = generation.current;
    try {
      await navigator.clipboard.writeText(preview.command);
      if (token === generation.current) setStatus('已复制命令，未执行。');
    } catch {
      if (token === generation.current) {
        output.current?.focus(); output.current?.select(); setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }

  return <section aria-label="本地书系继承" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      reset(); setFields(empty); setOpen(!open);
    }}>解析书系中一本书的配置</button>
    {open && <form aria-label="准备书系解析命令" onSubmit={prepare}>
      <p>针对已有 Series.toml 的本地书系，不会创建书系或批量导出。请输入独立留存、已核对的 BLAKE3 摘要；不要用 SHA-256 代替。</p>
      <label>已有书系的绝对目录 <input name="native-series-root" value={fields.directory} maxLength={1024}
        onChange={event => change('directory', event.currentTarget.value)} /></label>
      <label>Series.toml 原始文件的 BLAKE3 <input name="native-series-blake3" value={fields.seriesBlake3} maxLength={64}
        spellCheck={false} onChange={event => change('seriesBlake3', event.currentTarget.value)} /></label>
      <label>确切的图书 ID <input name="native-series-book" value={fields.bookId} maxLength={64}
        spellCheck={false} onChange={event => change('bookId', event.currentTarget.value)} /></label>
      <button type="submit">准备只读解析命令</button>
      {preview && <>
        <p>所选范围：<code>{preview.root}</code> · <code>{preview.bookId}</code></p>
        <p>在本机 PowerShell 手动运行 <code>abf-series-resolve</code>。工具核对 Series.toml 和对应 Bookfile.toml，只为缺失项补入支持的书系默认值，再打印结果，不编辑任何项目文件。输出中的相对路径仍以所选 Bookfile 的目录为准。</p>
        <label>PowerShell 只读解析命令 <textarea name="native-series-command" readOnly ref={output} rows={4}
          value={preview.command} onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={() => void copy()}>复制只读解析命令</button>
      </>}
      {status && <p role="status">{status}</p>}
    </form>}
  </section>;
}
