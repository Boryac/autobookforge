import { useId, useLayoutEffect, useRef, useState } from 'react';
import { api, isTauri } from '../../ipc';
import { downloadText } from '../../download';
import { useStudio } from '../../state/store';
import { Book } from '../icons';

export function ProofReviewPackageButton() {
  const { ast, options, proofOpts, busy, lang, t, toast, captureImportWorkspace } = useStudio();
  const [review, setReview] = useState<(() => boolean) | null>(null);
  const [pending, setPending] = useState(false);
  const active = useRef<symbol | null>(null);
  const opener = useRef<HTMLButtonElement>(null);
  const cancel = useRef<HTMLButtonElement>(null);
  const dialogId = useId();
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const desktop = isTauri();

  useLayoutEffect(() => {
    setReview(null);
    setPending(false);
    return () => { active.current = null; };
  }, [ast, options, proofOpts]);
  useLayoutEffect(() => {
    if (review) cancel.current?.focus();
  }, [review]);

  function closeReview() {
    setReview(null);
    opener.current?.focus();
  }

  async function generate() {
    if (!ast || !desktop || busy || !review?.() || active.current) return;
    const isCurrent = review;
    const request = Symbol();
    active.current = request;
    setReview(null);
    setPending(true);
    try {
      const html = await api.exportReviewPackage(ast, proofOpts);
      if (active.current !== request || !isCurrent()) return;
      downloadText(`${ast.title || 'book'}-review.html`, html, 'text/html;charset=utf-8');
      toast(copy('审阅 HTML 已生成。', 'Review HTML generated.'), '#12B76A');
    } catch (error) {
      if (active.current === request && isCurrent()) toast(t('toast_export_fail', { msg: (error as Error).message }), '#F04438');
    } finally {
      if (active.current === request) {
        active.current = null;
        setPending(false);
      }
    }
  }

  return <div>
    <button type="button" className="btn-secondary" ref={opener} disabled={!ast || !desktop || busy || pending}
      aria-busy={pending} aria-expanded={!!review} aria-controls={review ? dialogId : undefined}
      onClick={() => setReview(() => captureImportWorkspace(ast, options))}>
      <Book size={13} /> {t('prf_review')}
    </button>
    {!desktop && <small>{copy('仅桌面版可生成。', 'Available in desktop Studio.')}</small>}
    {review && <div id={dialogId} role="group" aria-label={copy('确认审阅包内容', 'Confirm review package contents')}
      onKeyDown={event => { if (event.key === 'Escape') { event.stopPropagation(); closeReview(); } }}>
      <p>{copy(
        'HTML 包含整份当前书稿和按所选校对设置重新生成的建议，不包含此次审阅队列的接受或拒绝记录。仅下载到本地，不会上传。',
        'This HTML contains the entire manuscript and fresh suggestions generated with the current proof settings. It does not include the current queue’s accept/reject decisions. It is downloaded locally, not uploaded.',
      )}</p>
      <button type="button" className="btn-secondary" ref={cancel} onClick={closeReview}>{copy('取消', 'Cancel')}</button>{' '}
      <button type="button" className="btn-vermilion" disabled={busy} onClick={() => void generate()}>{copy('下载审阅 HTML', 'Download review HTML')}</button>
    </div>}
  </div>;
}
