import { useState } from 'react';
import { comparePublisherReceipts, RECEIPT_LIMIT } from '../../core/localPublisherReview';

export function LocalPublisherReview() {
  const [next, setNext] = useState('');
  const [handoff, setHandoff] = useState('');
  const [result, setResult] = useState<ReturnType<typeof comparePublisherReceipts> | null>(null);
  const reasons = {
    invalid: 'Use the two supported v1 CLI JSON outputs.',
    project: 'The receipts name different projects.',
    closed: 'The supplied workflow stage is closed.',
    no_actions: 'The supplied snapshot lists no action for this role.',
    legacy: 'The supplied workflow has no bound package at this stage.',
    mismatch: 'Edition, byte count, or digest differs from the active package in the supplied snapshot.',
    same_revision: 'A revised submission requires a different package digest.',
  };
  return <details style={{ marginBlock: 8 }}>
    <summary>Compare local publisher receipts / 核对本地交接凭证</summary>
    <p>Paste the JSON from <code>publisher next</code> and <code>publisher handoff</code>.
      This only compares supplied text. It cannot verify identity, freshness, actual bytes, or approval.
      Recheck the current workflow in the CLI before acting.</p>
    <label style={{ display: 'block' }}>Next receipt <textarea maxLength={RECEIPT_LIMIT} value={next}
      onChange={e => { setNext(e.target.value); setResult(null); }} /></label>
    <label style={{ display: 'block' }}>Handoff receipt <textarea maxLength={RECEIPT_LIMIT} value={handoff}
      onChange={e => { setHandoff(e.target.value); setResult(null); }} /></label>
    <button type="button" className="btn-secondary" disabled={!next.trim() || !handoff.trim()}
      onClick={() => setResult(comparePublisherReceipts(next, handoff))}>Compare receipts</button>
    {result?.status === 'hold' && <p role="alert">{reasons[result.reason]}</p>}
    {result && result.status !== 'hold' && <div role="status">
      <p>{result.status === 'match_active_package' ? 'Package fields match the supplied active package.'
        : result.status === 'submit_revised_package' ? 'Candidate package digest differs from the supplied prior package.'
        : 'The supplied snapshot has no prior package to compare.'}</p>
      <p>Declared project: {result.project}; actor: {result.actor} ({result.role}); stage: {result.stage}; revision: {result.revision}.</p>
      <p>Declared edition: {result.edition}; {result.bytes} bytes.</p>
      <ul>{result.actions.map(action => <li key={action}>{action}{action === 'request_revision' && ' (reason required)'}</li>)}</ul>
    </div>}
  </details>;
}
