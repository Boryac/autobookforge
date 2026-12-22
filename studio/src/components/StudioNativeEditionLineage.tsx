import { useEffect, useRef, useState, type FormEvent } from 'react';
import { MAX_LINEAGE_RECEIPT_BYTES, prepareNativeEditionLineage, readNativeEditionLineageReceipt,
  type LineageFields } from '../core/studioNativeEditionLineage';

const empty: LineageFields = { directory: '', manifestBlake3: '', editionId: '' };
export function StudioNativeEditionLineage() {
  const [open, setOpen] = useState(false), [fields, setFields] = useState(empty);
  const [preview, setPreview] = useState<ReturnType<typeof prepareNativeEditionLineage>>(null);
  const [receipt, setReceipt] = useState(''), [status, setStatus] = useState('');
  const [result, setResult] = useState<ReturnType<typeof readNativeEditionLineageReceipt>>(null);
  const [reviewStatus, setReviewStatus] = useState('');
  const generation = useRef(0), field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => () => { generation.current++; }, []);
  function reset() {
    generation.current++; setPreview(null); setReceipt(''); setResult(null); setStatus(''); setReviewStatus('');
  }
  function change<K extends keyof LineageFields>(key: K, value: string) {
    reset(); setFields(previous => ({ ...previous,[key]:value }));
  }
  function prepare(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); reset();
    const plan = prepareNativeEditionLineage(fields);
    if (plan) setPreview(plan);
    else setStatus('请填写本机 Windows 绝对目录、Lineage.toml 的 64 位小写十六进制 BLAKE3 和确切的版本 ID。');
  }
  async function copy() {
    if (!preview) return;
    const token = generation.current;
    try {
      await navigator.clipboard.writeText(preview.command);
      if (token === generation.current) setStatus('已复制命令，未执行。');
    } catch {
      if (token === generation.current) {
        field.current?.focus(); field.current?.select(); setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }
  function review() {
    if (!preview) return;
    const checked = readNativeEditionLineageReceipt(receipt,preview.manifestBlake3,preview.editionId);
    setResult(checked);
    setReviewStatus(checked ? '回执格式、所选版本和摘要一致；Studio 未重新读取原稿或验证回执来源。' :
      '回执格式、版本、摘要或谱系声明不匹配。');
  }
  return <section aria-label="本地版本谱系">
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      reset(); setFields(empty); setOpen(!open);
    }}>核对版本谱系</button>
    {open && <form aria-label="准备版本谱系命令" onSubmit={prepare} style={{ overflowWrap: 'anywhere' }}>
      <p>针对已有 Lineage.toml 的项目。请输入独立留存且已核对的 BLAKE3，不要用 SHA-256 代替。</p>
      <label>已有项目绝对目录 <input name="lineage-root" value={fields.directory} maxLength={1024}
        onChange={event => change('directory',event.currentTarget.value)} /></label>
      <label>Lineage.toml 原始文件的 BLAKE3 <input name="lineage-blake3" value={fields.manifestBlake3}
        maxLength={64} spellCheck={false} onChange={event => change('manifestBlake3',event.currentTarget.value)} /></label>
      <label>确切的版本 ID <input name="lineage-edition" value={fields.editionId} maxLength={64} spellCheck={false}
        onChange={event => change('editionId',event.currentTarget.value)} /></label>
      <button type="submit">准备只读谱系命令</button>
      {preview && <>
        <p>范围：<code>{preview.root}</code> · <code>{preview.editionId}</code></p>
        <p>在本机 PowerShell 手动运行下方命令。原生工具只核对声明的根版本到所选版本，打印元数据 JSON；不编辑、归档或推断历史。</p>
        <label>PowerShell 只读谱系命令 <textarea name="lineage-command" ref={field} value={preview.command} readOnly rows={4}
          onFocus={event => event.currentTarget.select()} /></label>
        <button type="button" onClick={() => void copy()}>复制谱系命令</button>
        <label>可选：粘贴命令输出的元数据 JSON（不要粘贴原稿） <textarea name="lineage-receipt" value={receipt}
          maxLength={MAX_LINEAGE_RECEIPT_BYTES} rows={4} onChange={event => {
            setReceipt(event.currentTarget.value); setResult(null); setReviewStatus('');
          }} /></label>
        <button type="button" disabled={!receipt.trim()} onClick={review}>核对本地回执范围</button>
        {reviewStatus && <p role="status">{reviewStatus}</p>}
        {result && <section aria-label="回执中的所选版本链">
          <p>作品 ID：{result.work}；其他未核对分支版本：{result.unchecked}。</p>
          <ol>{result.chain.map(item => <li key={item.id}>{item.id} · 原稿字节数 {item.sourceBytes}</li>)}</ol>
          <p>这不是出版或著作权证明，不显示稿件正文和路径。</p>
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </form>}
  </section>;
}
