import { useState } from 'react';
import type { ChapterDto } from '../../types';

const PART_LENGTH = 2048;

// Paginate by UTF-16 without splitting a surrogate pair or a CRLF.
function boundary(text: string, part: number): number {
  const at = Math.min(part * PART_LENGTH, text.length);
  if (!at || at === text.length) return at;
  const before = text.charCodeAt(at - 1);
  const after = text.charCodeAt(at);
  const surrogatePair = before >= 0xd800 && before <= 0xdbff && after >= 0xdc00 && after <= 0xdfff;
  return surrogatePair || (before === 13 && after === 10) ? at - 1 : at;
}

export function ImportExtractedBlockReader({ chapter, copy, openAtBlock }: {
  chapter: ChapterDto;
  copy: (zh: string, en: string) => string;
  openAtBlock?: number;
}) {
  const initial = openAtBlock !== undefined && chapter.blocks[openAtBlock] ? openAtBlock : 0;
  const [open, setOpen] = useState(openAtBlock !== undefined);
  const [block, setBlock] = useState(initial);
  const [part, setPart] = useState(0);
  const [jump, setJump] = useState(String(initial + 1));
  const total = chapter.blocks.length;
  if (!total) return null;
  const text = open ? chapter.blocks[block].text : '';
  const parts = Math.max(1, Math.ceil(text.length / PART_LENGTH));
  const destination = /^[1-9][0-9]{0,9}$/.test(jump) ? Number(jump) : 0;
  const jumpValid = destination >= 1 && destination <= total;

  function go(index: number) {
    if (index < 0 || index >= total) return;
    setBlock(index);
    setPart(0);
    setJump(String(index + 1));
  }

  return <div>
    <button id="import-extracted-block-toggle" type="button" className="btn-secondary"
      aria-expanded={open} aria-controls="import-extracted-block-reader"
      onClick={() => setOpen(!open)}>{open ? copy('收起逐块核对', 'Close extracted block review') : copy('逐块核对提取文本', 'Review all extracted blocks')}</button>
    <div id="import-extracted-block-reader" hidden={!open}>
      {open && <>
        <p>{copy('这里显示导入后提取的文本，不等同于原文件或原版排版。', 'This shows extracted text, not the original file contents or layout.')}</p>
        <form onSubmit={e => { e.preventDefault(); if (jumpValid) go(destination - 1); }}
          style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
          <label>{copy('跳到原顺序文本块', 'Go to extracted block by source order')}{' '}
            <input id="import-extracted-block-jump" inputMode="numeric" type="text" maxLength={10} size={6}
              value={jump} aria-invalid={!jumpValid} aria-describedby="import-extracted-block-range"
              onChange={e => setJump(e.target.value)} />
          </label>
          <small id="import-extracted-block-range">1–{total}</small>
          <button id="import-extracted-block-go" type="submit" className="btn-secondary" disabled={!jumpValid}>
            {copy('跳转', 'Go')}
          </button>
        </form>
        <div role="group" aria-label={copy('切换文本块', 'Move between blocks')}>
          <button type="button" className="btn-secondary" disabled={block === 0}
            onClick={() => go(block - 1)}>{copy('上一块', 'Previous block')}</button>{' '}
          <button type="button" className="btn-secondary" disabled={block + 1 >= total}
            onClick={() => go(block + 1)}>{copy('下一块', 'Next block')}</button>
        </div>
        <p role="status">{copy(`文本块 ${block + 1} / ${total} · 片段 ${part + 1} / ${parts}`,
          `Block ${block + 1} of ${total} · Section ${part + 1} of ${parts}`)}</p>
        <p id="import-extracted-block-text" style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
          {text ? text.slice(boundary(text, part), boundary(text, part + 1)) : copy('（无正文）', '(no text)')}
        </p>
        {parts > 1 && <div role="group" aria-label={copy('切换此块的片段', 'Move within this block')}>
          <button type="button" className="btn-secondary" disabled={!part}
            onClick={() => setPart(part - 1)}>{copy('上一片段', 'Previous section')}</button>{' '}
          <button id="import-extracted-part-next" type="button" className="btn-secondary" disabled={part + 1 >= parts}
            onClick={() => setPart(part + 1)}>{copy('下一片段', 'Next section')}</button>
        </div>}
      </>}
    </div>
  </div>;
}
