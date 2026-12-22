import { useEffect, useRef, useState } from 'react';
import { explicitCandidateCommand, verifyExplicitLayoutCandidate, type CandidateInputs, type ExplicitCandidate } from '../core/studioExplicitLayoutCandidate';

const reasonLabel = {
  dominant_verified_structure: '某一类型明确占多数，推荐相应版式',
  mixed_structures_neutral: '结构混合，保留中性版式',
  ambiguous_chapters_neutral: '存在未选入的歧义章，保留中性版式',
};
const kindLabel = {
  interview: '访谈', timeline: '时间线', procedure: '工序', 'system-panel': '系统面板', chat: '对话',
};

export function StudioExplicitLayoutCandidate() {
  const generation = useRef(0), textRef = useRef<HTMLTextAreaElement>(null);
  const [open, setOpen] = useState(false), [busy, setBusy] = useState(false);
  const [inputs, setInputs] = useState<Partial<CandidateInputs>>({});
  const [proof, setProof] = useState<ExplicitCandidate | null>(null), [confirmed, setConfirmed] = useState(false);
  const [status, setStatus] = useState('');
  useEffect(() => () => { generation.current++; }, []);

  function change<K extends keyof CandidateInputs>(field: K, value: CandidateInputs[K] | undefined) {
    generation.current++; setBusy(false); setProof(null); setConfirmed(false); setStatus('');
    setInputs(prev => ({ ...prev, [field]: value }));
  }
  const complete = inputs.source && inputs.receipt && inputs.design && inputs.children &&
    inputs.children.length >= 2 && inputs.children.length <= 12;
  async function verify() {
    if (!complete || busy) return;
    const token = ++generation.current;
    setBusy(true); setProof(null); setConfirmed(false); setStatus('');
    const checked = await verifyExplicitLayoutCandidate(inputs as CandidateInputs, () => token === generation.current);
    if (token !== generation.current) return;
    setBusy(false);
    if (checked) setProof(checked);
    else setStatus('未通过：请检查原始 TXT、回执、主清单和全部匹配的子清单。此入口暂不处理含章首图选择的回执。');
  }
  const command = proof && confirmed ? explicitCandidateCommand(proof) : null;
  async function copy() {
    if (!command) return;
    const token = generation.current;
    try { await navigator.clipboard.writeText(command); if (token === generation.current) setStatus('已复制预览命令，未运行。'); }
    catch {
      if (token !== generation.current) return;
      textRef.current?.focus(); textRef.current?.select(); setStatus('已选中命令，请手动复制。');
    }
  }
  return <section aria-label="核对离线排版候选">
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      generation.current++; setOpen(!open); setBusy(false); setInputs({}); setProof(null); setConfirmed(false); setStatus('');
    }}>核对离线排版候选</button>
    {open && <>
      <p>选择离线工具生成的候选回执及对应本地文件。Studio 只验证字节摘要、清单结构和推荐字段是否一致，不重新运行原生预检或判断审美。</p>
      {([
        ['source','原始 TXT','.txt,text/plain'], ['receipt','候选回执 receipt.json','.json,application/json'],
        ['design','组合主清单 design.json','.json,application/json'],
      ] as const).map(([key,label,accept]) => <label key={key}>{label} <input type="file" accept={accept}
        onChange={event => change(key,event.currentTarget.files?.[0])} /></label>)}
      <label>全部子清单 <input type="file" multiple accept=".json,application/json" onChange={event =>
        change('children',Array.from(event.currentTarget.files ?? []))} /></label>
      <button type="button" disabled={!complete || busy} onClick={() => void verify()}>{busy ? '正在核对…' : '核对候选文件'}</button>
      {proof && <>
        <p>候选版式：{proof.style}。{proof.recommendation ? reasonLabel[proof.recommendation.reason] : '回执为明确指定版式，不含自动推荐。'}</p>
        {proof.recommendation && <ul aria-label="检测到的明确结构数量">{Object.entries(proof.recommendation.counts).map(([kind,count]) =>
          <li key={kind}>{kindLabel[kind as keyof typeof kindLabel]}：{count} 章</li>)}</ul>}
        <p>回执声明原工具已作 dry-run；本地摘要匹配不会证明该声明的来源。出版审批仍由人完成。</p>
        <ul aria-label="候选选入章节">{proof.selected.map(row =>
          <li key={row.index}>{row.index} · {row.title} · {kindLabel[row.kind]}</li>)}</ul>
        <p>未选入的歧义章：{proof.held.length} 个{proof.held.length ? '（零基章号 ' +
          proof.held.slice(0,12).join('、') + (proof.held.length > 12 ? ' 等' : '') + '）' : ''}。</p>
        <label><input type="checkbox" checked={confirmed} onChange={event => {
          setConfirmed(event.currentTarget.checked); setStatus('');
        }} /> 已人工核对候选版式与选章，只生成本地预览命令</label>
      </>}
      {command && <>
        <p>在所有已选文件所在同一目录运行，命令会重新核对 SHA-256，再建立新目录。Studio 不运行命令、不作出版验收。</p>
        <label>候选预览命令 <textarea ref={textRef} rows={10} readOnly value={command} /></label>
        <button type="button" onClick={() => void copy()}>复制候选预览命令</button>
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
