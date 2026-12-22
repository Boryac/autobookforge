import { useState } from 'react';
import { prepareInterviewManifest, type StudioInterviewManifest } from '../core/authoredInterviewManifest';

export function StudioAuthoredInterview({ lines, current, busy, chapterTitle, chapterIndex = 0, save }: {
  lines: readonly string[]; current: () => boolean; busy: boolean; chapterTitle: string; chapterIndex?: number;
  save: (manifest: StudioInterviewManifest) => void;
}) {
  const [first, setFirst] = useState('');
  const [groups, setGroups] = useState('');
  const [counts, setCounts] = useState<string[]>([]);
  const chosen = first !== '' && counts.length === Number(groups) && counts.length >= 2 && counts.every(Boolean);
  const preview = chosen && current() ? prepareInterviewManifest(lines, Number(first), counts.map(Number), chapterIndex) : null;
  if (lines.length < 4) return <p role="status">访谈至少需要两组问答，共 4 行非空原文。</p>;

  return <section aria-label="选择访谈原文" style={{ overflowWrap: 'anywhere' }}>
    <p>选择第一个问题、问答组数，再逐组指定回答占用的原文行数。不会识别问号、推断人物或补写文字。</p>
    <p>这是组合版式的子清单，不是独立 CLI 参数。它只指向当前章；完整书稿中的对应章须精确匹配。父清单 design.json 还需在其他章节指定另一种版式。</p>
    <label>首个问题所在行 <select value={first} disabled={busy} onChange={event => {
      if (current()) { setFirst(event.currentTarget.value); setGroups(''); setCounts([]); }
    }}>
      <option value="">请选择起始行</option>
      {lines.slice(0, -3).map((line, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{Array.from(line.slice(0, 60)).slice(0, 28).join('')}</option>)}
    </select></label>
    <label>访谈问答组数 <select value={groups} disabled={busy || first === ''} onChange={event => {
      if (current()) {
        const selected = event.currentTarget.value;
        setGroups(selected); setCounts(Array.from({ length: Number(selected) }, () => ''));
      }
    }}>
      <option value="">请选择 2–4 组</option>
      {[2, 3, 4].filter(total => first !== '' && Number(first) + total * 2 <= lines.length)
        .map(total => <option value={total} key={total}>{total} 组问答</option>)}
    </select></label>
    {counts.map((count, index) => {
      if (!counts.slice(0, index).every(Boolean)) return null;
      const question = counts.slice(0, index).reduce((i, answerCount) => i + Number(answerCount) + 1, Number(first));
      const remaining = counts.length - index - 1;
      return <div key={index}>
        <p style={{ whiteSpace: 'pre-wrap' }}>第 {index + 1} 题（第 {question + 1} 行）：{lines[question]}</p>
        <label>第 {index + 1} 题回答行数 <select value={count} disabled={busy} onChange={event => {
          if (!current()) return;
          const value = event.currentTarget.value;
          setCounts(counts.map((previous, position) => position < index ? previous : position === index ? value : ''));
        }}>
          <option value="">请选择 1–3 行</option>
          {[1, 2, 3].filter(length => question + length + 1 + remaining * 2 <= lines.length)
            .map(length => <option key={length} value={length}>{length} 行回答</option>)}
        </select></label>
      </div>;
    })}
    {chosen && !preview && <p role="status">问题或选段重复、超限或答复不完整，不能下载清单。</p>}
    {preview && <section aria-label="访谈清单预览" style={{ whiteSpace: 'pre-wrap' }}>
      <dl><dt>Studio 当前章节</dt><dd>{chapterTitle || '无标题章节'}</dd>
        <dt>Python 清单章号（从 0 开始）</dt><dd>{preview.chapter_index}</dd>
        {preview.exchanges.map(exchange => <div key={exchange.question}>
          <dt>{exchange.question}</dt><dd>{exchange.answer.map((line, index) => <p key={index}>{line}</p>)}</dd>
        </div>)}</dl>
      <button type="button" disabled={busy} onClick={() => { if (!busy && current()) save(preview); }}>下载访谈子清单 JSON</button>
    </section>}
  </section>;
}
