import { useMemo } from 'react';
import type { BookAst } from '../../types';
import { previewImportNoteReview, type AtxNoteReview, type NoteLocator } from '../../core/importNoteReview';

export function ImportNoteReviewPanel({ book, report, copy, locate }: {
  book: BookAst; report: AtxNoteReview | null;
  copy: (zh: string, en: string) => string;
  locate: (position: NoteLocator) => void;
}) {
  const result = useMemo(() => previewImportNoteReview(book, report), [book, report]);
  return <details open style={{ margin: '10px 0' }}>
    <summary>{copy('\u6ce8\u91ca\u5f15\u7528\u6838\u5bf9\uff08\u53ea\u8bfb\uff09', 'Numeric note review (read-only)')}</summary>
    {!result ? <p>{copy('\u6682\u65e0\u53ef\u9760\u7684\u6ce8\u91ca\u6838\u5bf9\u7ed3\u679c\u3002', 'Note review is unavailable for this import.')}</p> : <>
      <p>{copy(`\u5df2\u6838\u5bf9 ${result.checkedChapters} / ${book.chapters.length} \u7ae0\uff0c\u53d1\u73b0 ${result.unresolved} \u5904\u672a\u89e3\u6790\u7684\u6570\u5b57\u6ce8\u91ca\u5f15\u7528\u3002`,
        `Checked ${result.checkedChapters} of ${book.chapters.length} chapters; found ${result.unresolved} unresolved numeric note references.`)}</p>
      {result.partial && <p>{copy('\u6838\u5bf9\u672a\u8986\u76d6\u5168\u90e8\u5185\u5bb9\uff0c\u4e0d\u80fd\u636e\u6b64\u5224\u65ad\u6ca1\u6709\u95ee\u9898\u3002', 'Review coverage is incomplete; missing observations do not mean there are no issues.')}</p>}
      {result.unresolved > result.locators.length && <p>{copy('\u4ec5\u5217\u51fa\u80fd\u7cbe\u786e\u5b9a\u4f4d\u7684\u90e8\u5206\u5f15\u7528\u3002', 'Only a bounded set of references with exact locations is shown.')}</p>}
      {!!result.locators.length && <ul>{result.locators.map(position =>
        <li key={`${position.sourceChapterIndex}:${position.blockIndex}:${position.byteStart}`}>
          <button type="button" className="btn-secondary" aria-controls="import-chapter-preview" onClick={() => locate(position)}>
            {copy(`\u539f\u987a\u5e8f\u7b2c ${position.sourceChapterIndex + 1} \u7ae0\uff0c\u6587\u672c\u5757 ${position.blockIndex + 1}\uff1a\u6ce8 ${position.noteId}`,
              `Source chapter ${position.sourceChapterIndex + 1}, block ${position.blockIndex + 1}: note ${position.noteId}`)}
          </button>
        </li>)}</ul>}
      {result.duplicates.state === 'held' && <p role="status">{copy(
        '无法核对重复定义的位置；未显示该项结果。', 'Duplicate definition evidence could not be verified; no duplicate locations are shown.',
      )}</p>}
      {result.duplicates.state === 'ready' && <section aria-label={copy('重复编号的注释定义', 'Repeated note definitions')}>
        <p>{copy(`报告记录 ${result.duplicates.count} 处重复编号的注释定义。`,
          `Report lists ${result.duplicates.count} repeated numeric note definitions.`)}</p>
        {(result.duplicates.partial || result.duplicates.count > result.duplicates.rows.length) && <p>{copy(
          '只显示已核对的有限位置，不代表完整覆盖。', 'Only bounded verified locations are shown; coverage may be incomplete.',
        )}</p>}
        {result.duplicates.rows.length > 0 && <ul>{result.duplicates.rows.map(row =>
          <li key={`${row.sourceChapterIndex}:${row.repeatBlockIndex}`}>
            <code>{row.marker}</code>{' '}{copy(
              `原顺序第 ${row.sourceChapterIndex + 1} 章：首次定义在第 ${row.firstBlockIndex + 1} 块，重复定义在第 ${row.repeatBlockIndex + 1} 块。`,
              `Source chapter ${row.sourceChapterIndex + 1}: first definition in block ${row.firstBlockIndex + 1}; repeat in block ${row.repeatBlockIndex + 1}.`,
            )}
          </li>)}</ul>}
      </section>}
    </>}
    <p>{copy('\u4ec5\u68c0\u67e5\u63d0\u53d6\u6587\u672c\u4e2d\u7684\u6570\u5b57\u6ce8\u91ca\u6807\u8bb0\uff0c\u4e0d\u4fee\u6539\u539f\u6587\u6216\u94fe\u63a5\u3002',
      'Checks numeric markers in extracted text only. The manuscript and links are not changed.')}</p>
  </details>;
}