import { useId, useMemo, useRef, useState } from 'react';
import { api, isTauri } from '../../ipc';
import { useStudio } from '../../state/store';
import { EditorialProposalPanel, type EditorialScopeState } from './EditorialProposalPanel';

const bytes = new TextEncoder();
let draftSequence = 0;

export function StudioEditorialReview() {
  const { ast, layout, lang } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const control = useId();
  const picker = useRef<HTMLSelectElement>(null);
  const [scopeState, setScopeState] = useState<EditorialScopeState | null>(null);
  const [switchTo, setSwitchTo] = useState<{ draftId: string; index: number } | null>(null);
  const [selection, select] = useState<{ source: number; index: number } | null>(null);
  const chapter = ast?.chapters[Math.min(layout.chapterIdx, Math.max(0, ast.chapters.length - 1))];
  const context = useMemo(() => {
    if (!ast || !chapter) return null;
    const paragraphs: { index: number; start: number; end: number }[] = [];
    let offset = 0;
    for (const [index, block] of chapter.blocks.entries()) {
      const end = offset + bytes.encode(block.text).length;
      if (block.kind === 'paragraph' && block.text.trim() && end - offset <= 128_000) {
        paragraphs.push({ index, start: offset, end });
      }
      offset = end + 2; // Chapter source uses two LF bytes between AST blocks.
      if (end > 2_000_000) return null;
    }
    return { source: ++draftSequence, paragraphs, text: chapter.blocks.map(b => b.text).join('\n\n') };
  }, [ast, chapter]);
  const current = context?.paragraphs.find(p => context.source === selection?.source && p.index === selection.index) ?? context?.paragraphs[0];
  const draftId = context && current ? `studio-${context.source}-${current.index}` : null;
  const guard = scopeState?.draftId === draftId ? scopeState : null;
  const pendingSwitch = switchTo?.draftId === draftId ? switchTo : null;
  function cancelSwitch() {
    setSwitchTo(null);
    picker.current?.focus();
  }

  return <details className="glass-card" style={{ padding: 12, marginBottom: 12 }}>
    <summary>{t('受控编校', 'Controlled editorial review')}</summary>
    {!isTauri() ? <p>{t('本地编校引擎仅在桌面版可用。', 'The local editorial engine is available only in desktop Studio.')}</p>
      : !chapter ? <p>{t('请先打开一份稿件。', 'Open a manuscript first.')}</p>
      : !context || !current ? <p>{t('当前章没有符合长度要求的可编校段落。', 'This chapter has no eligible paragraph within the local review limits.')}</p>
      : <>
        <p>{t('选择当前章的正文段落。引擎仅提出该段的修改建议，结果使用当前章的文本，不包含译文。切换稿件、章节或段落后须重新预览。', 'Choose a body paragraph in the current chapter. Proposals are limited to that paragraph and shown against chapter text without translations. Refresh the preview after changing drafts, chapters, or paragraphs.')}</p>
        <label htmlFor={control}>{t('编校范围', 'Editorial scope')}: {chapter.title}</label>{' '}
        <select ref={picker} id={control} value={current.index} disabled={guard?.busy}
          onChange={e => {
            const index = Number(e.target.value);
            if (guard?.busy || !draftId || index === current.index || !context.paragraphs.some(p => p.index === index)) return;
            if (guard?.canUndo) setSwitchTo({ draftId, index });
            else select({ source: context.source, index });
          }}>
          {context.paragraphs.map(p => <option key={p.index} value={p.index}>
            {t(`内容块 ${p.index + 1}`, `Block ${p.index + 1}`)} · {chapter.blocks[p.index].text.slice(0, 46)}
          </option>)}
        </select>
        {pendingSwitch && <div role="group" aria-label={t('确认切换段落', 'Confirm paragraph switch')}
          onKeyDown={event => { if (event.key === 'Escape') { event.preventDefault(); cancelSwitch(); } }}>
          <p>{t('切换后无法在此撤销当前的内存预览修改。原稿不会改动。',
            'Switching leaves this in-memory review and its undo controls. The manuscript is unchanged.')}</p>
          <button type="button" className="btn-secondary" autoFocus onClick={cancelSwitch}>{t('保留当前段落', 'Keep current paragraph')}</button>{' '}
          <button type="button" className="btn-secondary" disabled={guard?.busy} onClick={() => {
            if (guard?.busy || !context.paragraphs.some(p => p.index === pendingSwitch.index)) return;
            select({ source: context.source, index: pendingSwitch.index });
            cancelSwitch();
          }}>{t('切换段落', 'Switch paragraph')}</button>
        </div>}
        <EditorialProposalPanel
          key={draftId}
          draft={{ id: draftId!, title: chapter.title,
            text: context.text, scope: { start: current.start, end: current.end } }}
          preview={api.editorialPreview}
          approveSelection={api.editorialApproveSelected}
          rollbackLast={api.editorialRollbackLast}
          locale={lang}
          onScopeState={setScopeState}
        />
      </>}
  </details>;
}

