import { useEffect, useRef, useState } from 'react';
import { api, isTauri } from '../../ipc';
import type { BookAst } from '../../types';

const MAX_INPUT = 128 * 1024;

type Result = { ast: BookAst; index: number; document: string };

export function ChapterSsmlPreview({ ast, chapterIndex, lang }: { ast: BookAst | null; chapterIndex: number; lang: string }) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [expanded, setExpanded] = useState(false);
  const [result, setResult] = useState<Result | null>(null);
  const [pending, setPending] = useState(false);
  const [copying, setCopying] = useState(false);
  const [notice, setNotice] = useState<'blocked' | 'render' | 'copied' | 'clipboard'>();
  const serial = useRef(0);
  const active = useRef({ ast, chapterIndex });
  active.current = { ast, chapterIndex };
  const chapter = ast?.chapters[chapterIndex];
  const exact = chapter && chapter.id.trim() && ast?.chapters.filter(item => item.id === chapter.id).length === 1;
  const visible = result?.ast === ast && result.index === chapterIndex ? result : null;
  const desktop = isTauri();
  useEffect(() => {
    setResult(null); setNotice(undefined); setPending(false); setCopying(false); setExpanded(false);
    return () => { serial.current++; };
  }, [ast, chapterIndex]);

  function current(request: number, source: BookAst | null, index: number) {
    return serial.current === request && active.current.ast === source && active.current.chapterIndex === index;
  }

  async function render() {
    if (!expanded || !desktop || !exact || !chapter || !ast || pending || copying) return;
    const request = ++serial.current;
    setResult(null);
    setNotice(undefined);
    if (chapter.blocks.length > 2000 || chapter.id.length > 256 || (ast.language?.length ?? 0) > 96) {
      setNotice('blocked'); return;
    }
    const encoder = new TextEncoder();
    let size = encoder.encode(chapter.title.slice(0, MAX_INPUT + 1)).length;
    for (const block of chapter.blocks) {
      if (size + block.text.length > MAX_INPUT) { setNotice('blocked'); return; }
      size += encoder.encode(block.text).length;
    }
    if (size > MAX_INPUT) { setNotice('blocked'); return; }
    setPending(true);
    try {
      const report = await api.previewChapterSsml({
        id: chapter.id, title: chapter.title,
        blocks: chapter.blocks.map(({ kind, level, text }) => ({ kind, level, text })),
      }, ast.language);
      if (!current(request, ast, chapterIndex)) return;
      if (report.chapter_id !== chapter.id || !report.document || report.document.length > 1024 * 1024) {
        setNotice('render');
        return;
      }
      setResult({ ast, index: chapterIndex, document: report.document });
    } catch {
      if (current(request, ast, chapterIndex)) setNotice('render');
    } finally {
      if (current(request, ast, chapterIndex)) setPending(false);
    }
  }

  async function copy() {
    if (!visible || pending || copying) return;
    const request = serial.current;
    setCopying(true);
    setNotice(undefined);
    try {
      if (!navigator.clipboard?.writeText) throw new Error('clipboard unavailable');
      await navigator.clipboard.writeText(visible.document);
      if (current(request, ast, chapterIndex)) setNotice('copied');
    } catch {
      if (current(request, ast, chapterIndex)) setNotice('clipboard');
    } finally {
      if (current(request, ast, chapterIndex)) setCopying(false);
    }
  }

  if (!chapter) return null;
  return <section aria-label={t('本章 SSML 脚本', 'Chapter SSML script')}>
    <button type="button" className="btn-secondary" aria-expanded={expanded} onClick={() => {
      if (expanded) {
        serial.current++;
        setResult(null); setPending(false); setCopying(false); setNotice(undefined);
      }
      setExpanded(!expanded);
    }}>{t('本章 SSML 脚本', 'Chapter SSML script')}</button>
    {expanded && <>
      <p>{t('仅使用当前章节的草稿文字，不含译文。不生成音频，也不联网。', 'Uses the current chapter’s draft text without translations. Does not generate audio or connect to a service.')}</p>
      {!desktop ? <p>{t('原生 SSML 预览仅在桌面 Studio 中可用。', 'Native SSML preview is available in desktop Studio only.')}</p>
        : <button type="button" className="btn-secondary" disabled={!exact || pending || copying} onClick={() => void render()}>
          {t('生成 SSML 预览', 'Generate SSML preview')}
        </button>}
      {pending && <p role="status">{t('正在生成预览。', 'Generating preview.')}</p>}
      {visible && <>
        <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere', maxHeight: 260, overflow: 'auto' }}>{visible.document}</pre>
        <button type="button" className="btn-secondary" disabled={pending || copying} onClick={() => void copy()}>
          {t('复制 SSML', 'Copy SSML')}
        </button>
      </>}
      {notice === 'blocked' && <p role="alert">{t('章节超出预览上限，未传送或截断。', 'The chapter exceeds preview limits. Nothing was sent or truncated.')}</p>}
      {notice === 'render' && <p role="alert">{t('未生成 SSML，请确认本章含可朗读文字。', 'Could not generate SSML. Check that this chapter has speakable text.')}</p>}
      {notice === 'copied' && <p role="status">{t('已复制 SSML。', 'SSML copied.')}</p>}
      {notice === 'clipboard' && <p role="alert">{t('剪贴板不可用，可手动选择文本。', 'Clipboard unavailable. Select the text manually.')}</p>}
    </>}
  </section>;
}
