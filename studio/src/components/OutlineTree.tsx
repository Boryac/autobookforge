import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { uniqueChapterIndex, useStudio } from '../state/store';
import type { BlockDto, BookAst } from '../types';

const KIND_LABEL: Record<BlockDto['kind'], string> = {
  heading: '标',
  paragraph: '段',
  quote: '引',
  separator: '隔',
};

type OutlineEdit =
  | { kind: 'title'; chapterId: string; original: string; sourceAst: BookAst }
  | { kind: 'block'; chapterId: string; index: number; block: BlockDto; sourceAst: BookAst };

export function OutlineTree({ selectedId, onSelect }: { selectedId: string | null; onSelect: (id: string) => void }) {
  const { ast, original, commitOutlineEdit } = useStudio();
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(ast ? [ast.chapters[0]?.id] : []));
  const [editing, setEditing] = useState<OutlineEdit | null>(null);
  const chapterCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const chapter of ast?.chapters ?? []) counts.set(chapter.id, (counts.get(chapter.id) ?? 0) + 1);
    return counts;
  }, [ast?.chapters]);
  const tree = useRef<HTMLDivElement>(null);
  const blockFocus = useRef<{ ast: BookAst; chapterIndex: number; blockIndex: number } | null>(null);
  useLayoutEffect(() => {
    const pending = blockFocus.current;
    blockFocus.current = null;
    if (!pending || pending.ast !== ast) return;
    tree.current?.querySelector<HTMLButtonElement>(
      `[data-edit-block="${pending.chapterIndex}:${pending.blockIndex}"]`,
    )?.focus();
  });
  const titleFocus = useRef<{
    sourceAst: BookAst;
    original: BookAst | null;
    chapterIndex: number;
    savedTitle?: string;
  } | null>(null);

  useLayoutEffect(() => {
    const pending = titleFocus.current;
    if (!pending) return;
    titleFocus.current = null;
    if (!ast || original !== pending.original) return;
    const { sourceAst, chapterIndex, savedTitle } = pending;
    const source = sourceAst.chapters[chapterIndex];
    const current = ast.chapters[chapterIndex];
    if (savedTitle === undefined ? ast !== sourceAst
      : !current || current.id !== source.id || current.blocks !== source.blocks || current.title !== savedTitle) return;
    tree.current?.querySelector<HTMLButtonElement>(`[data-rename-row="${chapterIndex}"]`)?.focus();
  });

  if (!ast) return null;

  function toggle(id: string) {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  function startTitle(chapterId: string, title: string) {
    if (!ast || !chapterId.trim() || uniqueChapterIndex(ast, chapterId) < 0) return;
    setEditing({ kind: 'title', chapterId, original: title, sourceAst: ast });
  }

  function finishTitle(value: string | null, restoreFocus: boolean) {
    if (editing?.kind !== 'title') return;
    const { sourceAst, chapterId } = editing;
    const title = value?.trim() || editing.original;
    const changed = title !== editing.original;
    const accepted = !changed || commitOutlineEdit({ sourceAst, chapterId, text: title });
    const chapterIndex = uniqueChapterIndex(sourceAst, chapterId);
    if (restoreFocus && accepted && chapterIndex >= 0) {
      titleFocus.current = { sourceAst, original, chapterIndex, savedTitle: changed ? title : undefined };
    }
    setEditing(null);
  }

  function finishBlock(value: string | null, restoreFocus: boolean) {
    if (editing?.kind !== 'block') return;
    const { sourceAst, chapterId, index, block } = editing;
    const after = value !== null && value !== block.text
      ? commitOutlineEdit({ sourceAst, chapterId, blockIndex: index, block, text: value })
      : sourceAst;
    if (restoreFocus && after) {
      const chapterIndex = uniqueChapterIndex(after, chapterId);
      if (chapterIndex >= 0) blockFocus.current = { ast: after, chapterIndex, blockIndex: index };
    }
    setEditing(null);
  }

  return (
    <div className="abf-tree" ref={tree}>
      {ast.chapters.map((ch, chapterIndex) => {
        if (!ch.id.trim() || chapterCounts.get(ch.id) !== 1) {
          return (
            <div key={`ambiguous:${chapterIndex}`} className="abf-tree-chapter">
              <div className="abf-tree-row chapter">
                <span>{ch.title || '无标题章节'}</span>
                <span className="abf-muted">章节标识缺失或重复，无法选择或编辑。</span>
              </div>
            </div>
          );
        }
        const open = expanded.has(ch.id);
        const isRenaming =
          editing?.kind === 'title' && editing.sourceAst === ast && editing.chapterId === ch.id;
        return (
          <div key={`chapter:${ch.id}`} className={`abf-tree-chapter ${selectedId === ch.id ? 'selected' : ''}`}>
            <div className="abf-tree-row chapter">
              <button className="abf-chevron" onClick={() => toggle(ch.id)} aria-label={open ? '收起' : '展开'}>
                {open ? '▾' : '▸'}
              </button>
              {isRenaming ? (
                <input
                  className="abf-tree-rename"
                  autoFocus
                  aria-label="重命名章节"
                  defaultValue={ch.title}
                  onBlur={() => setEditing(null)}
                  onKeyDown={(e) => {
                    if (e.nativeEvent.isComposing) return;
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      finishTitle(e.currentTarget.value, document.activeElement === e.currentTarget);
                    } else if (e.key === 'Escape') {
                      e.preventDefault();
                      finishTitle(null, document.activeElement === e.currentTarget);
                    }
                  }}
                />
              ) : (
                <button
                  className="abf-tree-title"
                  data-rename-row={chapterIndex}
                  onClick={() => onSelect(ch.id)}
                  aria-keyshortcuts="F2"
                  title="双击或按 F2 重命名章节"
                  onDoubleClick={() => startTitle(ch.id, ch.title)}
                  onKeyDown={event => {
                    if (event.key !== 'F2' || event.nativeEvent.isComposing) return;
                    event.preventDefault();
                    startTitle(ch.id, ch.title);
                  }}
                >
                  {ch.title}
                </button>
              )}
              <span className="abf-tree-count">{ch.blocks.length}</span>
            </div>

            {open && (
              <ul className="abf-tree-blocks">
                {ch.blocks.map((b, i) => {
                  const isEditing =
                    editing?.kind === 'block' &&
                    editing.sourceAst === ast &&
                    editing.chapterId === ch.id &&
                    editing.index === i &&
                    editing.block === b;
                  return (
                    <li key={i} className={`abf-tree-block ${isEditing ? 'editing' : ''}`}>
                      <span className={`abf-kind k-${b.kind}`}>{KIND_LABEL[b.kind]}</span>
                      {isEditing ? (
                        <textarea
                          autoFocus
                          className="abf-tree-edit"
                          aria-label="编辑段落"
                          defaultValue={b.text}
                          rows={Math.min(6, Math.ceil(b.text.length / 24) + 1)}
                          onBlur={() => setEditing(null)}
                          onKeyDown={(e) => {
                            if (e.nativeEvent.isComposing) return;
                            if (e.key === 'Enter' && !e.shiftKey) {
                              e.preventDefault();
                              finishBlock(e.currentTarget.value, document.activeElement === e.currentTarget);
                            } else if (e.key === 'Escape') {
                              e.preventDefault();
                              finishBlock(null, document.activeElement === e.currentTarget);
                            }
                          }}
                        />
                      ) : (
                        <button
                          className="abf-tree-text"
                          data-edit-block={`${chapterIndex}:${i}`}
                          onClick={() => {
                            onSelect(ch.id);
                            setEditing({ kind: 'block', chapterId: ch.id, index: i, block: b, sourceAst: ast });
                          }}
                          title="点击编辑"
                        >
                          {b.text || <em className="abf-muted">（空）</em>}
                        </button>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </div>
        );
      })}
    </div>
  );
}
