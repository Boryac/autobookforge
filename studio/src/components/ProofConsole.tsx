import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { api } from '../ipc';
import { useStudio } from '../state/store';
import type { ProofPatchDto, ProofLevelName } from '../types';

type Decision = 'accepted' | 'rejected';

const LEVELS: ProofLevelName[] = ['L1', 'L2', 'L3', 'L4'];

/** 精校审校台：逐条/批量采纳补丁，快捷键 j/k 移动、a 采纳、r 驳回。 */
export function ProofConsole() {
  const { ast, setAst, busy, setBusy, setError } = useStudio();
  const [patches, setPatches] = useState<ProofPatchDto[] | null>(null);
  const [decisions, setDecisions] = useState<Record<number, Decision>>({});
  const [levelFilter, setLevelFilter] = useState<Set<ProofLevelName>>(new Set(LEVELS));
  const [kindFilter, setKindFilter] = useState<'all' | 'review' | 'strip'>('all');
  const [protectPoetry, setProtectPoetry] = useState(false);
  const [cursor, setCursor] = useState(0);
  const [scanned, setScanned] = useState<{ scanned: number; protected: number } | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const visible = useMemo(() => {
    if (!patches) return [];
    return patches.filter(
      (p) => levelFilter.has(p.level) && (kindFilter === 'all' || p.kind === kindFilter),
    );
  }, [patches, levelFilter, kindFilter]);

  const proposed = useMemo(() => visible.filter((p) => !decisions[p.id]), [visible, decisions]);
  const acceptedCount = useMemo(
    () => visible.filter((p) => decisions[p.id] === 'accepted').length,
    [visible, decisions],
  );

  const run = useCallback(async () => {
    if (!ast) return;
    setBusy(true);
    setError(null);
    try {
      const dto = await api.proofreadText(ast, {
        levels: 'L1,L2',
        terms: [],
        protect: protectPoetry ? ['poetry', 'code', 'ascii_table'] : ['code', 'ascii_table'],
        enable_l4: false,
      });
      setPatches(dto.patches);
      setDecisions({});
      setCursor(0);
      setScanned({ scanned: dto.scanned_bytes, protected: dto.protected_bytes });
    } catch (e) {
      setError(`精校失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }, [ast, protectPoetry, setBusy, setError]);

  const decide = useCallback(
    (id: number, d: Decision) => setDecisions((prev) => ({ ...prev, [id]: d })),
    [],
  );

  const acceptAll = useCallback(() => {
    setDecisions((prev) => {
      const next = { ...prev };
      proposed.forEach((p) => (next[p.id] = 'accepted'));
      return next;
    });
  }, [proposed]);

  const rejectAll = useCallback(() => {
    setDecisions((prev) => {
      const next = { ...prev };
      proposed.forEach((p) => (next[p.id] = 'rejected'));
      return next;
    });
  }, [proposed]);

  const applyAccepted = useCallback(async () => {
    if (!ast || !patches) return;
    const inputs = patches
      .filter((p) => decisions[p.id] === 'accepted')
      .map((p) => ({
        chapter_index: p.chapter_index,
        block_index: p.block_index,
        block_start: p.block_start,
        original: p.original,
        replacement: p.replacement,
      }));
    if (inputs.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      const res = await api.applyProofPatches(ast, inputs);
      setAst(res.ast);
      // 应用后重跑精校，刷新剩余建议。
      const dto = await api.proofreadText(res.ast, {
        levels: 'L1,L2',
        terms: [],
        protect: protectPoetry ? ['poetry', 'code', 'ascii_table'] : ['code', 'ascii_table'],
        enable_l4: false,
      });
      setPatches(dto.patches);
      setDecisions({});
      setCursor(0);
      setScanned({ scanned: dto.scanned_bytes, protected: dto.protected_bytes });
    } catch (e) {
      setError(`应用补丁失败：${(e as Error).message}`);
    } finally {
      setBusy(false);
    }
  }, [ast, patches, decisions, protectPoetry, setAst, setBusy, setError]);

  // 快捷键：j/k 移动、a 采纳、r 驳回（容器聚焦时生效）。
  const onKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (visible.length === 0) return;
      if (e.key === 'j') {
        e.preventDefault();
        setCursor((c) => Math.min(c + 1, visible.length - 1));
      } else if (e.key === 'k') {
        e.preventDefault();
        setCursor((c) => Math.max(c - 1, 0));
      } else if (e.key === 'a') {
        e.preventDefault();
        const p = visible[cursor];
        if (p) decide(p.id, 'accepted');
      } else if (e.key === 'r') {
        e.preventDefault();
        const p = visible[cursor];
        if (p) decide(p.id, 'rejected');
      }
    },
    [visible, cursor, decide],
  );

  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-idx="${cursor}"]`);
    el?.scrollIntoView({ block: 'nearest' });
  }, [cursor]);

  if (!ast) return null;

  return (
    <div className="abf-proof">
      <div className="abf-proof-head">
        <button className="abf-btn primary" onClick={run} disabled={busy}>
          {busy ? '精校中…' : '运行精校（L1+L2）'}
        </button>
        <label className="abf-proof-opt">
          <input type="checkbox" checked={protectPoetry} onChange={(e) => setProtectPoetry(e.target.checked)} />
          保护区（诗歌/代码/表格）
        </label>
        {patches && (
          <span className="abf-muted">
            {patches.length} 条建议 · 扫描 {scanned?.scanned ?? 0} 字节
            {scanned && scanned.protected > 0 ? ` · 保护区 ${scanned.protected} 字节` : ''}
          </span>
        )}
      </div>

      {patches && patches.length > 0 && (
        <div className="abf-proof-filters">
          {LEVELS.map((lv) => (
            <button
              key={lv}
              className={`abf-chip ${levelFilter.has(lv) ? 'active' : ''}`}
              onClick={() =>
                setLevelFilter((s) => {
                  const n = new Set(s);
                  if (n.has(lv)) n.delete(lv);
                  else n.add(lv);
                  return n;
                })
              }
            >
              {lv}
            </button>
          ))}
          <select value={kindFilter} onChange={(e) => setKindFilter(e.target.value as typeof kindFilter)}>
            <option value="all">全部类型</option>
            <option value="review">替换</option>
            <option value="strip">剥离</option>
          </select>
          <span className="abf-spacer" />
          <button className="abf-btn" onClick={acceptAll} disabled={proposed.length === 0}>
            全部采纳
          </button>
          <button className="abf-btn" onClick={rejectAll} disabled={proposed.length === 0}>
            全部驳回
          </button>
          <button className="abf-btn primary" onClick={applyAccepted} disabled={busy || acceptedCount === 0}>
            应用已采纳（{acceptedCount}）
          </button>
        </div>
      )}

      {patches && (
        <div className="abf-proof-list" ref={listRef} tabIndex={0} onKeyDown={onKeyDown}>
          {visible.length === 0 && <p className="abf-hint">没有匹配当前筛选的建议。</p>}
          {visible.map((p, idx) => {
            const d = decisions[p.id];
            const ch = ast.chapters[p.chapter_index];
            return (
              <div
                key={p.id}
                data-idx={idx}
                className={`abf-patch ${idx === cursor ? 'cursor' : ''} ${d ?? ''} ${d ? 'decided' : ''}`}
                onClick={() => setCursor(idx)}
              >
                <div className="abf-patch-head">
                  <span className={`abf-badge level-${p.level.toLowerCase()}`}>{p.level}</span>
                  <span className="abf-badge">{p.kind === 'strip' ? '剥离' : '替换'}</span>
                  <span className="abf-patch-loc">{ch ? ch.title : `#${p.chapter_index}`} · 块 {p.block_index + 1}</span>
                  <span className="abf-patch-conf">{Math.round(p.confidence * 100)}%</span>
                </div>
                <div className="abf-patch-body">
                  <span className="abf-patch-orig">{p.original}</span>
                  {p.kind === 'review' && p.replacement && (
                    <>
                      <span className="abf-patch-arrow">→</span>
                      <span className="abf-patch-repl">{p.replacement}</span>
                    </>
                  )}
                </div>
                <div className="abf-patch-reason">{p.reason}</div>
                {!d && (
                  <div className="abf-patch-actions">
                    <button className="abf-btn" onClick={(e) => { e.stopPropagation(); decide(p.id, 'accepted'); }}>
                      采纳 <kbd>A</kbd>
                    </button>
                    <button className="abf-btn" onClick={(e) => { e.stopPropagation(); decide(p.id, 'rejected'); }}>
                      驳回 <kbd>R</kbd>
                    </button>
                  </div>
                )}
                {d && <div className="abf-patch-status">{d === 'accepted' ? '已采纳（待应用）' : '已驳回'}</div>}
              </div>
            );
          })}
        </div>
      )}
      {!patches && (
        <p className="abf-hint">
          运行四层漏斗精校引擎（L1 清洗 / L2 词典统计），产出结构化补丁；逐条或批量采纳后写回书稿。
          快捷键：<kbd>j</kbd>/<kbd>k</kbd> 移动，<kbd>a</kbd> 采纳，<kbd>r</kbd> 驳回。
        </p>
      )}
    </div>
  );
}
