import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { exactStudioChapterWindow } from '../core/compareStudioDraftVersions';
import { MAX_STUDIO_DRAFT_BYTES, parseStudioDraft, type PortableStudioDraft } from '../core/portableStudioDraft';
import { StudioSnapshotMetadata } from './StudioSnapshotMetadata';
import type { BlockDto } from '../types';

const labels: Record<BlockDto['kind'], string> = { heading: '标题', paragraph: '段落', quote: '引文', separator: '分隔' };

export function StudioSnapshotChapterCompare({ first, firstCurrent }: {
  first: PortableStudioDraft; firstCurrent: () => boolean;
}) {
  const latest = useRef(0);
  const [second, setSecond] = useState<PortableStudioDraft | null>(null);
  const [chapter, setChapter] = useState('');
  const [status, setStatus] = useState('');
  useLayoutEffect(() => () => { latest.current++; }, [first, firstCurrent]);
  const matches = useMemo(() => {
    if (!second) return [];
    const earlier = new Set(first.ast.chapters.map(row => row.id));
    return second.ast.chapters.filter(row => earlier.has(row.id));
  }, [first, second]);
  const detail = useMemo(() => second && chapter && firstCurrent()
    ? exactStudioChapterWindow(first.ast, second.ast, chapter) : null, [first, second, chapter, firstCurrent]);

  async function read(file?: File) {
    const token = ++latest.current;
    setSecond(null); setChapter(''); setStatus('');
    if (!file || !firstCurrent()) return;
    try {
      if (file.size > MAX_STUDIO_DRAFT_BYTES) throw new Error('Size limit');
      const buffer = await file.arrayBuffer();
      if (token !== latest.current || !firstCurrent()) return;
      if (buffer.byteLength > MAX_STUDIO_DRAFT_BYTES) throw new Error('Size limit');
      const value = parseStudioDraft(new TextDecoder('utf-8', { fatal: true }).decode(buffer));
      if (token === latest.current && firstCurrent()) setSecond(value);
    } catch {
      if (token === latest.current && firstCurrent()) setStatus('无法读取第二份草稿。请选取有效的本地 Studio JSON 文件。');
    }
  }

  function windowList(blocks: BlockDto[], start: number) {
    return blocks.length ? <ol start={start}>{blocks.map((block, index) => <li key={index}>
      <strong>{labels[block.kind]}{block.kind === 'heading' && block.level != null ? ' H' + block.level : ''}</strong>
      <div style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{block.text}</div>
    </li>)}</ol> : <p>此范围没有内容块。</p>;
  }

  return <section aria-label="两份草稿只读对比">
    <p>快照 A：{first.ast.title}。快照对比不会打开、替换或合并当前稿件。</p>
    <label>选择快照 B <input aria-label="选择快照 B" type="file" accept=".json,application/json"
      onChange={event => { void read(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
    {status && <p role="status">{status}</p>}
    {second && <>
      <p>快照 B：{second.ast.title}</p>
      <StudioSnapshotMetadata before={first.ast} after={second.ast} beforeLabel="快照 A" afterLabel="快照 B" />
      {matches.length ? <label>选择对比章节 <select value={chapter} onChange={event => setChapter(event.currentTarget.value)}>
        <option value="">选择两个快照中标识一致的章节</option>
        {matches.map(row => <option value={row.id} key={row.id}>{row.title || '未命名章节'}</option>)}
      </select></label> : <p>没有相同章节标识，未猜测同名章节的对应关系。</p>}
      {chapter && !detail && <p role="status">当前章节身份不明确，或已超过可比较范围。</p>}
      {detail && <section aria-label="精确章节变化窗口">
        <p>A：{detail.beforeTitle || '未命名章节'} · B：{detail.afterTitle || '未命名章节'}</p>
        <p>前方共同 {detail.unchangedPrefix} 块，末尾共同 {detail.unchangedSuffix} 块。只展示确切不同的中间范围，不猜测对应关系。</p>
        {detail.beforeCount === 0 && detail.afterCount === 0 ? <p>正文内容块一致。</p> :
          detail.before && detail.after ? <>
            <section aria-label="快照 A 变化范围"><h4>快照 A · {detail.beforeCount} 块</h4>{windowList(detail.before, detail.unchangedPrefix + 1)}</section>
            <section aria-label="快照 B 变化范围"><h4>快照 B · {detail.afterCount} 块</h4>{windowList(detail.after, detail.unchangedPrefix + 1)}</section>
          </> : <p>变化范围过大，只显示块数：A {detail.beforeCount}，B {detail.afterCount}。</p>}
      </section>}
    </>}
  </section>;
}
