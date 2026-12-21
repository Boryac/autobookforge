import { useEffect, useId, useRef, useState } from 'react';
import {
  buildEditorialApproval, clipEditorialExcerpt, editorialScopeContext, getEditorialPreviewRequest, sameEditorialDraft, validatedEditorialPreview,
  type EditorialActionResult, type EditorialApprovalRequest, type EditorialDraft, type EditorialPreview,
  type EditorialPreviewRequest, type EditorialRollbackRequest,
} from '../../core/editorialProposal';

export interface EditorialScopeState { draftId: string; busy: boolean; canUndo: boolean }

interface Props {
  draft: EditorialDraft;
  preview: (request: EditorialPreviewRequest) => Promise<EditorialPreview>;
  /** Host UI confirmation path only. Never expose this callback to model/MCP tools. */
  approveSelection: (request: EditorialApprovalRequest) => Promise<EditorialActionResult>;
  rollbackLast?: (request: EditorialRollbackRequest) => Promise<EditorialActionResult>;
  locale?: 'zh' | 'en';
  onScopeState?: (state: EditorialScopeState) => void;
}

const COPY = {
  zh: {
    sourceContext: '所选原文', fullContext: '查看整章内存预览', emptyContext: '所选范围内无剩余文字。',
    contextHold: '无法确认结果的确切段落，未显示对比。',
    contextClipped: '此段较长，仅显示开头。',
    title: '受控编校预览', scope: '使用本地确定性精校规则，不调用大模型。采纳只影响本面板的内存预览，不保存或写回原稿。',
    source: '当前草稿', make: '生成本地建议', running: '处理中…', invalid: '请选择非空且大小合适的段落。选区须是有效 UTF‑8 字节范围，最多 128,000 字节。',
    changed: '草稿或选区已改变。请重新生成建议后再审阅。', ready: '建议已生成，尚未采纳任何修改。',
    proposals: '定位到原稿的建议', noProposals: '此选区没有规则建议。', truncated: '仅显示此选区的前 128 条建议。',
    choose: '逐项勾选要在预览中采纳的建议。', bytes: 'UTF‑8 字节', original: '原文', proposed: '建议',
    deleted: '删除此片段', approve: '仅采纳所选到内存预览', selected: '项已选', dry: '内存预览结果',
    rollback: '撤销上一次内存采纳', applied: '所选建议已应用到内存预览。原稿未修改。',
    rolledBack: '已撤销上一次内存采纳。原稿未修改。', clipped: '仅显示结果前 32,000 个字符。',
    badPreview: '本地引擎返回的建议无法与当前选区对齐。请重新生成。', unavailable: '本地编校不可用，未展示新的预览。',
    outcome: '未确认内存预览结果。请重新生成建议，勿重复使用旧预览。',
  },
  en: {
    sourceContext: 'Selected source context', fullContext: 'View the full chapter preview', emptyContext: 'No text remains in the selected section.',
    contextHold: 'Could not verify the exact section in the result. No comparison is shown.',
    contextClipped: 'This section is long; only its beginning is shown.',
    title: 'Controlled editorial preview',
    scope: 'Uses deterministic local review rules, not an LLM. Applying suggestions changes only the in-memory preview in this panel; it never saves or rewrites the author source.',
    source: 'Current draft', make: 'Create local proposals', running: 'Working…', invalid: 'Choose a nonempty section with a valid UTF‑8 byte range, at most 128,000 bytes.',
    changed: 'The draft or scope has changed. Refresh proposals before reviewing.', ready: 'Proposals are ready; no changes have been applied.',
    proposals: 'Source-anchored proposals', noProposals: 'No rule-based suggestions in this section.', truncated: 'Only the first 128 suggestions in this section are shown.',
    choose: 'Choose each suggestion you want to try in the preview.', bytes: 'UTF‑8 bytes', original: 'Original', proposed: 'Suggestion',
    deleted: 'Remove this fragment', approve: 'Apply selected to in-memory preview', selected: 'selected', dry: 'In-memory preview result',
    rollback: 'Undo last in-memory application', applied: 'Selected suggestions were applied to the in-memory preview. The author source is unchanged.',
    rolledBack: 'Undid the last in-memory application. The author source is unchanged.', clipped: 'Showing only the first 32,000 characters of the result.',
    badPreview: 'The proposals could not be matched to the current source range. Refresh to try again.',
    unavailable: 'Local editorial review is unavailable. No new preview was shown.',
    outcome: 'Could not confirm an in-memory result. Create a new proposal set rather than retrying the old one.',
  },
};

interface Pending { request: EditorialPreviewRequest; result: EditorialPreview; sourceContext: string }
interface Receipt { request: EditorialPreviewRequest; revision: number; text: string; before: string; after: string; rollbackAvailable: boolean }

const stack = { display: 'grid', gap: 10, minWidth: 0 };
const textPane = { whiteSpace: 'pre-wrap' as const, overflowWrap: 'anywhere' as const, maxHeight: 250, overflow: 'auto' };
const card = { ...stack, padding: 12 };

export function EditorialProposalPanel({ draft, preview, approveSelection, rollbackLast, locale = 'zh', onScopeState }: Props) {
  const t = COPY[locale];
  const id = useId();
  const currentDraft = useRef(draft);
  currentDraft.current = draft;
  const locked = useRef(false);
  const [busy, setBusy] = useState(false);
  const [pending, setPending] = useState<Pending | null>(null);
  const [selected, setSelected] = useState<ReadonlySet<number>>(() => new Set());
  const [receipt, setReceipt] = useState<Receipt | null>(null);
  const [notice, setNotice] = useState('');
  const [alert, setAlert] = useState('');
  const current = pending && sameEditorialDraft(pending.request, draft) ? pending : null;
  const visibleReceipt = receipt && sameEditorialDraft(receipt.request, draft) ? receipt : null;
  const stale = !!((pending && !current) || (!current && receipt && !visibleReceipt));
  const canUndo = Boolean(visibleReceipt?.rollbackAvailable && rollbackLast);
  useEffect(() => {
    onScopeState?.({ draftId: draft.id, busy, canUndo });
  }, [draft.id, busy, canUndo, onScopeState]);

  function start() {
    if (locked.current) return false;
    locked.current = true;
    setBusy(true);
    setNotice('');
    setAlert('');
    return true;
  }

  function stop() {
    locked.current = false;
    setBusy(false);
  }

  async function createPreview() {
    if (!start()) return;
    setSelected(new Set());
    setPending(null);
    try {
      let request: EditorialPreviewRequest;
      try {
        request = getEditorialPreviewRequest(currentDraft.current);
      } catch {
        setAlert(t.invalid);
        return;
      }
      const raw = await preview(request);
      if (!sameEditorialDraft(request, currentDraft.current)) {
        setAlert(t.changed);
        return;
      }
      try {
        const sourceContext = editorialScopeContext(request);
        if (sourceContext === null) throw new TypeError('invalid_source_context');
        setPending({ request, result: validatedEditorialPreview(raw, request), sourceContext });
        setNotice(t.ready);
      } catch {
        setAlert(t.badPreview);
      }
    } catch {
      setAlert(t.unavailable);
    } finally {
      stop();
    }
  }

  function showAction(
    result: EditorialActionResult, request: EditorialPreviewRequest, revision: number, want: 'applied' | 'rolled_back',
  ) {
    if (!sameEditorialDraft(request, currentDraft.current) || result.state === 'stale') {
      setAlert(t.changed);
      return;
    }
    if (!('revision' in result) || result.state !== want || result.revision !== revision + 1 || typeof result.effective_text !== 'string' ||
        typeof result.rollback_available !== 'boolean') {
      setAlert(t.outcome);
      return;
    }
    const before = editorialScopeContext(request);
    const after = editorialScopeContext(request, result.effective_text);
    if (before === null || after === null) {
      setAlert(t.contextHold);
      return;
    }
    setReceipt({ request, revision: result.revision, text: result.effective_text, before, after, rollbackAvailable: result.rollback_available });
    setNotice(want === 'applied' ? t.applied : t.rolledBack);
  }

  async function applyHumanChoice() {
    if (!current || !selected.size || !sameEditorialDraft(current.request, currentDraft.current) || !start()) return;
    // Consume the presented proposal locally before invoking the host. A transport
    // error cannot turn an old confirmation into an automatic retry.
    setPending(null);
    setSelected(new Set());
    setReceipt(null);
    try {
      const request = buildEditorialApproval(current.request, current.result, selected);
      showAction(await approveSelection(request), current.request, current.result.revision, 'applied');
    } catch {
      setAlert(t.outcome);
    } finally {
      stop();
    }
  }

  async function undoHumanChoice() {
    if (!visibleReceipt?.rollbackAvailable || !rollbackLast ||
        !sameEditorialDraft(visibleReceipt.request, currentDraft.current) || !start()) return;
    setPending(null);
    setSelected(new Set());
    setReceipt(null);
    try {
      const request = visibleReceipt.request;
      showAction(await rollbackLast({
        draft_id: request.draft_id, source: request.source, current_revision: visibleReceipt.revision,
      }), request, visibleReceipt.revision, 'rolled_back');
    } catch {
      setAlert(t.outcome);
    } finally {
      stop();
    }
  }

  function excerpt(text: string, chapter = false) {
    const shown = clipEditorialExcerpt(text);
    return <>
      <pre tabIndex={0} style={textPane}>{shown.text}</pre>
      {!shown.text && <p>{t.emptyContext}</p>}
      {shown.clipped && <p>{chapter ? t.clipped : t.contextClipped}</p>}
    </>;
  }

  return (
    <section aria-labelledby={id} style={stack} aria-busy={busy}>
      <div>
        <h2 className="panel-title" id={id}>{t.title}</h2>
        <p className="panel-subtitle">{t.scope}</p>
      </div>
      <details className="glass-card" style={card}>
        <summary>{t.source}{draft.title ? ' · ' + draft.title : ''}</summary>
        {excerpt(draft.text, true)}
      </details>
      <button className="btn-secondary" type="button" onClick={() => void createPreview()} disabled={busy || !draft.text}>
        {busy ? t.running : t.make}
      </button>
      {(stale || alert) && <p role="alert">{alert || t.changed}</p>}
      {notice && !stale && <p role="status">{notice}</p>}
      {current && (
        <fieldset className="glass-card" style={card} disabled={busy}>
          <legend>{t.proposals}</legend>
          <p>{t.bytes} [{current.result.scope.start}, {current.result.scope.end})</p>
          <div role="group" aria-label={t.sourceContext}>
            <strong>{t.sourceContext}</strong>
            {excerpt(current.sourceContext)}
          </div>
          {current.result.truncated && <p>{t.truncated}</p>}
          {!current.result.patches.length && <p>{t.noProposals}</p>}
          {!!current.result.patches.length && <p>{t.choose}</p>}
          <ul style={{ ...stack, listStyle: 'none', padding: 0 }}>
            {current.result.patches.map((patch) => (
              <li key={patch.id} style={stack}>
                <label>
                  <input type="checkbox" checked={selected.has(patch.id)} onChange={(event) => {
                    const changed = new Set(selected);
                    if (event.target.checked) changed.add(patch.id);
                    else changed.delete(patch.id);
                    setSelected(changed);
                  }} />{' '}
                  {t.bytes} [{patch.span.start}, {patch.span.end}) · {patch.reason}
                </label>
                <div><strong>{t.original}:</strong> <code style={textPane}>{patch.original}</code></div>
                <div><strong>{t.proposed}:</strong> <code style={textPane}>{patch.replacement ?? t.deleted}</code></div>
              </li>
            ))}
          </ul>
          {!!current.result.patches.length && (
            <button className="btn-obsidian" type="button" onClick={() => void applyHumanChoice()} disabled={!selected.size || busy}>
              {t.approve} ({selected.size} {t.selected})
            </button>
          )}
        </fieldset>
      )}
      {visibleReceipt && (
        <section aria-label={t.dry} className="glass-card" style={card}>
          <h3>{t.dry}</h3>
          {excerpt(visibleReceipt.after)}
          <details>
            <summary>{t.sourceContext}</summary>
            {excerpt(visibleReceipt.before)}
          </details>
          {visibleReceipt.after !== visibleReceipt.text && <details>
            <summary>{t.fullContext}</summary>
            {excerpt(visibleReceipt.text, true)}
          </details>}
          {visibleReceipt.rollbackAvailable && rollbackLast && (
            <button type="button" className="btn-secondary" onClick={() => void undoHumanChoice()} disabled={busy}>{t.rollback}</button>
          )}
        </section>
      )}
    </section>
  );
}
