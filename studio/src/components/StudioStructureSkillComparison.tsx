import { useLayoutEffect, useRef, useState } from 'react';
import { compareStudioStructureReceipts, readStudioStructureReceipt, STRUCTURE_SKILL_RECEIPT_MAX,
  structureReceiptSourceSha, type StructureReceipt } from '../core/studioAuthorStructureSkills';

const display = (value: string | boolean | undefined) => value === undefined ? '未记录' : String(value);
export function StudioStructureSkillComparison({ source, busy }: { source: File | null; busy: boolean }) {
  const [active, setActive] = useState<{ file: File; sha: string } | null>(null), [status, setStatus] = useState('');
  const [reports, setReports] = useState<Partial<Record<'A' | 'B', { receipt: StructureReceipt | null; message: string }>>>({});
  const [changedOnly, setChangedOnly] = useState(false);
  const generation = useRef(0), requests = useRef({ A: 0, B: 0 });
  useLayoutEffect(() => {
    setActive(null); setStatus(''); setReports({}); setChangedOnly(false);
    return () => { generation.current++; };
  }, [source]);
  const current = active?.file === source ? active : null;

  async function verify() {
    if (!source || busy) return;
    const token = ++generation.current;
    setActive(null); setReports({}); setStatus('正在核对原稿字节…');
    const sha = await structureReceiptSourceSha(source);
    if (token !== generation.current) return;
    if (sha) { setActive({ file: source, sha }); setStatus('已核对所选原稿摘要。'); }
    else setStatus('无法核对。请选择 512 KiB 内、不含 NUL 的 UTF-8 原稿 TXT。');
  }

  async function read(slot: 'A' | 'B', file?: File) {
    if (!current || busy) return;
    const turn = generation.current, sequence = ++requests.current[slot];
    const update = (receipt: StructureReceipt | null, message: string) => {
      if (turn === generation.current && sequence === requests.current[slot]) {
        setReports(previous => ({ ...previous, [slot]: { message, receipt } }));
      }
    };
    update(null, '');
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > STRUCTURE_SKILL_RECEIPT_MAX) {
      update(null, '请选择 4 KiB 内的本地技能回执 JSON。'); return;
    }
    try {
      const raw = await file.arrayBuffer();
      const receipt = raw.byteLength === file.size ? readStudioStructureReceipt(raw, current.sha) : null;
      update(receipt, receipt ? '格式与所选原稿摘要匹配。' : '回执结构、状态或原稿摘要不符，无法比较。');
    } catch { update(null, '无法读取回执。'); }
  }

  const a = current && reports.A?.receipt, b = current && reports.B?.receipt;
  const rows = a && b ? compareStudioStructureReceipts(a, b) : null;
  const differences = rows?.filter(row => row.changed) ?? [];
  return <section aria-label="技能回执 A/B 对比" style={{ overflowWrap: 'anywhere' }}>
    <h4>技能回执 A/B 对比</h4>
    <p>手动运行上方提供的本地 Python 校验，再选两份回执。这里只核对格式、同一原稿摘要和字段差异，不能证明回执来源或发布资格。</p>
    <p>Studio 不调用 MCP、模型或第三方插件，不运行脚本、不应用建议。技能包离线预检是另一项检查，只核对文件与声明，不表示授权或可执行。</p>
    <button type="button" disabled={!source || busy} onClick={() => void verify()}>核对 A/B 原稿字节</button>
    {status && <p role="status">{status}</p>}
    {current && (['A', 'B'] as const).map(slot => <div key={slot}>
      <label>回执 {slot} <input name={'structure-receipt-' + slot} type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { void read(slot, event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      {reports[slot]?.message && <p role="status">{reports[slot]?.message}</p>}
    </div>)}
    {rows && <>
      <p role="status">{differences.length} 项字段不同。{a?.skill !== b?.skill ? '两份回执使用不同技能，不作优劣判断。' : '不自动择优。'}</p>
      <label><input type="checkbox" name="structure-receipt-differences" checked={changedOnly}
        onChange={event => setChangedOnly(event.currentTarget.checked)} /> 只看不同字段</label>
      <table aria-label="回执字段差异">
        <thead><tr><th scope="col">字段</th><th scope="col">A</th><th scope="col">B</th><th scope="col">比较</th></tr></thead>
        <tbody>{(changedOnly ? differences : rows).map(row => <tr key={row.label}><th scope="row">{row.label}</th>
          <td>{display(row.before)}</td><td>{display(row.after)}</td><td>{row.changed ? '不同' : '相同'}</td></tr>)}</tbody>
      </table>
    </>}
  </section>;
}
