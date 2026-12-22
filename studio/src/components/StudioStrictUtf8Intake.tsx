
import { useRef, useState } from 'react';
import { buildStrictUtf8CandidateCommand, readStrictRawInput, STRICT_CANDIDATE_MAX, STRICT_CODEC_OPTIONS, STRICT_RECEIPT_MAX,
  STRICT_SOURCE_MAX, verifyStrictUtf8Candidate, type StrictIntakeCodec, type StrictRawInput } from '../core/studioStrictUtf8Intake';

type Evidence = { name: string; raw: ArrayBuffer };
export function StudioStrictUtf8Intake({ onReturnToImport }: { onReturnToImport: () => void }) {
  const [open, setOpen] = useState(false), [source, setSource] = useState<StrictRawInput | null>(null);
  const [codec, setCodec] = useState<StrictIntakeCodec | ''>('');
  const [receipt, setReceipt] = useState<Evidence | null>(null), [candidate, setCandidate] = useState<Evidence | null>(null);
  const [verified, setVerified] = useState<Awaited<ReturnType<typeof verifyStrictUtf8Candidate>>>(null);
  const [status, setStatus] = useState('');
  const versions = useRef({ source: 0, receipt: 0, candidate: 0, verify: 0 });
  const command = source && codec ? buildStrictUtf8CandidateCommand(source, codec) : null;
  function clearEvidence() {
    versions.current.receipt++; versions.current.candidate++; versions.current.verify++;
    setReceipt(null); setCandidate(null); setVerified(null); setStatus('');
  }

  async function loadSource(file?: File) {
    const version = ++versions.current.source;
    setSource(null); setCodec(''); clearEvidence();
    if (!file) return;
    try {
      if (!file.size || file.size > STRICT_SOURCE_MAX) throw new Error();
      const raw = await file.arrayBuffer();
      if (version !== versions.current.source) return;
      const result = await readStrictRawInput(file.name, raw);
      if (version !== versions.current.source) return;
      if (!result) throw new Error();
      setSource(result);
    } catch { if (version === versions.current.source) setStatus('请选择 4 MiB 以内的 TXT 或 Markdown 原始文件。'); }
  }

  async function loadEvidence(kind: 'receipt' | 'candidate', file?: File) {
    const version = ++versions.current[kind];
    versions.current.verify++; setVerified(null); setStatus('');
    const save = kind === 'receipt' ? setReceipt : setCandidate;
    save(null);
    if (!file) return;
    try {
      const max = kind === 'receipt' ? STRICT_RECEIPT_MAX : STRICT_CANDIDATE_MAX;
      if (!file.size || file.size > max || (kind === 'receipt' ? file.name !== 'receipt.json' : file.name !== source?.candidateName)) throw new Error();
      const raw = await file.arrayBuffer();
      if (version !== versions.current[kind]) return;
      if (!raw.byteLength || raw.byteLength > max) throw new Error();
      save({ name: file.name, raw });
    } catch { if (version === versions.current[kind]) setStatus('请选择刚生成的原样 receipt.json 和原名的候选文件。'); }
  }

  async function check() {
    const version = ++versions.current.verify;
    setVerified(null); setStatus('');
    if (!source || !codec || !command || !receipt || !candidate) return;
    const result = await verifyStrictUtf8Candidate(source, codec, receipt.raw, candidate.name, candidate.raw);
    if (version !== versions.current.verify) return;
    setVerified(result);
    setStatus(result ? '候选实际字节与回执一致且通过严格 UTF-8 检查。尚未导入。' :
      '候选核对未通过：原稿、所选编码、回执、字节摘要或 UTF-8 签名不符。');
  }

  return <section aria-label="严格 UTF-8 手动导入准备">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) { versions.current.source++; setSource(null); setCodec(''); clearEvidence(); }
      setOpen(!open);
    }}>编码不确定？准备严格 UTF-8 候选</button>
    {open && <>
      <p>请亲自选择原始 TXT 或 Markdown，即使它不是 UTF-8。这里只读取并固定原始字节，Studio 不运行转换，也不修改原文件。</p>
      <label>原始文件 <input name="strict-utf8-source" type="file" accept=".txt,.text,.md,.markdown,text/plain,text/markdown"
        onChange={event => { void loadSource(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      {source && <>
        <p style={{ overflowWrap: 'anywhere' }}>原稿 SHA-256：{source.sha}，{source.size} 字节。
          {source.bom ? ' 检测到 Unicode 签名：' + source.bom.explicit + '。' : source.plainUtf8 ? ' 无签名，原始字节可严格读取为 UTF-8。' :
            ' 无签名，原始字节不能直接按严格 UTF-8 读取。'}</p>
        <label>严格解码方式 <select name="strict-utf8-codec" value={codec} onChange={event => {
          const next = STRICT_CODEC_OPTIONS.find(option => option === event.currentTarget.value) ?? '';
          setCodec(next); clearEvidence();
        }}>
          <option value="">请选择</option>
          {STRICT_CODEC_OPTIONS.map(item => <option key={item} value={item}>{item === 'auto' ? '严格自动（仅 BOM 或有效 UTF-8）' : item}</option>)}
        </select></label>
      </>}
      {codec && !command && <p>原稿文件名、Unicode 签名或内容不符合此严格解码方式。未提供转换命令。</p>}
      {source && command && <>
        <p>在已配置 AutoBookForge 的项目根目录手动运行。输出到新目录，目录若已存在会拒绝。工具不覆盖原件。</p>
        <label>生成候选的本地命令 <textarea name="strict-utf8-command" readOnly rows={3} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>生成的原样回执 <input name="strict-utf8-receipt" type="file" accept=".json,application/json"
          onChange={event => { void loadEvidence('receipt', event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
        <label>实际候选 {source.candidateName} <input name="strict-utf8-candidate" type="file" accept=".txt,.md,text/plain,text/markdown"
          onChange={event => { void loadEvidence('candidate', event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
        <button type="button" onClick={() => void check()} disabled={!receipt || !candidate}>核验候选字节与回执</button>
      </>}
      {verified && <>
        <p style={{ overflowWrap: 'anywhere' }}>回执记录原稿编码：{verified.encoding}；候选 SHA-256：{verified.sha}。
          {verified.preservesAuthoredFeff ? ' 保留作者文本开头的 U+FEFF。' : ''}</p>
        <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{verified.excerpt}{verified.clipped ? '…' : ''}</pre>
        <p>这里只核对实际候选的 UTF-8 字节及回执，不证明旧编码一定选对，也不替代分章排版预览。确认文字正确后，填入候选实际保存路径。</p>
        <button type="button" onClick={onReturnToImport}>前往常规导入候选</button>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
