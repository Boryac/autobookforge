import { useEffect, useRef, useState } from 'react';
import type { BookAst, ChapterDto } from '../../types';

type Props = { draft: BookAst | null; imported: BookAst | null; chapterIndex: number; lang: string };
type Review = { draft: BookAst; imported: BookAst | null; chapter: ChapterDto; text: string | null };
const MAX_CHARS = 128_000;
const MAX_BLOCKS = 2_000;

function exactChapter(ast: BookAst | null, id: string): ChapterDto | undefined {
  if (!ast || !id.trim()) return undefined;
  let found: ChapterDto | undefined;
  for (const chapter of ast.chapters) {
    if (chapter.id !== id) continue;
    if (found) return undefined;
    found = chapter;
  }
  return found;
}

function chapterText(chapter: ChapterDto): string | null {
  if (chapter.blocks.length > MAX_BLOCKS || chapter.title.length > MAX_CHARS) return null;
  const parts = [chapter.title];
  let size = chapter.title.length;
  for (const block of chapter.blocks) {
    if (!block.text.length) continue;
    size += 2 + block.text.length;
    if (size > MAX_CHARS) return null;
    parts.push(block.text);
  }
  return parts.join('\n\n');
}

export function ChapterTextReview({ draft, imported, chapterIndex, lang }: Props) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [review, setReview] = useState<Review | null>(null);
  const [result, setResult] = useState<{ review: Review; success: boolean } | null>(null);
  const copying = useRef(false);
  const [busy, setBusy] = useState(false);
  const selected = draft?.chapters[chapterIndex];
  const current = selected && exactChapter(draft, selected.id) === selected ? selected : undefined;
  const baseline = current ? exactChapter(imported, current.id) : undefined;
  const active = review && draft === review.draft && imported === review.imported &&
    current && (current === review.chapter || baseline === review.chapter) ? review : null;
  const activeRef = useRef(active);
  activeRef.current = active;
  useEffect(() => {
    setReview(null);
    setResult(null);
  }, [draft, imported, chapterIndex]);

  function open(chapter: ChapterDto) {
    if (!draft || !current || copying.current) return;
    setReview({ draft, imported, chapter, text: chapterText(chapter) });
    setResult(null);
  }

  async function copyText() {
    if (!active || activeRef.current !== active || !active.text?.trim() || copying.current) return;
    copying.current = true;
    setBusy(true);
    try {
      if (!navigator.clipboard?.writeText) throw new Error('clipboard not available');
      await navigator.clipboard.writeText(active.text);
      if (activeRef.current === active) setResult({ review: active, success: true });
    } catch {
      if (activeRef.current === active) setResult({ review: active, success: false });
    } finally {
      copying.current = false;
      setBusy(false);
    }
  }

  if (!selected) return null;
  return <section aria-label={t('当前章节文本', 'Selected chapter text')}>
    <button type="button" className="btn-secondary" disabled={!current || busy} onClick={() => current && open(current)}>
      {t('查看本章草稿文本', 'Review current chapter text')}
    </button>{' '}
    {baseline && baseline !== current && <button type="button" className="btn-secondary" disabled={busy} onClick={() => open(baseline)}>
      {t('查看本章导入文本', 'Review imported chapter text')}
    </button>}
    {!current && <p>{t('章节无法唯一识别，未生成文本。', 'This chapter cannot be identified uniquely.')}</p>}
    {active && <>
      <p>{active.chapter === current ? t('当前草稿', 'Current draft') : t('导入基准', 'Imported baseline')}{' · '}
        {t('仅本章标题和已提取文字，不是原文件或正式导出。不含译文和排版。', 'Selected chapter heading and extracted text only. Not the raw source file or a formal export. Omits translations and styling.')}
      </p>
      {active.text === null ? <p role="status">
        {t('该章超出预览上限，未截断或复制。', 'This chapter exceeds the review limit. Nothing was truncated or copied.')}
      </p> : <>
        <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere', maxHeight: 260, overflow: 'auto' }}>{active.text}</pre>
        <button type="button" className="btn-secondary" disabled={busy || !active.text.trim()} onClick={() => void copyText()}>
          {t('复制已查看的文本', 'Copy reviewed text')}
        </button>{' '}
      </>}
      <button type="button" className="btn-secondary" onClick={() => setReview(null)}>{t('关闭文本预览', 'Close text review')}</button>
      {result && result.review === active && <p role={result.success ? 'status' : 'alert'}>{result.success
        ? t('已复制到剪贴板。', 'Copied to clipboard.')
        : t('无法写入剪贴板。你可以手动选择上面的文本。', 'Clipboard unavailable. You can select the text above manually.')}</p>}
    </>}
  </section>;
}
