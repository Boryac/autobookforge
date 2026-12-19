// 模块 4：四层校对与差异审阅。上下文 = 层级过滤 + 补丁队列；画布 = 双栏 Diff（真实引擎补丁）+ 采纳印章。
import { useEffect, useRef, useState } from 'react';
import { useStudio, type ProofItem, type ProofStatus, type ProofTag } from '../../state/store';
import { api } from '../../ipc';
import { downloadText } from '../../download';
import { anchorOf, replayClass, shootSightline } from '../fx';
import { Book, Check, Skip, X } from '../icons';
import { stagger } from '../stagger';
import type { I18nKey } from '../../i18n';
import type { ProofLevelName } from '../../types';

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

const TAG_KEY: Record<ProofTag, I18nKey> = {
  format: 'prf_tag_format',
  cleanup: 'prf_tag_cleanup',
  correction: 'prf_tag_correction',
};

const statusColor = (s: ProofStatus) => (s === 'Approved' ? 'var(--emerald)' : s === 'Rejected' ? 'var(--slate)' : 'var(--vermilion)');

export function ProofreadContext() {
  const { t, proof, proofLayer, setProofLayer, proofSelectedId, setProofSelectedId, acceptL12, proofScanned, toast } = useStudio();

  const pendingOf = (layer: ProofLevelName) => proof.filter((x) => x.layer === layer && x.status === 'Proposed').length;
  const pending = proof.filter((x) => x.status === 'Proposed').length;
  const activeId = proofSelectedId ?? proof[0]?.id ?? null;

  // 层级药丸：显示待审数，点击跳到该层第一条待审补丁。
  function jumpToLayer(layer: ProofLevelName) {
    setProofLayer(layer);
    const first = proof.find((x) => x.layer === layer && x.status === 'Proposed');
    if (first) setProofSelectedId(first.id);
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('prf_title')}</h1>
        <div className="panel-subtitle">{t('prf_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 14 })}>
        <div style={{ fontSize: 11.5, fontWeight: 700 }}>{t('prf_filter')}</div>
        <div className="layer-grid-4">
          {LAYERS.map(({ key, label }) => (
            <div key={key} className={`layer-pill ${proofLayer === key ? 'active' : ''}`} onClick={() => jumpToLayer(key)}>
              <div style={{ fontSize: 11.5, fontWeight: 700 }}>{key}</div>
              <div style={{ fontSize: 9.5, color: 'var(--slate-light)' }}>{t(label)}</div>
              <span className="layer-count">{pendingOf(key)}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="stagger-item" style={stagger(2, { marginTop: 14 })}>
        {proof.length === 0 && (
          <div className="glass-card" style={{ padding: 14, fontSize: 12, color: 'var(--emerald)', fontWeight: 700, textAlign: 'center' }}>
            {t('prf_empty_queue')}
          </div>
        )}
        {proof.map((it) => (
          <div
            key={it.id}
            className={`diff-queue-item ${it.id === activeId ? 'active' : ''} ${it.status !== 'Proposed' ? 'resolved' : ''}`}
            onClick={(e) => {
              setProofSelectedId(it.id);
              shootSightline(anchorOf(e.currentTarget), document.getElementById('diff-split'));
            }}
          >
            <div style={{ display: 'flex', justifyContent: 'space-between', fontSize: 11, marginBottom: 4 }}>
              <span className="mono ellipsis" style={{ color: 'var(--slate-light)' }}>{it.ch}</span>
              <span className="mono" style={{ color: statusColor(it.status), fontWeight: 700, flexShrink: 0, marginLeft: 8 }}>
                {it.status === 'Proposed' ? `${it.conf}%` : it.status === 'Approved' ? `✓ ${t('prf_status_approved')}` : `✕ ${t('prf_status_rejected')}`}
              </span>
            </div>
            <div style={{ fontSize: 12.5, fontWeight: 600, overflowWrap: 'anywhere' }}>
              {it.from} <span style={{ color: 'var(--vermilion)' }}>→ {it.to ?? t('prf_strip')}</span>
            </div>
            <div style={{ fontSize: 10.5, color: 'var(--slate-light)', marginTop: 3 }}>{t(TAG_KEY[it.tag])} · {it.layer}</div>
          </div>
        ))}
      </div>

      <div className="stagger-item" style={stagger(3, { display: 'flex', gap: 8, marginTop: 14 })}>
        <button className="btn-obsidian" style={{ flex: 1, fontSize: 11.5 }} onClick={() => void acceptL12()}>{t('prf_accept_all')}</button>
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

export function ProofreadCanvas() {
  const { t, ast, proof, proofOpts, proofSelectedId, setProofSelectedId, decidePatch, acceptL12, toast } = useStudio();
  const activeItem = proof.find((x) => x.id === proofSelectedId) ?? proof[0] ?? null;

  async function exportReview() {
    if (!ast) return;
    try {
      const html = await api.exportReviewPackage(ast, proofOpts);
      downloadText(`${ast.title || 'book'}-review.html`, html, 'text/html;charset=utf-8');
      const pending = proof.filter((x) => x.status === 'Proposed').length;
      toast(t('toast_review_done', { n: pending }), '#12B76A');
    } catch (e) {
      toast(t('toast_export_fail', { msg: (e as Error).message }), '#F04438');
    }
  }
  const [stamp, setStamp] = useState<{ status: Exclude<ProofStatus, 'Proposed'>; key: number } | null>(null);
  const stampRef = useRef<HTMLDivElement>(null);
  const stampKey = stamp?.key ?? 0;

  useEffect(() => {
    if (stampKey > 0) replayClass(stampRef.current, 'slam');
  }, [stampKey]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      const el = document.activeElement;
      if (el && ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName)) return;
      if (!activeItem || activeItem.status !== 'Proposed') return;
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key.toLowerCase() === 'a') void decide(activeItem, 'Approved');
      if (e.key.toLowerCase() === 'r') void decide(activeItem, 'Rejected');
    }
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, [activeItem, decidePatch]);

  function decide(item: ProofItem, status: 'Approved' | 'Rejected') {
    setStamp({ status, key: Date.now() });
    void decidePatch(item, status);
  }

  if (!activeItem) {
    return (
      <>
        <div className="glass-card stagger-item" style={stagger(0, { padding: 26, textAlign: 'center', color: 'var(--emerald)', fontWeight: 700 })}>
          {t('prf_zero')}
        </div>
        <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 12 }}>
          <button className="btn-secondary" style={{ padding: '6px 12px', fontSize: 12 }} disabled={!ast} onClick={() => void exportReview()}>
            <Book size={13} /> {t('prf_review')}
          </button>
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
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 })}>
        <div style={{ fontSize: 17, fontWeight: 700, overflowWrap: 'anywhere' }}>
          {t('prf_diff_review', { ch: activeItem.ch })}<span style={{ color: 'var(--vermilion)' }}>{activeItem.to ?? t('prf_strip')}</span>
        </div>
        <div style={{ display: 'flex', gap: 8 }}>
          <button className="btn-secondary" style={{ padding: '6px 12px', fontSize: 12 }} disabled={!ast} onClick={() => void exportReview()}>
            <Book size={13} /> {t('prf_review')}
          </button>
          <button className="btn-secondary" style={{ color: '#067647', borderColor: 'rgba(18,183,106,0.4)' }} onClick={() => decide(activeItem, 'Approved')}>
            <Check size={13} /> {t('prf_approve')} <kbd className="mono" style={{ fontSize: 10, opacity: 0.7 }}>A</kbd>
          </button>
          <button className="btn-secondary" style={{ color: 'var(--vermilion)', borderColor: 'rgba(240,68,56,0.35)' }} onClick={() => decide(activeItem, 'Rejected')}>
            <X size={13} /> {t('prf_reject')} <kbd className="mono" style={{ fontSize: 10, opacity: 0.7 }}>R</kbd>
          </button>
        </div>
      </div>

      <div className="diff-split stagger-item" style={stagger(1)} id="diff-split">
        <div
          className="stamp-badge"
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
              <span>{markAt(activeItem.src, activeItem.at, patch.original, 'hl-del')}</span>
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
              <span>{patchedAt(activeItem.src, activeItem.at, patch.original, patch.replacement ?? '')}</span>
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
        <button className="btn-vermilion" onClick={() => decide(activeItem, 'Approved')}><Check size={13} /> {t('prf_accept_patch')}</button>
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
        <button className="btn-secondary" onClick={() => void acceptL12()}>{t('prf_accept_all')}</button>
        <button className="btn-secondary" onClick={() => toast(t('toast_glossary', { to: activeItem.to ?? t('prf_strip') }), '#12B76A')}>
          <Book size={13} /> {t('prf_add_glossary')}
        </button>
      </div>

      <div className="mono stagger-item" style={stagger(3, { display: 'flex', gap: 18, flexWrap: 'wrap', fontSize: 10.5, color: 'var(--slate-light)', marginTop: 12 })}>
        <span>{t('prf_ctx_coord')}</span>
        <span>{t('prf_ctx_merge')}</span>
      </div>
    </>
  );
}

/** 定位命中点：优先用补丁坐标，失配时回退到首次出现（找不到返回 -1）。 */
function locate(text: string, at: number, original: string): number {
  if (at >= 0 && text.startsWith(original, at)) return at;
  return original ? text.indexOf(original) : -1;
}

/** 在块原文中高亮命中片段。 */
function markAt(text: string, at: number, original: string, cls: string) {
  const start = locate(text, at, original);
  if (start < 0) return text;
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
function patchedAt(text: string, at: number, original: string, replacement: string) {
  const start = locate(text, at, original);
  if (start < 0) return text;
  return (
    <>
      {text.slice(0, start)}
      {replacement ? <span className="hl-add">{replacement}</span> : null}
      {text.slice(start + original.length)}
    </>
  );
}
