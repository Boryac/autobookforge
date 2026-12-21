import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { BookAst, ChapterDto } from '../types';
import { uniqueChapterIndex, type OutlineEditCommit } from '../state/store';
import { diffText, diffStats } from '../core/diff';
import { reviewPunctuation } from '../core/punctuationReview';
import { reviewEncoding } from '../core/encodingReview';

const DIFF_COST_LIMIT = 1_000_000;
const DIFF_SIDE_LIMIT = 64_000;
const NON_BLANK = /\S/u;

function measureText(chapter: ChapterDto | null, limit: number): number | null {
  let length = 0;
  for (const block of chapter?.blocks ?? []) {
    if (!NON_BLANK.test(block.text)) continue;
    length += block.text.length + (length > 0 ? 1 : 0);
    if (length > limit) return null;
  }
  return length;
}

function joinText(chapter: ChapterDto | null): string {
  const texts: string[] = [];
  for (const block of chapter?.blocks ?? []) {
    if (NON_BLANK.test(block.text)) texts.push(block.text);
  }
  return texts.join('\n');
}

function boundedDiff(original: ChapterDto | null, current: ChapterDto | null) {
  const beforeBlocks = original?.blocks;
  const afterBlocks = current?.blocks;
  if (beforeBlocks && afterBlocks && (beforeBlocks === afterBlocks ||
    (beforeBlocks.length === afterBlocks.length && beforeBlocks.every((block, i) => block.text === afterBlocks[i].text)))) {
    return { parts: [], sameText: true };
  }
  const beforeLength = measureText(original, DIFF_SIDE_LIMIT);
  if (beforeLength === null) return null;
  const afterLimit = Math.min(DIFF_SIDE_LIMIT, Math.floor(DIFF_COST_LIMIT / (beforeLength + 1)) - 1);
  if (measureText(current, afterLimit) === null) return null;
  const before = joinText(original);
  const after = joinText(current);
  return { parts: diffText(before, after), sameText: before === after };
}

const STRUCTURE_BLOCK_LIMIT = 160;
const STRUCTURE_TEXT_LIMIT = 32_000;

function fitsStructureProof(chapter: ChapterDto): boolean {
  if (chapter.blocks.length > STRUCTURE_BLOCK_LIMIT) return false;
  let remaining = STRUCTURE_TEXT_LIMIT - chapter.title.length;
  if (remaining < 0) return false;
  for (const block of chapter.blocks) {
    remaining -= block.text.length;
    if (remaining < 0) return false;
  }
  return true;
}

function ChapterStructure({ chapter, label }: { chapter: ChapterDto; label: string }) {
  return <section aria-label={label} style={{ minWidth: 0, overflowWrap: 'anywhere' }}>
    <h3>{label}：{chapter.title}</h3>
    <ol style={{ whiteSpace: 'pre-wrap' }}>
      {chapter.blocks.map((block, index) => {
        if (block.kind === 'heading') {
          const level = block.level;
          const validLevel = typeof level === 'number' && Number.isInteger(level) && level >= 1 && level <= 6;
          const Tag = validLevel ? (`h${Math.min(6, level + 3)}` as 'h4' | 'h5' | 'h6') : 'p';
          return <li key={index}><small>{validLevel ? `标题 H${level}` : '标题（层级未知）'}</small><Tag>{block.text}</Tag></li>;
        }
        if (block.kind === 'quote') return <li key={index}><small>引文</small><blockquote>{block.text}</blockquote></li>;
        if (block.kind === 'separator') return <li key={index}><small>分隔线</small><hr /></li>;
        return <li key={index}><small>段落</small><p>{block.text}</p></li>;
      })}
    </ol>
  </section>;
}

type PunctuationCandidate = Extract<ReturnType<typeof reviewPunctuation>, { state: 'ready' }>['candidates'][number];

interface PunctuationEditor {
  ast: BookAst;
  captureRevision: () => () => boolean;
  commit: (edit: OutlineEditCommit) => BookAst | null;
}

interface PunctuationPreview {
  sourceAst: BookAst;
  chapter: ChapterDto;
  block: ChapterDto['blocks'][number];
  candidate: PunctuationCandidate;
  current: () => boolean;
}

interface PunctuationUndo {
  sourceAst: BookAst;
  chapterId: string;
  blockIndex: number;
  block: ChapterDto['blocks'][number];
  column: number;
  glyph: string;
  previous: string;
}

function glyphOffset(text: string, column: number, expected: string): number | null {
  let at = 0;
  let i = 1;
  for (const glyph of text) {
    if (i === column) return glyph === expected ? at : null;
    i++;
    at += glyph.length;
  }
  return null;
}

export function DiffViewer({ chapter, originalChapter, punctuationEditor }: {
  chapter?: ChapterDto;
  originalChapter: ChapterDto | null;
  punctuationEditor?: PunctuationEditor;
}) {
  const [structure, setStructure] = useState<{ before: ChapterDto; after: ChapterDto } | null>(null);
  const hasStructurePair = !!chapter && chapter.id.trim() !== '' && !!originalChapter && chapter.id === originalChapter.id;
  const activeStructure = hasStructurePair && structure && structure.before === originalChapter && structure.after === chapter
    ? structure : null;
  useLayoutEffect(() => { setStructure(null); }, [chapter, originalChapter]);

  const [reviewed, setReviewed] = useState<ChapterDto | null>(null);
  const review = useMemo(() => chapter && reviewed === chapter ? reviewPunctuation(chapter) : null, [chapter, reviewed]);
  const [encodingReviewed, setEncodingReviewed] = useState<ChapterDto | null>(null);
  const encodingReview = useMemo(
    () => chapter && encodingReviewed === chapter ? reviewEncoding(chapter) : null,
    [chapter, encodingReviewed],
  );

  const [preview, setPreview] = useState<PunctuationPreview | null>(null);
  const [undo, setUndo] = useState<PunctuationUndo | null>(null);
  const undoRevision = useRef<{ token: PunctuationUndo; current: () => boolean } | null>(null);
  const editAst = punctuationEditor?.ast;
  const editChapterIndex = editAst && chapter ? uniqueChapterIndex(editAst, chapter.id) : -1;
  const editable = editChapterIndex >= 0 && editAst?.chapters[editChapterIndex] === chapter;
  const active = preview && editable && preview.chapter === chapter && preview.sourceAst === editAst ? preview : null;
  const activeUndo = undo && editable && undo.sourceAst === editAst && chapter?.id === undo.chapterId &&
    chapter.blocks[undo.blockIndex] === undo.block ? undo : null;
  useEffect(() => {
    if (preview && !active) setPreview(null);
  }, [preview, active]);
  useLayoutEffect(() => {
    if (!activeUndo || !punctuationEditor) {
      undoRevision.current = null;
      if (undo) setUndo(null);
    } else if (undoRevision.current?.token !== activeUndo) {
      // Capture only after the exact edited AST is visible in the real store.
      undoRevision.current = { token: activeUndo, current: punctuationEditor.captureRevision() };
    } else if (!undoRevision.current.current()) {
      undoRevision.current = null;
      setUndo(null);
    }
  });

  function prepare(candidate: PunctuationCandidate) {
    if (!punctuationEditor || !editable || !chapter) return;
    const block = chapter.blocks[candidate.block - 1];
    if (block?.kind !== 'paragraph' || glyphOffset(block.text, candidate.column, candidate.glyph) === null) return;
    const current = punctuationEditor.captureRevision();
    if (!current()) return;
    setPreview({ sourceAst: punctuationEditor.ast, chapter, block, candidate, current });
  }

  function confirm() {
    setPreview(null);
    if (!active || !punctuationEditor || !active.current()) return;
    const { candidate, block } = active;
    const blockIndex = candidate.block - 1;
    if (active.chapter.blocks[blockIndex] !== block) return;
    const offset = glyphOffset(block.text, candidate.column, candidate.glyph);
    if (offset === null) return;
    const committed = punctuationEditor.commit({
      sourceAst: active.sourceAst,
      chapterId: active.chapter.id,
      blockIndex,
      block,
      text: block.text.slice(0, offset) + candidate.suggested + block.text.slice(offset + candidate.glyph.length),
    });
    if (!committed) return;
    const newBlock = committed.chapters[editChapterIndex]?.blocks[blockIndex];
    if (!newBlock) return;
    setUndo({
      sourceAst: committed, chapterId: active.chapter.id, blockIndex, block: newBlock,
      column: candidate.column, glyph: candidate.suggested, previous: candidate.glyph,
    });
  }

  function undoPunctuation() {
    setUndo(null);
    if (!activeUndo || !punctuationEditor || undoRevision.current?.token !== activeUndo ||
      !undoRevision.current.current()) return;
    const { sourceAst, chapterId, blockIndex, block, column, glyph, previous } = activeUndo;
    const offset = glyphOffset(block.text, column, glyph);
    if (offset === null) return;
    punctuationEditor.commit({
      sourceAst, chapterId, blockIndex, block,
      text: block.text.slice(0, offset) + previous + block.text.slice(offset + glyph.length),
    });
  }

  const diff = useMemo(() => boundedDiff(originalChapter, chapter ?? null), [originalChapter, chapter]);
  const parts = diff?.parts ?? null;
  const stats = useMemo(() => (parts === null ? null : diffStats(parts)), [parts]);

  return (
    <div className="abf-diff">
      <div className="abf-diff-head">
        <span>原文 ↔ 当前</span>
        {stats !== null && (
          <span className="abf-diff-stats">
            <span className="ins">+{stats.insert}</span>
            <span className="del">−{stats.delete}</span>
          </span>
        )}
      </div>
      <div className="abf-diff-legend">
        {hasStructurePair && <button type="button" className="abf-btn tiny" aria-expanded={!!activeStructure}
          onClick={() => setStructure(activeStructure ? null : { before: originalChapter, after: chapter })}>
          {activeStructure ? '关闭结构对照' : '对照章节结构'}
        </button>}
        {parts !== null && (
          <>
            <span className="lg del">删除</span>
            <span className="lg ins">新增</span>
          </>
        )}
        <button type="button" className="abf-btn tiny" onClick={() => setReviewed(chapter ?? null)} disabled={!chapter}>
          {'检查中文标点'}
        </button>
        <button type="button" className="abf-btn tiny" onClick={() => setEncodingReviewed(chapter ?? null)} disabled={!chapter}>
          {'检查编码字符'}
        </button>
      </div>
      {activeStructure && <section aria-label="章节结构对照" className="abf-panel">
        <p>按各稿原有顺序显示内容块，不逐块配对。这不是 EPUB 排版预览。</p>
        {fitsStructureProof(activeStructure.before) && fitsStructureProof(activeStructure.after) ? (
          <div style={{ display: 'grid', gap: 12, gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 16rem), 1fr))' }}>
            <ChapterStructure label="原稿" chapter={activeStructure.before} />
            <ChapterStructure label="当前稿" chapter={activeStructure.after} />
          </div>
        ) : <p role="status">至少一稿超出结构对照范围，不显示部分结果。</p>}
      </section>}
      {review && <section aria-label={'中文标点建议'} className="abf-panel">
        <p>{editable ? '检查和预览不会修改草稿。确认只改这一处。' : '只显示建议，不修改草稿。'}{'有网址或代码标记的段落不参与检查。'}</p>
        {review.state === 'limited' ? <p role="status">{'超出检查范围，不显示部分结果。'}</p>
          : review.candidates.length ? <ol>{review.candidates.map(row => <li key={`${row.block}:${row.column}`}>
            {'第 '}{row.block}{' 块 / 字符 '}{row.column}{' / '}
            <code>{row.glyph}{' → '}{row.suggested}</code>{' / '}{row.context}
            {editable && <button type="button" className="abf-btn tiny" onClick={() => prepare(row)}>预览此处</button>}
          </li>)}</ol> : <p role="status">{'未找到符合检查规则的标点。'}</p>}
      </section>}
      {active && <section aria-label="标点修改预览" className="abf-panel">
        <p>第 {active.candidate.block} 块 / 字符 {active.candidate.column}：<code>{active.candidate.glyph}{' → '}{active.candidate.suggested}</code></p>
        <button type="button" className="abf-btn tiny" onClick={confirm}>确认修改</button>
        <button type="button" className="abf-btn tiny" onClick={() => setPreview(null)}>取消预览</button>
      </section>}
      {activeUndo && <button type="button" className="abf-btn tiny" onClick={undoPunctuation}>
        撤销此处标点修改
      </button>}
      {encodingReview && <section aria-label={'编码字符检查'} className="abf-panel">
        <p>
          {'离线检查本章的 Unicode 替换字符 U+FFFD 和部分 XML 1.0 禁用字符。不把问号当成问题，不修改草稿，也不代表通过 EPUB 验证。'}
          {' '}
          {'Offline advisory for U+FFFD and selected characters forbidden in XML 1.0. Ordinary question marks are ignored; no draft changes or EPUB validation.'}
        </p>
        {encodingReview.state === 'limited' ? <p role="status">{'超出检查范围，不显示部分结果。 No partial results are shown above the review limits.'}</p>
          : encodingReview.findings.length ? <ol>{encodingReview.findings.map(row => <li key={`${row.block}:${row.column}`}>
            {'第 '}{row.block}{' 块 / 码点列 '}{row.column}{' (block '}{row.block}{' / codepoint column '}{row.column}{') / '}
            <code>{row.xmlCodePoint ?? 'U+FFFD'}</code>{' / '}{row.context}
          </li>)}</ol> : <p role="status">{'本章未发现 U+FFFD 或此检查列出的 XML 禁用字符。 No matching characters found in this chapter.'}</p>}
      </section>}
      {chapter && originalChapter && chapter.title !== originalChapter.title && (
        <section aria-label="章节标题改动">
          <p className="abf-hint">
            章节标题：<del>{originalChapter.title}</del> → <ins>{chapter.title}</ins>
          </p>
        </section>
      )}
      {parts === null ? (
        <p role="status" className="abf-hint">{'章节太长，无法安全生成逐字差异'}</p>
      ) : diff?.sameText ? (
        <p className="abf-hint">本章正文暂无改动（仅比较文字）。可在大纲树中编辑正文。</p>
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
