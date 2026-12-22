import { useEffect, useRef, useState } from 'react';
import { GOLD_PACKET_MAX, GOLD_SOURCE_MAX, matchesGoldReviewSource, readGoldReviewPacket, type GoldReviewPacket } from '../core/studioGoldReviewPacket';

const labels = {
  punctuation: '成对标点', numbering: '结构编号', chapter_balance: '章节均衡',
  rule: '规则修订', cleaner_fidelity: '清理保真', repetition: '连续重复段落', terminology: '术语变体',
};
const units = {
  punctuation: '列出的发现', numbering: '列出的发现', chapter_balance: '列出的建议',
  rule: '列出的候选', cleaner_fidelity: '变化区间', repetition: '列出的发现', terminology: '命中的变体（不是出现次数）',
};
const states = { collected: '已采集', not_assessed: '未能评估', not_requested: '未请求' };

export function StudioGoldReviewPacket() {
  const [open, setOpen] = useState(false);
  const [packet, setPacket] = useState<GoldReviewPacket | null>(null);
  const [status, setStatus] = useState('');
  const [source, setSource] = useState('未核对原稿');
  const generation = useRef(0);
  useEffect(() => () => { generation.current++; }, []);

  async function readPacket(file: File | undefined) {
    const token = ++generation.current;
    setPacket(null); setStatus(''); setSource('未核对原稿');
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > GOLD_PACKET_MAX) {
      setStatus('请选择不超过 2 MiB 的本地金牌精校 JSON。'); return;
    }
    try {
      const result = readGoldReviewPacket(await file.arrayBuffer());
      if (token !== generation.current) return;
      if (result) setPacket(result);
      else setStatus('报告结构或覆盖状态无效，未读取报告。');
    } catch { if (token === generation.current) setStatus('无法读取本地报告。'); }
  }

  async function checkSource(file: File | undefined) {
    const token = ++generation.current;
    setSource('未核对原稿');
    if (!file || !packet) return;
    if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > GOLD_SOURCE_MAX) {
      setSource('请选择不超过 4 MiB 的本地原始 TXT。'); return;
    }
    if (file.size !== packet.sourceBytes) { setSource('所选 TXT 与报告原始字节不匹配'); return; }
    try {
      const same = await matchesGoldReviewSource(await file.arrayBuffer(), packet);
      if (token === generation.current) setSource(same ? '所选 TXT 原始字节与报告摘要一致' : '所选 TXT 与报告原始字节不匹配');
    } catch { if (token === generation.current) setSource('无法核对所选 TXT 的摘要。'); }
  }

  const held = packet?.checks.filter(check => check.held) ?? [];
  return <section aria-label="本地金牌精校报告">
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      generation.current++; setOpen(!open); setPacket(null); setStatus(''); setSource('未核对原稿');
    }}>查看本地金牌精校报告</button>
    {open && <>
      <p>读取离线工具已生成的七项检查报告。仅供人工复核，不应用修订，也不代表出版验收通过。</p>
      <label>金牌精校 JSON <input type="file" accept=".json,application/json" onChange={event => {
        void readPacket(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {status && <p role="status">{status}</p>}
      {packet && <>
        <label>核对原始 TXT（可选） <input type="file" accept=".txt,text/plain" onChange={event => {
          void checkSource(event.currentTarget.files?.[0]); event.currentTarget.value = '';
        }} /></label>
        <p role="status">{source}</p>
        <p>核对仅比较本地所选文件与报告，不验证报告作者，也不等同于核对编辑器中的稿件。</p>
        <p>{held.length ? '报告标记覆盖受限：' + held.map(item => labels[item.key]).join('、') : '报告未列出覆盖受限项；未请求项不计入覆盖。'}</p>
        <ul aria-label="七项检查状态">{packet.checks.map(item => <li key={item.key}>
          {labels[item.key]}：{states[item.state]}{item.held ? ' · 覆盖受限' : ''}
          {item.count !== null ? ' · ' + units[item.key] + ' ' + item.count + ' 条' : ''}
        </li>)}</ul>
      </>}
    </>}
  </section>;
}
