import { useLayoutEffect, useRef, useState } from 'react';
import { api, isTauri } from '../publishing/ipc';
import type { CleaningProfile, CleaningRule } from '../core/studioTextCleaning';
import type { WorkbenchPreview, WorkbenchPreviewRequest } from '../publishing/core/workbenchEditorial';
import type { BookAst } from '../types';

export type BeginNativeStructure = (current: () => boolean) => {
  stage: (book: BookAst) => boolean; invalidate: () => void; release: () => void;
} | null;
type Props = { source: string; profile: CleaningProfile; customRules: CleaningRule[]; protection: string[] | null; beginStructure?: BeginNativeStructure };
const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const hold = '原生复核未完成。请重新预览；不会改用浏览器结果。';
const mismatch = '无法核对原生结果。请收起工作台后重新打开；源文件未改动。';

function nativeMode(profile: CleaningProfile, rules: CleaningRule[]): WorkbenchPreviewRequest['settings']['mode'] | null {
  if (profile === 'deep') return null;
  if (profile !== 'custom') return { kind: profile };
  const nav = rules.filter(rule => rule === 'nav-exact' || rule === 'nav-expanded');
  return nav.length && nav.length === rules.length ? { kind: 'custom', rule_ids: nav } : null;
}

function verifyOffer(offer: WorkbenchPreview, raw: Uint8Array, request: WorkbenchPreviewRequest) {
  if (!offer || !Number.isSafeInteger(offer.preview_id) || offer.preview_id <= 0 ||
      !Number.isSafeInteger(offer.revision) || offer.revision <= 0 ||
      offer.scope?.start !== 0 || offer.scope?.end !== raw.length || offer.truncated !== false ||
      !Array.isArray(offer.patches) || offer.patches.length > 128) return false;
  const ids = new Set<number>();
  const bomEnd = request.source.startsWith('\uFEFF') ? 3 : 0;
  const { mode, protection } = request.settings;
  let previousEnd = bomEnd;
  const rowBoundary = (i: number) => i === raw.length || i === bomEnd ||
    raw[i - 1] === 10 || (raw[i - 1] === 13 && raw[i] !== 10);
  try {
    for (const patch of offer.patches) {
      if (!patch || !Number.isSafeInteger(patch.id) || patch.id < 0 || patch.id > 0xffff_ffff || ids.has(patch.id) ||
          patch.kind !== 'Strip' || patch.level !== 'L1' || patch.status !== 'Proposed' || patch.replacement !== null ||
          (patch.reason !== 'nav-exact' && patch.reason !== 'nav-expanded') ||
          (mode.kind === 'conservative' && patch.reason !== 'nav-exact') ||
          (mode.kind === 'custom' && !mode.rule_ids.includes(patch.reason))) return false;
      const { start, end } = patch.span;
      if (!Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start < previousEnd ||
          end <= start || end > raw.length || !rowBoundary(start) || !rowBoundary(end)) return false;
      const original = decoder.decode(raw.subarray(start, end));
      const row = original.replace(/(?:\r\n|\r|\n)$/, '');
      if (original !== patch.original || !row || /[\r\n]/.test(row) || protection.some(mark => row.includes(mark))) return false;
      previousEnd = end;
      ids.add(patch.id);
    }
  } catch { return false; }
  return true;
}

function selectedText(raw: Uint8Array, offer: WorkbenchPreview, selected: ReadonlySet<number>) {
  const parts: string[] = [];
  let offset = 0;
  for (const { id, span } of offer.patches) {
    if (!selected.has(id)) continue;
    parts.push(decoder.decode(raw.subarray(offset, span.start)));
    offset = span.end;
  }
  parts.push(decoder.decode(raw.subarray(offset)));
  return parts.join('');
}

/** Parent keys this opt-in session by the exact selected file and settings. */
export function StudioNativeNavigationReview(props: Props) {
  if (!isTauri()) return null;
  const mode = nativeMode(props.profile, props.customRules);
  if (!mode || !props.protection) return <p>当前设置不支持原生导航复核。请选择保守、标准或仅含导航规则的自定义模式。</p>;
  const raw = encoder.encode(props.source);
  if (!raw.length || raw.length > 128_000) return <p>原生导航复核需要不超过 128,000 字节的完整 TXT；不会截断原文。</p>;
  return <NativeSession raw={raw} source={props.source} settings={{ mode, protection: props.protection }} beginStructure={props.beginStructure} />;
}

function NativeSession({ raw, source, settings, beginStructure }: {
  raw: Uint8Array; source: string; settings: WorkbenchPreviewRequest['settings']; beginStructure?: BeginNativeStructure;
}) {
  const [draftId] = useState(() => 'navigation-' + Array.from(crypto.getRandomValues(new Uint8Array(16)), byte => byte.toString(16).padStart(2, '0')).join(''));
  const request = { draft_id: draftId, source, scope: { start: 0, end: raw.length }, settings };
  const [offer, setOffer] = useState<WorkbenchPreview>();
  const [selected, setSelected] = useState<ReadonlySet<number>>(new Set());
  const [result, setResult] = useState<{ text: string; undoRevision?: number }>();
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const [locked, setLocked] = useState(false);
  const generation = useRef(0);
  const inFlight = useRef(false);
  const structure = useRef<ReturnType<BeginNativeStructure>>(null);
  function invalidateStructure() {
    const pending = structure.current;
    structure.current = null;
    pending?.invalidate();
    pending?.release();
  }
  useLayoutEffect(() => () => { generation.current++; invalidateStructure(); }, []);

  async function perform(task: (current: () => boolean) => Promise<void>) {
    if (inFlight.current || locked) return;
    inFlight.current = true;
    const nonce = ++generation.current;
    const current = () => nonce === generation.current;
    setBusy(true);
    try { await task(current); } finally {
      if (current()) { inFlight.current = false; setBusy(false); }
    }
  }

  function preview() {
    void perform(async current => {
      setOffer(undefined); setSelected(new Set()); setResult(undefined); setMessage('');
      try {
        const proposed = await api.workbenchPreview(request);
        if (!current()) return;
        if (!verifyOffer(proposed, raw, request)) { setMessage(hold); return; }
        setOffer(proposed);
        setMessage(proposed.patches.length ? '已列出原生建议，尚未应用。' : '没有符合条件的导航行。');
      } catch { if (current()) setMessage(hold); }
    });
  }

  function apply() {
    if (!offer || !selected.size) return;
    void perform(async current => {
      const expected = selectedText(raw, offer, selected);
      const patch_ids = offer.patches.filter(patch => selected.has(patch.id)).map(patch => patch.id);
      setOffer(undefined); setSelected(new Set()); setMessage('');
      try {
        const applied = await api.workbenchApproveSelected({ ...request, current_revision: offer.revision, preview_id: offer.preview_id, patch_ids });
        if (!current()) return;
        if (applied?.state === 'stale' || applied?.state === 'unavailable') { setMessage(hold); return; }
        if (applied?.state !== 'applied' || applied.revision !== offer.revision + 1 ||
            applied.effective_text !== expected || applied.rollback_available !== true) throw new Error();
        setResult({ text: applied.effective_text, undoRevision: applied.revision });
        setMessage('已生成内存副本，源文件未改动。');
      } catch { if (current()) { setLocked(true); setMessage(mismatch); } }
    });
  }

  function previewStructure() {
    const revision = result?.undoRevision;
    if (revision === undefined || !beginStructure) return;
    void perform(async current => {
      invalidateStructure();
      const pending = beginStructure(current);
      if (!pending) { setMessage('请先结束已有的导入或预览。'); return; }
      structure.current = pending;
      try {
        const book = await api.workbenchPreviewStructure({ draft_id: draftId, source, scope: request.scope, current_revision: revision });
        if (!current()) return;
        if (!pending.stage(book)) { setMessage('清洗稿未进入预览，请检查当前书稿或重试。'); return; }
        setMessage('只生成了章节预览，尚未替换当前书稿。');
      } catch { if (current()) setMessage('无法预览当前清洗稿。未修改任何文件。'); }
      finally { pending.release(); }
    });
  }

  function rollback() {
    const revision = result?.undoRevision;
    if (revision === undefined) return;
    void perform(async current => {
      invalidateStructure();
      setResult(undefined); setMessage('');
      try {
        const rolled = await api.workbenchRollbackLast({ draft_id: draftId, source, scope: request.scope, current_revision: revision });
        if (!current()) return;
        if (rolled?.state !== 'rolled_back' || rolled.revision !== revision + 1 ||
            rolled.effective_text !== source || rolled.rollback_available !== false) throw new Error();
        setResult({ text: rolled.effective_text });
        setMessage('内存副本已恢复为原文。');
      } catch { if (current()) { setLocked(true); setMessage(mismatch); } }
    });
  }

  return <section aria-label="原生导航复核" aria-busy={busy}>
    <p>原生导航复核只检查整行网页导航，不修改源文件。应用后可在导入面板单独预览章节。</p>
    <button type="button" name="native-navigation-preview" disabled={busy || locked || result?.undoRevision !== undefined} onClick={preview}>预览原生建议</button>
    {!!offer?.patches.length && <>
      <fieldset disabled={busy}><legend>勾选要移除的导航行</legend>{offer.patches.map(patch =>
        <label key={patch.id} style={{ display: 'block' }}>
          <input type="checkbox" name={'native-navigation-patch-' + patch.id} checked={selected.has(patch.id)} onChange={event => {
            const checked = event.currentTarget.checked;
            setSelected(previous => { const next = new Set(previous); if (checked) next.add(patch.id); else next.delete(patch.id); return next; });
          }} />
          {patch.original}
        </label>)}</fieldset>
      <button type="button" name="native-navigation-apply" disabled={busy || !selected.size} onClick={apply}>仅应用勾选项到内存副本</button>
    </>}
    {result && <label>原生复核内存副本<textarea name="native-navigation-result" readOnly rows={6} value={result.text} /></label>}
    {beginStructure && result?.undoRevision !== undefined && <button type="button" name="native-navigation-preview-structure" disabled={busy} onClick={previewStructure}>预览清洗稿章节</button>}
    {result?.undoRevision !== undefined && <button type="button" name="native-navigation-rollback" disabled={busy} onClick={rollback}>撤销本次原生应用</button>}
    {message && <p role="status">{message}</p>}
  </section>;
}
