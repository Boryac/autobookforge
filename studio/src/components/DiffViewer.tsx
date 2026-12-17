import { useMemo } from 'react';
import type { ChapterDto } from '../types';
import { diffText, diffStats } from '../core/diff';
import { useStudio } from '../state/store';

function joinText(ch: ChapterDto | null): string {
  if (!ch) return '';
  return ch.blocks
    .map((b) => b.text)
    .filter((t) => t.trim().length > 0)
    .join('\n');
}

export function DiffViewer({ chapter, originalChapter }: { chapter?: ChapterDto; originalChapter: ChapterDto | null }) {
  const { updateBlockText } = useStudio();

  const before = joinText(originalChapter);
  const after = joinText(chapter ?? null);
  const parts = useMemo(() => diffText(before, after), [before, after]);
  const stats = useMemo(() => diffStats(parts), [parts]);

  function applySampleEdit() {
    if (!chapter) return;
    const idx = chapter.blocks.findIndex((b) => /[,.;:!?]/.test(b.text));
    if (idx >= 0) {
      const fixed = chapter.blocks[idx].text.replace(/([一-鿿])([,.;:!?])/g, (_m, c, p) => {
        const map: Record<string, string> = { ',': '，', '.': '。', ';': '；', ':': '：', '!': '！', '?': '？' };
        return c + (map[p] ?? p);
      });
      updateBlockText(chapter.id, idx, fixed);
    }
  }

  return (
    <div className="abf-diff">
      <div className="abf-diff-head">
        <span>原文 ↔ 当前</span>
        <span className="abf-diff-stats">
          <span className="ins">+{stats.insert}</span>
          <span className="del">−{stats.delete}</span>
        </span>
      </div>
      <div className="abf-diff-legend">
        <span className="lg del">删除</span>
        <span className="lg ins">新增</span>
        <button className="abf-btn tiny" onClick={applySampleEdit} disabled={!chapter}>
          示例修订（半角→全角）
        </button>
      </div>
      {before === after ? (
        <p className="abf-hint">本章暂无改动。在大纲树中编辑正文，或点击「示例修订」体验 Git 风格对照。</p>
      ) : (
        <pre className="abf-diff-body" aria-label="diff 结果">
          {parts.map((p, i) =>
            p.op === 'equal' ? (
              <span key={i}>{p.text}</span>
            ) : p.op === 'delete' ? (
              <del key={i} className="del">{p.text}</del>
            ) : (
              <ins key={i} className="ins">{p.text}</ins>
            ),
          )}
        </pre>
      )}
    </div>
  );
}
