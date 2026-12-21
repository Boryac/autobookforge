import { useId, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import type { DraftSearchTarget } from '../core/studioDraftSearch';
import { useStudio } from '../state/store';
import { ChapterNotesPreview } from './ChapterNotesPreview';
import type { BookAst, ChapterDto } from '../types';
import { bodyFontSize, DEVICES, DEFAULT_TOGGLES, frameClasses, frameStyle, type ViewToggles } from '../devices';

export function PreviewPane({ selectedChapter, draftTarget }: { selectedChapter?: ChapterDto; draftTarget?: DraftSearchTarget | null }) {
  const { ast } = useStudio();
  const [deviceId, setDeviceId] = useState('kindle');
  const deviceGroup = useId();
  const [toggles, setToggles] = useState<ViewToggles>(DEFAULT_TOGGLES);
  const [noteChoice, setNoteChoice] = useState<{ source: BookAst; chapterId: string } | null>(null);
  // Restoring the original draft can reuse a previously selected AST object.
  useLayoutEffect(() => { setNoteChoice(null); }, [ast]);
  const noteChapters = useMemo(() => {
    if (!ast) return [];
    const counts = new Map<string, number>();
    for (const chapter of ast.chapters) counts.set(chapter.id, (counts.get(chapter.id) ?? 0) + 1);
    return ast.chapters.filter(chapter => chapter.id && counts.get(chapter.id) === 1);
  }, [ast]);
  const noteChapter = noteChoice && noteChoice.source === ast
    ? noteChapters.find(chapter => chapter.id === noteChoice.chapterId) : undefined;

  const device = useMemo(() => DEVICES.find((d) => d.id === deviceId) ?? DEVICES[0], [deviceId]);
  const base = 16;
  const className = frameClasses(device, toggles);
  const style = { ...frameStyle(device), ['--abf-body-size' as string]: `${bodyFontSize(base, toggles)}px` };

  const content = useRef<HTMLElement>(null);
  const candidate = selectedChapter ?? ast?.chapters[0];
  const proseChapter = candidate?.id.trim()
    ? noteChapters.find(chapter => chapter.id === candidate.id)
    : undefined;

  useLayoutEffect(() => {
    if (!draftTarget || draftTarget.source !== ast || !draftTarget.current() || proseChapter?.id !== draftTarget.chapterId) return;
    const block = content.current?.querySelector<HTMLElement>('[data-draft-block-index="'+draftTarget.blockIndex+'"]');
    if (!block) return;
    const previousTabIndex = block.getAttribute('tabindex');
    const clearFocusAid = () => {
      if (previousTabIndex === null) block.removeAttribute('tabindex');
      else block.setAttribute('tabindex', previousTabIndex);
      block.removeAttribute('aria-keyshortcuts');
    };
    const onEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.isComposing || block.ownerDocument.activeElement !== block ||
        !draftTarget.current() || !draftTarget.returnToResult()) return;
      event.preventDefault();
      event.stopPropagation();
    };
    block.tabIndex = -1;
    block.setAttribute('aria-keyshortcuts', 'Escape');
    block.addEventListener('keydown', onEscape);
    block.addEventListener('blur', clearFocusAid, { once: true });
    block.focus({ preventScroll: true });
    block.scrollIntoView?.({ block: 'nearest' });
    return () => {
      block.removeEventListener('keydown', onEscape);
      block.removeEventListener('blur', clearFocusAid);
      clearFocusAid();
    };
  }, [draftTarget, ast, proseChapter]);

  if (!ast) return null;
  return (
    <div className="abf-preview">
      <div className="abf-device-bar">
        <fieldset className="abf-device-tabs">
          <legend>设备预设</legend>
          {DEVICES.map((d) => (
            <label key={d.id} title={d.note}>
              <input
                type="radio"
                name={deviceGroup}
                value={d.id}
                checked={d.id === deviceId}
                onChange={() => setDeviceId(d.id)}
              />
              <span>{d.name}</span>
            </label>
          ))}
        </fieldset>
        <div className="abf-toggles">
          <label>
            <input
              type="checkbox"
              checked={toggles.dark}
              onChange={(e) => setToggles((t) => ({ ...t, dark: e.target.checked }))}
            />
            暗黑
          </label>
          <label>
            <input
              type="checkbox"
              checked={toggles.largeFont}
              onChange={(e) => setToggles((t) => ({ ...t, largeFont: e.target.checked }))}
            />
            超大字号
          </label>
        </div>
      </div>

      {noteChapters.length > 0 && <div style={{ margin: '8px 12px' }}>
        <label>{'选择注释章节'}{' '}
          <select aria-label={'选择注释章节'} value={noteChapter?.id ?? ''}
            onChange={event => setNoteChoice(event.target.value ? { source: ast, chapterId: event.target.value } : null)}>
            <option value="">{'不显示注释'}</option>
            {noteChapters.map(chapter => <option value={chapter.id} key={chapter.id}>{chapter.title}</option>)}
          </select>
        </label>
        {noteChapter && <ChapterNotesPreview chapter={noteChapter} lang="zh" />}
      </div>}

      <div className="abf-frame-scroll">
        <div className={className} style={style as CSSProperties} data-device={device.id}>
          <div className="abf-book">
            <h1 className="abf-book-title">{ast.title}</h1>
            {ast.author && <p className="abf-book-author">{ast.author}</p>}
            {candidate && !proseChapter && (
              <p role="status" className="abf-hint">章节标识缺失或重复，无法预览此章。可在大纲中选择其他章节。</p>
            )}
            {proseChapter && (
              <section ref={content} className="abf-chapter" aria-label="当前章节正文">
                <h2 className="abf-chapter-title">{proseChapter.title}</h2>
                {proseChapter.blocks.map((b, i) => {
                  if (b.kind === 'heading') {
                    const Tag = (`h${Math.min(6, Math.max(3, (b.level ?? 1) + 2))}`) as 'h3';
                    return <Tag key={i} data-draft-block-index={i} className="abf-h">{b.text}</Tag>;
                  }
                  if (b.kind === 'quote') return <blockquote key={i} data-draft-block-index={i} className="abf-quote">{b.text}</blockquote>;
                  if (b.kind === 'separator') return <hr key={i} className="abf-sep" />;
                  return <p key={i} data-draft-block-index={i} className="abf-p">{b.text}</p>;
                })}
              </section>
            )}
          </div>
        </div>
      </div>
      <div className="abf-frame-note">当前章节预览 · {device.name} · {device.width}px · {device.note}。仅供设备尺寸参考，不验证导出 EPUB 的排版方向或成品。</div>
    </div>
  );
}
