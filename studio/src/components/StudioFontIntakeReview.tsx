import { useEffect, useRef, useState } from 'react';
import { FONT_REVIEW_REPORT_LIMIT, inspectFontPair, readFontRoleEvidence, verifyFontSubset,
  type FontPairEvidence, type FontRoleEvidence } from '../core/studioFontIntakeReview';

const labels = { body: '正文', title: '章题', quote: '引文', note: '注文' };
export function StudioFontIntakeReview() {
  const [open, setOpen] = useState(false), [font, setFont] = useState<File | null>(null), [notice, setNotice] = useState<File | null>(null);
  const [pair, setPair] = useState<FontPairEvidence | null>(null), [roles, setRoles] = useState<FontRoleEvidence[]>([]);
  const [role, setRole] = useState(''), [variant, setVariant] = useState(''), [status, setStatus] = useState('');
  const [reportMessage, setReportMessage] = useState(''), [subsetMessage, setSubsetMessage] = useState('');
  const pairRun = useRef(0), reportRun = useRef(0), subsetRun = useRef(0);
  useEffect(() => () => { pairRun.current++; reportRun.current++; subsetRun.current++; }, []);
  function clearSubset() { subsetRun.current++; setSubsetMessage(''); }
  function clearReport() { reportRun.current++; clearSubset(); setRoles([]); setRole(''); setVariant(''); setReportMessage(''); }
  function clear() { pairRun.current++; clearReport(); setPair(null); setStatus(''); }
  async function verify() {
    if (!font || !notice) return;
    clear();
    const token = pairRun.current;
    const checked = await inspectFontPair(font, notice);
    if (token !== pairRun.current) return;
    setPair(checked);
    setStatus(checked ? '两份选定文件的字节均匹配已记录的同版来源。' : '待核验：字体和许可证必须与同一已记录来源完全匹配。');
  }
  async function readReport(file?: File) {
    clearReport();
    if (!file || !pair) return;
    const token = reportRun.current;
    try {
      if (!file.name.toLowerCase().endsWith('.json') || file.size < 1 || file.size > FONT_REVIEW_REPORT_LIMIT) throw new Error();
      const raw = await file.arrayBuffer();
      if (token !== reportRun.current) return;
      const checked = raw.byteLength === file.size ? readFontRoleEvidence(raw, pair) : null;
      if (!checked) throw new Error();
      setRoles(checked); setReportMessage('报告中有与字体、声明摘要匹配的子集条目；尚未核对实际子集。');
    } catch { if (token === reportRun.current) setReportMessage('待核验：报告格式、角色、子集记录或两份源文件的摘要不匹配。'); }
  }
  const selected = roles.find(item => item.role === role);
  const selectedVariant = selected?.variants.find(item => item.file === variant);
  async function readSubset(file?: File) {
    clearSubset();
    if (!file || !selectedVariant) return;
    const token = subsetRun.current;
    const checked = await verifyFontSubset(file, selectedVariant);
    if (token === subsetRun.current) setSubsetMessage(checked ?
      '选定的子集文件字节与报告一致；未核对它是否实际位于 EPUB 中。' : '待核验：所选子集文件名、大小、文件头或摘要不匹配。');
  }

  return <section aria-label="本地字体与许可证核对" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      clear(); setFont(null); setNotice(null); setOpen(!open);
    }}>核对字体来源与嵌入证据</button>
    {open && <>
      <p>只核对已记录的思源宋体 CN 2.003R 和思源黑体 CN 2.005R 静态 Regular OTF，以及各自同版许可证。不会复制、安装或启用字体。</p>
      <label>原始本地 OTF <input type="file" name="font-intake-source" accept=".otf" onChange={event => {
        clear(); setFont(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = '';
      }} /></label>
      <label>同版 OFL 原文 TXT <input type="file" name="font-intake-notice" accept=".txt,text/plain" onChange={event => {
        clear(); setNotice(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = '';
      }} /></label>
      <button type="button" disabled={!font || !notice} onClick={() => void verify()}>核对来源配对</button>
      {status && <p role="status">{status}</p>}
      {pair && <>
        <dl><dt>已记录的发行版</dt><dd>{pair.pair.label} · {pair.pair.version}</dd>
          <dt>字体 SHA-256</dt><dd><code>{pair.pair.sourceSha}</code></dd>
          <dt>许可证 SHA-256</dt><dd><code>{pair.pair.noticeSha}</code></dd></dl>
        <p>可选：打开已运行的 Python 导出产生的 <code>*_correct_report.json</code>，查看包含明确 notice_evidence 的子集记录。此处的角色只用于查看报告，不会写入字体配置。</p>
        <label>本地字体报告 JSON <input type="file" name="font-intake-report" accept=".json,application/json" onChange={event => {
          void readReport(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
        {reportMessage && <p role="status">{reportMessage}</p>}
        {!!roles.length && <label>查看报告中的字体角色 <select name="font-report-role" value={role} onChange={event => {
          clearSubset(); setVariant(''); setRole(event.currentTarget.value);
        }}><option value="">请选择角色</option>{roles.map(item =>
          <option key={item.role} value={item.role}>{labels[item.role]} · {item.id}</option>)}</select></label>}
        {selected && <>
          <p>报告中的许可证成员：<code>{selected.member}</code></p>
          <label>查看子集条目 <select name="font-report-variant" value={variant} onChange={event => {
            clearSubset(); setVariant(event.currentTarget.value);
          }}><option value="">请选择子集</option>{selected.variants.map(item =>
            <option key={item.file} value={item.file}>{item.file} · {item.bytes} 字节</option>)}</select></label>
        </>}
        {selectedVariant && <>
          <p>报告中的子集 SHA-256：<code>{selectedVariant.sha}</code></p>
          <label>核对单独选定的实际子集文件 <input type="file" name="font-intake-subset" accept=".otf,.woff2" onChange={event => {
            void readSubset(event.currentTarget.files?.[0]); event.currentTarget.value = '';
          }} /></label>
        </>}
        {subsetMessage && <p role="status">{subsetMessage}</p>}
      </>}
      <p>仍待核验：嵌入及再发布权利、整书字形覆盖、EPUB 内容归属、实际阅读器与印刷效果。字节摘要对上不等于发布获批。</p>
    </>}
  </section>;
}
