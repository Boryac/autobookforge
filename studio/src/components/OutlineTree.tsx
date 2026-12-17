import { useState } from 'react';
import { useStudio } from '../state/store';
import type { BlockDto } from '../types';

const KIND_LABEL: Record<BlockDto['kind'], string> = {
  heading: '标',
  paragraph: '段',
  quote: '引',
  separator: '隔',
};

export function OutlineTree({ selectedId, onSelect }: { selectedId: string | null; onSelect: (id: string) => void }) {
  const { ast, updateBlockText, updateChapterTitle } = useStudio();
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set(ast ? [ast.chapters[0]?.id] : []));
  const [editing, setEditing] = useState<{ chapterId: string; index: number } | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);

  if (!ast) return null;

  function toggle(id: string) {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  return (
    <div className="abf-tree">
      {ast.chapters.map((ch) => {
        const open = expanded.has(ch.id);
        return (
          <div key={ch.id} className={`abf-tree-chapter ${selectedId === ch.id ? 'selected' : ''}`}>
            <div className="abf-tree-row chapter">
              <button className="abf-chevron" onClick={() => toggle(ch.id)} aria-label={open ? '收起' : '展开'}>
                {open ? '▾' : '▸'}
              </button>
              {renaming === ch.id ? (
                <input
                  className="abf-tree-rename"
                  autoFocus
                  defaultValue={ch.title}
                  onBlur={(e) => {
                    updateChapterTitle(ch.id, e.target.value.trim() || ch.title);
                    setRenaming(null);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                  }}
                />
              ) : (
                <button className="abf-tree-title" onClick={() => onSelect(ch.id)} onDoubleClick={() => setRenaming(ch.id)}>
                  {ch.title}
                </button>
              )}
              <span className="abf-tree-count">{ch.blocks.length}</span>
            </div>

            {open && (
              <ul className="abf-tree-blocks">
                {ch.blocks.map((b, i) => {
                  const isEditing = editing?.chapterId === ch.id && editing.index === i;
                  return (
                    <li key={i} className={`abf-tree-block ${isEditing ? 'editing' : ''}`}>
                      <span className={`abf-kind k-${b.kind}`}>{KIND_LABEL[b.kind]}</span>
                      {isEditing ? (
                        <textarea
                          autoFocus
                          className="abf-tree-edit"
                          defaultValue={b.text}
                          rows={Math.min(6, Math.ceil(b.text.length / 24) + 1)}
                          onBlur={(e) => {
                            updateBlockText(ch.id, i, e.target.value);
                            setEditing(null);
                          }}
                        />
                      ) : (
                        <button className="abf-tree-text" onClick={() => { onSelect(ch.id); setEditing({ chapterId: ch.id, index: i }); }} title="点击编辑">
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
