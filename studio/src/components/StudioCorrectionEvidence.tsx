import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import { readStudioCorrectionEvidence, STUDIO_CORRECTION_REPORT_MAX, type StudioCorrectionEvidenceReport } from '../core/studioCorrectionEvidence';

type Current = { current: () => boolean; filename: string; result: StudioCorrectionEvidenceReport };
const labels = {
  partial: '修订明细不完整', reported_complete: '报告标记明细完整（未绑定当前稿件）', unknown: '报告未能证明明细完整',
};
function withheldInfo(count: number | null) {
  return count !== null && count > 0 ? '；报告注明有 ' + count + ' 处未列出' : '';
}

export function StudioCorrectionEvidence() {
  const { busy, captureStudioBuild } = useStudio();
  const [open, setOpen] = useState(false);
  const [proof, setProof] = useState<Current | null>(null);
  const [status,setStatus] = useState('');
  const generation = useRef(0);
  useLayoutEffect(() => () => { generation.current++; }, []);
  const active = proof?.current() ? proof : null;
  const result = active?.result;

  async function read(file?: File) {
    const token = ++generation.current, snapshot = captureStudioBuild();
    const current = () => generation.current === token && snapshot();
    setProof(null); setStatus('');
    if (!file || busy) return;
    if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > STUDIO_CORRECTION_REPORT_MAX) {
      setStatus('请选择 2 MiB 内的 Python 纠错报告 JSON。'); return;
    }
    try {
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      const parsed = readStudioCorrectionEvidence(bytes);
      if (!parsed) {
        setStatus('未识别的报告结构、超限或格式无效。未显示任何修订明细。'); return;
      }
      setProof({ current, filename: file.name, result: parsed });
    } catch { if (current()) setStatus('无法读取所选的本地报告。'); }
  }

  return <section aria-label="Python 纠错报告明细" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={open} onClick={() => {
      generation.current++; setOpen(!open); setProof(null); setStatus('');
    }}>查看 Python 纠错报告明细</button>
    {open && <>
      <p>可读取 Python 导出或预览生成的纠错报告。普通报告没有当前原稿的精确摘要；这里只读，不会定位、应用或覆盖稿件。</p>
      <label>本地 Python 纠错报告 JSON <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { void read(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      {result && <section aria-label="纠错报告证据状态">
        <h3>{labels[result.coverage.state]}</h3>
        <p>{active.filename} · {result.kind === 'pipeline' ? '导出报告' : '纠错预览报告'}{result.title ? ' · ' + result.title : ''}</p>
        {result.coverage.state === 'partial' && <p role="status">部分修改没有可靠地标在原文上{withheldInfo(result.coverage.withheld)}。不要把下列内容当作完整对照；请以实际修订稿为准。</p>}
        {result.coverage.state === 'unknown' && <p>字段缺失或明细不一致，不能从这份报告推断所有修改。</p>}
        <p>报告统计 {result.total} 处；本界面显示 {result.edits.length} 条报告原句与修订。统计或列表为空不代表稿件无错误。</p>
        {result.unshownEdits > 0 && <p>有 {result.unshownEdits} 条报告条目因格式、重复或界面上限未显示；这不等同于报告中未能标回原文的修改数。</p>}
        {!!result.chapters.length && <details><summary>各章明细覆盖</summary>
          <ul>{result.chapters.map(chapter => <li key={chapter.chapter}>
            第 {chapter.chapter + 1} 章 · {chapter.title} · {labels[chapter.state]}{withheldInfo(chapter.withheld)}
            {chapter.count !== null && '；报告列出 ' + chapter.count + ' 处'}
          </li>)}</ul>
          {result.chapterRows > result.chapters.length && <p>未列部分章节：格式不完整、编号重复或超过显示限额。</p>}
        </details>}
        {result.edits.length ? <ol aria-label="报告列出的原句和修订">
          {result.edits.map((row,index) => <li key={index}>
            <span>{row.title || (row.chapter !== null ? '第 ' + (row.chapter + 1) + ' 章' : '预览文本')} · {row.source} · {row.category} · 报告位置 {row.start}–{row.end}</span>
            <p style={{ whiteSpace: 'pre-wrap' }}>原文：<del>{row.original || '（空）'}</del>　修订：<ins>{row.replacement || '（删除）'}</ins></p>
          </li>)}
        </ol> : <p>没有可显示的原句和修订记录。</p>}
      </section>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
