import { useState } from 'react';
import { prepareChatManifest, selectStudioChatTurns, type StudioChatManifest, type StudioChatSide } from '../core/authoredChatManifest';

export function StudioAuthoredChat({ lines, current, busy, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; save: (manifest: StudioChatManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [count, setCount] = useState('');
  const [sides, setSides] = useState<(StudioChatSide | '')[]>([]);
  const turns = first !== '' && count !== '' && current() ? selectStudioChatTurns(lines, Number(first), Number(count)) : null;
  const preview = turns ? prepareChatManifest(turns, sides) : null;
  if (lines.length < 4) return <p role="status">对话至少需要 4 行原文：每轮说话者和消息各占一行。</p>;

  return <section aria-label="选择对话原文" style={{ overflowWrap: 'anywhere' }}>
    <p>从已经写好的原文中选 2–8 轮。每轮严格使用相邻两行：第一行是说话者，第二行是消息。不会拆解「说话者：消息」或自动分配左右。</p>
    <label>首位说话者所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setCount(''); setSides([]); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -3).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>对话轮数 <select value={count} disabled={busy || first === ''} onChange={event => {
      if (current()) {
        const value = event.currentTarget.value;
        setCount(value); setSides(Array.from({ length: Number(value) }, () => ''));
      }
    }}>
      <option value="">请选择 2–8 轮</option>
      {[2, 3, 4, 5, 6, 7, 8].filter(turns => first !== '' && Number(first) + turns * 2 <= lines.length)
        .map(turns => <option value={turns} key={turns}>{turns} 轮</option>)}
    </select></label>
    {first && count && !turns && <p role="status">原文序列不唯一、超限或不完整，不能生成清单。</p>}
    {turns && <section aria-label="对话清单预览">
      <p>Python 清单章号（从 0 开始）：0。左右仅控制气泡位置，不改变阅读顺序。</p>
      <ol>{turns.map((turn, index) => <li key={index}>
        <dl style={{ whiteSpace: 'pre-wrap' }}>
          <dt>原文说话者</dt><dd>{turn.speaker}</dd>
          <dt>原文消息</dt><dd>{turn.message}</dd>
        </dl>
        <label>第 {index + 1} 轮气泡位置 <select value={sides[index] ?? ''} disabled={busy} onChange={event => {
          if (!current()) return;
          const value = event.currentTarget.value;
          if (value !== '' && value !== 'left' && value !== 'right') return;
          setSides(sides.map((old, i) => i === index ? value : old));
        }}>
          <option value="">请选择位置</option><option value="left">左侧</option><option value="right">右侧</option>
        </select></label>
      </li>)}</ol>
      {sides.every(Boolean) && !preview && <p role="status">清单超出 16 KiB，不能下载。</p>}
      <p>此处只核对原文，不预览成品；由 CLI 重新核对最终分章。</p>
      <button type="button" disabled={busy || !preview} onClick={() => {
        if (preview && !busy && current()) save(preview);
      }}>下载对话清单 JSON</button>
    </section>}
  </section>;
}
