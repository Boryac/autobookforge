// 模块 4：四层校对与差异审阅。上下文 = 层级过滤 + 补丁队列；画布 = 双栏 Diff（真实引擎补丁）+ 采纳印章。
import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useStudio, type ProofItem, type ProofStatus } from '../../state/store';
import { ReviewQueueControls } from './ReviewQueueControls';
import { StudioEditorialReview } from './StudioEditorialReview';
import { ProofReviewPackageButton } from './ProofReviewPackageButton';
import { byteLength, byteOffset } from '../../core/text';
import { replayClass } from '../fx';
import { Check, Skip, X } from '../icons';
import { isTauri } from '../../ipc';
import { MAX_PROOF_TERMS, normalizeProofTerm } from '../../core/proofTerms';
import { stagger } from '../stagger';
import type { I18nKey } from '../../i18n';
import type { BookAst, ProofLevelName } from '../../types';

const LAYERS: Array<{ key: ProofLevelName; label: I18nKey }> = [
  { key: 'L1', label: 'prf_l1' },
  { key: 'L2', label: 'prf_l2' },
  { key: 'L3', label: 'prf_l3' },
  { key: 'L4', label: 'prf_l4' },
];

const STATUS_KEY: Record<ProofStatus, I18nKey> = {
  Proposed: 'prf_status_proposed',
  Approved: 'prf_status_approved',
  Rejected: 'prf_status_rejected',
};

const statusColor = (s: ProofStatus) => (s === 'Approved' ? 'var(--emerald)' : s === 'Rejected' ? 'var(--slate)' : 'var(--vermilion)');

function currentProofStart(ast: BookAst | null, item: ProofItem): number | null {
  const chapter = ast?.chapters[item.patch.chapter_index];
  return chapter?.id && chapter.id === item.sourceChapterId &&
    chapter.blocks[item.patch.block_index]?.text === item.src ? exactStart(item) : null;
}

interface ReviewRange { item: ProofItem; start: number; end: number }
type BatchGuard =
  | { kind: 'ready' | 'empty' | 'invalid' }
  | { kind: 'overlap'; pair: readonly [ReviewRange, ReviewRange] };

function batchGuard(ast: BookAst | null, proof: readonly ProofItem[]): BatchGuard {
  const ranges: ReviewRange[] = [];
  for (const item of proof) {
    if (item.status !== 'Proposed' || (item.layer !== 'L1' && item.layer !== 'L2')) continue;
    if (currentProofStart(ast, item) === null) return { kind: 'invalid' };
    const { block_start, original } = item.patch;
    ranges.push({ item, start: block_start, end: block_start + byteLength(original) });
  }
  if (!ranges.length) return { kind: 'empty' };
  ranges.sort((a, b) => a.item.patch.chapter_index - b.item.patch.chapter_index ||
    a.item.patch.block_index - b.item.patch.block_index || a.start - b.start ||
    a.end - b.end || a.item.id - b.item.id);
  for (let i = 1; i < ranges.length; i++) {
    const [first, second] = [ranges[i - 1], ranges[i]];
    if (first.item.patch.chapter_index === second.item.patch.chapter_index &&
        first.item.patch.block_index === second.item.patch.block_index && second.start < first.end) {
      return { kind: 'overlap', pair: [first, second] };
    }
  }
  return { kind: 'ready' };
}

function uniqueRows(pair: readonly ReviewRange[], proof: readonly ProofItem[]) {
  return pair.every(({ item }) => proof.includes(item) && proof.filter(row => row.id === item.id).length === 1);
}

function ProofBatchButton({ primary = false }: { primary?: boolean }) {
  const { ast, proof, lang, t, acceptL12, proofSelectedId, setProofSelectedId } = useStudio();
  const hint = useId();
  const guard = useMemo(() => batchGuard(ast, proof), [ast, proof]);
  const latest = useRef({ ast, proof, guard });
  latest.current = { ast, proof, guard };
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const reason = guard.kind === 'overlap'
    ? copy('部分待审 L1–L2 改动重叠。请逐条审核或重新校对。', 'Some pending L1–L2 edits overlap. Review them individually or rescan.')
    : guard.kind === 'invalid'
      ? copy('有待审 L1–L2 改动无法定位到原文。请审核该项或重新校对。', 'A pending L1–L2 edit has no exact source location. Review it or rescan.')
      : null;
  const pair = !primary && guard.kind === 'overlap' ? guard.pair : null;
  const chapter = pair && ast?.chapters[pair[0].item.patch.chapter_index];
  function inspect(range: ReviewRange) {
    const current = latest.current;
    if (current.guard.kind !== 'overlap' || !current.guard.pair.some(row => row.item === range.item) ||
        !uniqueRows(current.guard.pair, current.proof) || currentProofStart(current.ast, range.item) === null) return;
    setProofSelectedId(range.item.id);
  }
  return <div style={primary ? { flex: 1, fontSize: 11.5 } : undefined}>
    <button className={primary ? 'btn-obsidian' : 'btn-secondary'}
      style={primary ? { width: '100%', fontSize: 'inherit' } : undefined}
      disabled={guard.kind !== 'ready'} aria-describedby={reason ? hint : undefined}
      onClick={() => { if (latest.current.guard.kind === 'ready') void acceptL12(); }}>{t('prf_accept_all')}</button>
    {reason && <small id={hint} style={{ display: 'block', marginTop: 4 }}>{reason}</small>}
    {pair && chapter && <section aria-label={copy('重叠的建议', 'Overlapping suggestions')} style={{ marginTop: 8 }}>
      <p>{chapter.title} {' / '} {copy('内容块', 'Block')} {pair[0].item.patch.block_index + 1}</p>
      {uniqueRows(pair, proof)
        ? <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>{pair.map((range, i) => <button
          key={range.item.id} type="button" className="btn-secondary"
          aria-pressed={proofSelectedId === range.item.id} onClick={() => inspect(range)}>
          {copy('审核建议', 'Review suggestion')} {i + 1} ({range.item.layer}) {' / '}
          {copy('字节', 'bytes')} [{range.start}, {range.end})
        </button>)}</div>
        : <p>{copy('建议条目无法唯一定位，请重新校对。', 'These suggestions cannot be selected uniquely; please rescan.')}</p>}
    </section>}
  </div>;
}

export function ProofreadContext() {
  const { t, lang, proof, setProofLayer, proofSelectedId, setProofSelectedId, proofScanned, toast } = useStudio();

  const pendingOf = (layer: ProofLevelName) => proof.filter((x) => x.layer === layer && x.status === 'Proposed').length;
  const pending = proof.filter((x) => x.status === 'Proposed').length;
  const activeItem = proof.find(item => item.id === proofSelectedId) ?? proof[0];
  const activeId = activeItem?.id ?? null;
  const [focusedLayer, setFocusedLayer] = useState<ProofLevelName | null>(null);
  const jumpLabel = lang === 'en' ? 'Jump to a pending issue by level' : '按层级跳到待审问题';

  // 层级药丸：显示待审数，点击跳到该层第一条待审补丁。
  function jumpToLayer(layer: ProofLevelName) {
    const first = proof.find((x) => x.layer === layer && x.status === 'Proposed');
    if (!first) return;
    setProofLayer(layer);
    setProofSelectedId(first.id);
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('prf_title')}</h1>
        <div className="panel-subtitle">{t('prf_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 14 })}>
        <div style={{ fontSize: 11.5, fontWeight: 700 }}>{jumpLabel}</div>
        <div className="layer-grid-4" role="group" aria-label={jumpLabel}>
          {LAYERS.map(({ key, label }) => {
            const count = pendingOf(key);
            const current = activeItem?.layer === key;
            return <button key={key} type="button"
              className={`layer-pill ${current ? 'active' : ''}`}
              aria-current={current ? 'true' : undefined}
              aria-label={lang === 'en' ? `${key} ${t(label)}: ${count} pending` : `${key} ${t(label)}：${count} 项待审`}
              disabled={count === 0}
              style={focusedLayer === key ? { outline: '2px solid var(--obsidian)', outlineOffset: 2 } : undefined}
              onFocus={() => setFocusedLayer(key)}
              onBlur={() => setFocusedLayer(null)}
              onClick={() => jumpToLayer(key)}>
              <span style={{ display: 'block', fontSize: 11.5, fontWeight: 700 }}>{key}</span>
              <span style={{ display: 'block', fontSize: 9.5, color: 'var(--slate-light)' }}>{t(label)}</span>
              <span className="layer-count">{count}</span>
            </button>;
          })}
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 14 })}>
        <ReviewQueueControls items={proof} activeId={activeId} onSelect={setProofSelectedId} locale={lang} />
      </div>

      <div className="stagger-item" style={stagger(3, { display: 'flex', gap: 8, marginTop: 14 })}>
        <ProofBatchButton primary />
        <button
          className="btn-secondary"
          style={{ fontSize: 11.5 }}
          onClick={() => {
            const next = proof.find((x) => x.status === 'Proposed');
            if (next) setProofSelectedId(next.id);
            else toast(t('prf_all_reviewed'), '#12B76A');
          }}
        >
          {t('prf_pending', { n: pending })}
        </button>
      </div>

      {proofScanned && (
        <div className="mono stagger-item" style={stagger(4, { fontSize: 10.5, color: 'var(--slate-light)', marginTop: 12 })}>
          {t('prf_scan_stat', { scanned: proofScanned.scanned.toLocaleString(), protected: proofScanned.protected.toLocaleString() })}
        </div>
      )}
    </>
  );
}

function ProofTermsPanel({ suggestion }: { suggestion?: string }) {
  const { ast, original, busy, lang, proofOpts, setProofTerms, runProofread } = useStudio();
  const [entry, setEntry] = useState<{ origin: BookAst | null; value: string }>();
  const [scanning, setScanning] = useState(false);
  const scan = useRef(false);
  const label = useId();
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const value = entry?.origin === original ? entry?.value ?? '' : '';
  const literal = normalizeProofTerm(value);
  const candidate = suggestion ? normalizeProofTerm(suggestion) : null;
  const { terms } = proofOpts;
  const desktop = isTauri();
  const editable = desktop && !!ast && !busy;
  const canAdd = editable && !!literal && terms.length < MAX_PROOF_TERMS && !terms.includes(literal);
  return <details className="glass-card" style={{ padding: 12, marginBottom: 12 }}>
    <summary>{copy('本书标准术语', 'Canonical terms for this manuscript')} ({terms.length})</summary>
    <p>{copy(
      '术语只在本次导入期间保留。桌面 L2 会据此提出建议，不会改正文；重新扫描才会更新当前审校队列。',
      'Terms last for this import only. Desktop L2 uses them to suggest changes without editing text. Rescan to update the current review queue.',
    )}</p>
    {!desktop && <p>{copy('浏览器预览不运行术语检查。', 'Term review is unavailable in the browser preview.')}</p>}
    <form onSubmit={event => {
      event.preventDefault();
      if (canAdd && ast && literal && setProofTerms(ast, terms, [...terms, literal])) setEntry({ origin: original, value: '' });
    }}>
      <label htmlFor={label}>{copy('标准拼写（2–48 字符）', 'Canonical spelling (2–48 characters)')}</label>{' '}
      <input id={label} className="field-input" maxLength={96} value={value} disabled={!editable}
        onChange={event => setEntry({ origin: original, value: event.currentTarget.value })} />{' '}
      <button type="submit" className="btn-secondary" disabled={!canAdd}>{copy('添加术语', 'Add term')}</button>{' '}
      {candidate && <button type="button" className="btn-secondary" disabled={!editable}
        onClick={() => setEntry({ origin: original, value: candidate })}>{copy('填入当前建议', 'Use selected suggestion')}</button>}
    </form>
    {terms.length > 0 && <ul>{terms.map(term => <li key={term}><span>{term}</span>{' '}
      <button type="button" className="btn-secondary" disabled={!editable}
        aria-label={copy(`移除 ${term}`, `Remove ${term}`)}
        onClick={() => { if (ast) setProofTerms(ast, terms, terms.filter(entry => entry !== term)); }}>
        {copy('移除', 'Remove')}
      </button></li>)}</ul>}
    <button type="button" className="btn-secondary" disabled={!editable || scanning} onClick={async () => {
      if ((scan.current) || !editable) return;
      scan.current = true;
      setScanning(true);
      try { await runProofread(); }
      finally { scan.current = false; setScanning(false); }
    }}>{copy('重新扫描校对建议', 'Rescan proofreading suggestions')}</button>
  </details>;
}

export function ProofreadCanvas() {
  return <><StudioEditorialReview /><ProofreadCanvasBody /></>;
}

function ProofreadCanvasBody() {
  const { t, lang, ast, proof, proofSelectedId, setProofSelectedId, decidePatch } = useStudio();
  const activeItem = proof.find((x) => x.id === proofSelectedId) ?? proof[0] ?? null;
  const proposed = activeItem?.status === 'Proposed';
  const start = activeItem ? (proposed ? currentProofStart(ast, activeItem) : exactStart(activeItem)) : null;
  const canApprove = proposed && start !== null;
  const terms = <ProofTermsPanel suggestion={canApprove ? (activeItem?.to ?? undefined) : undefined} />;

  const [stamp, setStamp] = useState<{ status: Exclude<ProofStatus, 'Proposed'>; key: number } | null>(null);
  const stampRef = useRef<HTMLDivElement>(null);
  const stampKey = stamp?.key ?? 0;

  useEffect(() => {
    if (stampKey > 0) replayClass(stampRef.current, 'slam');
  }, [stampKey]);

  async function decide(item: ProofItem, status: 'Approved' | 'Rejected') {
    if (status === 'Approved' && !canApprove) return;
    if (await decidePatch(item, status)) setStamp({ status, key: Date.now() });
  }

  if (!activeItem) {
    return (
      <>
        {terms}
        <div className="glass-card stagger-item" style={stagger(0, { padding: 26, textAlign: 'center', color: 'var(--emerald)', fontWeight: 700 })}>
          {t('prf_zero')}
        </div>
        <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 12 }}>
          <ProofReviewPackageButton />
        </div>
        <div className="glass-card stagger-item" style={stagger(1, { padding: 16, marginTop: 14 })}>
          <div style={{ fontSize: 13, fontWeight: 700, marginBottom: 8 }}>{t('prf_contract')}</div>
          <div style={{ fontSize: 12, lineHeight: 1.8, color: 'var(--slate)' }}>{t('prf_contract_body')}</div>
        </div>
      </>
    );
  }

  const { patch } = activeItem;
  const stampColor = !stamp || stamp.status === 'Approved' ? 'var(--emerald)' : 'var(--vermilion)';

  return (
    <>
      {terms}
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 })}>
        <div style={{ fontSize: 17, fontWeight: 700, overflowWrap: 'anywhere' }}>
          {t('prf_diff_review', { ch: activeItem.ch })}<span style={{ color: 'var(--vermilion)' }}>{start !== null ? activeItem.to ?? t('prf_strip') : null}</span>
        </div>
        <div style={{ display: 'flex', gap: 8 }}>
          <ProofReviewPackageButton />
          <button className="btn-secondary" style={{ color: '#067647', borderColor: 'rgba(18,183,106,0.4)' }} disabled={!canApprove} onClick={() => decide(activeItem, 'Approved')}>
            <Check size={13} /> {t('prf_approve')} <kbd className="mono" style={{ fontSize: 10, opacity: 0.7 }}>A</kbd>
          </button>
          <button className="btn-secondary" style={{ color: 'var(--vermilion)', borderColor: 'rgba(240,68,56,0.35)' }} disabled={!proposed} onClick={() => decide(activeItem, 'Rejected')}>
            <X size={13} /> {t('prf_reject')} <kbd className="mono" style={{ fontSize: 10, opacity: 0.7 }}>R</kbd>
          </button>
        </div>
      </div>

      {start === null && <p id="proof-anchor-hold" role="status">{lang === 'en'
        ? 'The exact source location cannot be verified. Rescan the current draft before approving.'
        : '无法确认原文的确切位置。请重新校对当前草稿后再批准。'}</p>}
      {proposed && <p id="proof-keyboard-hint" style={{ fontSize: 12, marginBlock: 8 }}>
        {!canApprove
          ? (lang === 'en' ? 'Press R with the change comparison focused to reject this suggestion.' : '聚焦改动对比后，可按 R 驳回此建议。')
          : lang === 'en' ? 'With the change comparison focused, press A to approve or R to reject. You can also use the buttons above.'
          : '聚焦到变更对比后，按 A 采纳或按 R 驳回。也可使用上方按钮。'}
      </p>}
      <div className="diff-split stagger-item" style={stagger(1)} id="diff-split" role="region"
        aria-label={lang === 'en' ? 'Change comparison' : '变更对比'}
        aria-describedby={[proposed ? 'proof-keyboard-hint' : '', start === null ? 'proof-anchor-hold' : ''].filter(Boolean).join(' ') || undefined}
        aria-keyshortcuts={proposed ? canApprove ? 'A R' : 'R' : undefined}
        tabIndex={proposed ? 0 : undefined}
        onKeyDown={e => {
          if (e.target !== e.currentTarget || e.currentTarget !== document.activeElement ||
              e.defaultPrevented || e.nativeEvent.isComposing || e.key === 'Process' || e.nativeEvent.keyCode === 229 ||
              e.repeat || e.metaKey || e.ctrlKey || e.altKey || e.shiftKey || activeItem.status !== 'Proposed') return;
          if (e.key !== 'r' && (e.key !== 'a' || !canApprove)) return;
          e.preventDefault();
          void decide(activeItem, e.key === 'a' ? 'Approved' : 'Rejected');
        }}>
        <div
          className="stamp-badge"
          hidden={!stamp || activeItem.status === 'Proposed'}
          id="diff-stamp"
          ref={stampRef}
          style={{ borderColor: stampColor, color: stampColor, boxShadow: stampColor === 'var(--vermilion)' ? '0 18px 45px rgba(240, 68, 56, 0.35)' : undefined }}
        >
          {t(stamp?.status === 'Rejected' ? 'stamp_rejected' : 'stamp_approved')}
        </div>

        <div className="diff-pane">
          <div className="diff-pane-head">{t('prf_src_head')}</div>
          <div className="diff-code">
            <div className="diff-line diff-del" style={{ margin: '8px 0', padding: 8 }}>
              <span className="diff-ln">{patch.block_index + 1}</span>
              <span>{start === null ? activeItem.src : markAt(activeItem.src, start, patch.original, 'hl-del')}</span>
            </div>
            <div className="mono" style={{ fontFamily: 'var(--font-mono)', fontSize: 10.5, color: 'var(--slate-light)', padding: '6px 8px' }}>{t('prf_ctx_ro')}</div>
          </div>
        </div>

        <div className="diff-pane">
          <div className="diff-pane-head" style={{ display: 'flex', justifyContent: 'space-between', gap: 8 }}>
            <span>{t('prf_overlay_head')}</span>
            <span className="mono" style={{ color: 'var(--emerald)' }}>{t('prf_confidence')}{activeItem.conf}%</span>
          </div>
          <div className="diff-code">
            <div className="diff-line diff-add" style={{ margin: '8px 0', padding: 8 }}>
              <span className="diff-ln">{patch.block_index + 1}</span>
              <span>{start === null ? '—' : patchedAt(activeItem.src, start, patch.original, patch.replacement ?? '')}</span>
            </div>
            <div className="glass-card" style={{ margin: '10px 4px', padding: '12px 14px', borderColor: 'rgba(18,183,106,0.3)', background: 'rgba(255,255,255,0.88)' }}>
              <div style={{ fontSize: 11, color: 'var(--slate-light)', marginBottom: 4 }}>{t('prf_annotation')}</div>
              <div style={{ fontSize: 12, color: 'var(--slate)', lineHeight: 1.6 }}>{activeItem.note}</div>
              <div className="mono" style={{ fontSize: 10.5, marginTop: 8, display: 'flex', gap: 12, flexWrap: 'wrap', color: 'var(--slate)' }}>
                <span>{t('prf_confidence')}<strong>{activeItem.conf}%</strong></span>
                <span>{t('prf_layer')}<strong>{activeItem.layer}</strong></span>
                <span>{t('prf_status')}<strong style={{ color: statusColor(activeItem.status) }}>{t(STATUS_KEY[activeItem.status])}</strong></span>
              </div>
            </div>
          </div>
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { display: 'flex', alignItems: 'center', gap: 10, marginTop: 18, flexWrap: 'wrap' })}>
        <button className="btn-vermilion" disabled={!canApprove} onClick={() => decide(activeItem, 'Approved')}><Check size={13} /> {t('prf_accept_patch')}</button>
        <button
          className="btn-secondary"
          onClick={() => {
            const idx = proof.findIndex((x) => x.id === activeItem.id);
            const next = proof[(idx + 1) % proof.length];
            if (next) setProofSelectedId(next.id);
          }}
        >
          <Skip size={13} /> {t('prf_skip')}
        </button>
        <ProofBatchButton />

      </div>

      <div className="mono stagger-item" style={stagger(3, { display: 'flex', gap: 18, flexWrap: 'wrap', fontSize: 10.5, color: 'var(--slate-light)', marginTop: 12 })}>
        <span>{t('prf_ctx_coord')}</span>
        <span>{t('prf_ctx_merge')}</span>
      </div>
    </>
  );
}

/** Only render the exact scan anchor; never relocate repeated text. */
function exactStart(item: ProofItem): number | null {
  const { at, src, patch } = item;
  const splitSurrogate = (index: number) => /[\uD800-\uDBFF][\uDC00-\uDFFF]/.test(src.slice(index - 1, index + 1));
  if (!item.sourceChapterId || !Number.isSafeInteger(at) || at < 0 || !patch.original ||
      !src.startsWith(patch.original, at) || splitSurrogate(at) ||
      splitSurrogate(at + patch.original.length) || byteOffset(src, at) !== patch.block_start) return null;
  return at;
}

/** 在块原文中高亮命中片段。 */
function markAt(text: string, start: number, original: string, cls: string) {
  const end = start + original.length;
  return (
    <>
      {text.slice(0, start)}
      <span className={cls}>{original}</span>
      {text.slice(end)}
    </>
  );
}

/** 只把命中处替换为补丁文本并高亮（同一块内的其他相同片段保持不变）。 */
function patchedAt(text: string, start: number, original: string, replacement: string) {
  return (
    <>
      {text.slice(0, start)}
      {replacement ? <span className="hl-add">{replacement}</span> : null}
      {text.slice(start + original.length)}
    </>
  );
}
