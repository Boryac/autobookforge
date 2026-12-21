import { useLayoutEffect, useRef, useState, type FormEvent } from 'react';
import { searchStudioDraft, MAX_DRAFT_QUERY, type DraftSearchResults, type DraftSearchTarget } from '../core/studioDraftSearch';
import type { BookAst } from '../types';

type Run = { source: BookAst; current: () => boolean; results: DraftSearchResults };

function focusResult(button: HTMLButtonElement, current: () => boolean) {
  return () => {
    if (!button.isConnected || !current()) return false;
    button.focus();
    return button.ownerDocument.activeElement === button;
  };
}

export function DraftSearch({ source, captureRevision, onSelect }: {
  source: BookAst;
  captureRevision: () => () => boolean;
  onSelect: (target: DraftSearchTarget) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const runRevision = useRef(0);
  const [run, setRun] = useState<Run | null>(null);
  useLayoutEffect(() => {
    setRun(null);
    return () => { runRevision.current++; };
  }, [source]);
  const currentRun = run?.source === source && run.current() ? run : null;
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const revision = ++runRevision.current;
    const value = input.current?.value ?? '';
    if (!value.trim() || value.length > MAX_DRAFT_QUERY) { setRun(null); return; }
    const workspaceCurrent = captureRevision();
    const current = () => runRevision.current === revision && workspaceCurrent();
    const results = searchStudioDraft(source, value);
    if (current()) setRun({ source, current, results });
  }

  return <form aria-label="查找当前书稿" className="abf-draft-search" onSubmit={submit}>
    <label>查找当前书稿 <input type="search" ref={input} maxLength={MAX_DRAFT_QUERY}
      required onInput={() => { runRevision.current++; setRun(null); }} /></label>
    <button className="abf-btn" type="submit">查找</button>
    <p role="status" className="abf-hint">{currentRun
      ? '找到 ' + currentRun.results.hits.length + ' 个命中块。' +
        (currentRun.results.limited ? '已到扫描或结果上限；未显示不代表全文没有匹配。' : '')
      : '按原文查找，只定位，不修改。'}
    </p>
    {currentRun && <ol className="abf-draft-search-results">
      {currentRun.results.hits.map(hit => <li key={JSON.stringify([hit.chapterId, hit.blockIndex])}>
        <button className="abf-btn" type="button" onClick={event => {
          const current = currentRun.current;
          if (current()) onSelect({
            ...hit, source, current, returnToResult: focusResult(event.currentTarget, current),
          });
        }}>{hit.chapterTitle} · 第 {hit.blockIndex + 1} 块：{hit.snippet}</button>
      </li>)}
    </ol>}
  </form>;
}
