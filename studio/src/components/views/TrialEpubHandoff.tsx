import { useState } from 'react';
import { api } from '../../ipc';

export function TrialEpubHandoff({ copyId, busy, lang }: {copyId: number; busy: boolean; lang: string}) {
  const copy = (en: string, zh: string) => lang === 'en' ? en : zh;
  const [open, setOpen] = useState(false);
  const [destination, setDestination] = useState('');
  const [working, setWorking] = useState(false);
  const [success, setSuccess] = useState('');
  const [error, setError] = useState('');
  const valid = /^[A-Z]:\\.+\.epub$/i.test(destination.trim()) && destination.trim().endsWith('.epub');
  async function write() {
    if (!open || !valid || working || busy || success) return;
    setWorking(true);
    setError('');
    try {
      const receipt = await api.copyRecentTrialEpub(copyId, destination.trim());
      setSuccess(receipt.path);
      setOpen(false);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setWorking(false);
    }
  }

  return <section className="glass-card" style={{ padding: 12 }} aria-label={copy('Local trial EPUB handoff', '本地试读 EPUB 交接')}>
    {success
      ? <p role="status">{copy('Trial EPUB copied locally: ', '试读 EPUB 已复制到本地：')}{success}</p>
      : <button type="button" className="btn-secondary" disabled={busy || working} aria-expanded={open}
        aria-controls="trial-epub-destination-form" onClick={() => { setOpen(!open); setError(''); }}>
        {copy('Copy trial EPUB only', '仅复制试读 EPUB')}
      </button>}
    {open && <form id="trial-epub-destination-form" onSubmit={(event) => { event.preventDefault(); void write(); }}>
      <p className="panel-subtitle">{copy(
        'Choose a new local .epub file in an existing folder outside the export folder. The copy contains no separate audit files or cache. It does not upload or publish.',
        '填写已有本地文件夹下的新 .epub 路径，不可放入当前导出区域。只复制 EPUB，不附带单独审计文件或缓存，也不会上传或发布。',
      )}</p>
      <label htmlFor="trial-epub-destination">{copy('New local EPUB path', '新本地 EPUB 路径')}</label>
      <input id="trial-epub-destination" className="field-input" autoComplete="off" maxLength={4096}
        value={destination} aria-invalid={!!destination && !valid} disabled={working || busy}
        onChange={(event) => setDestination(event.currentTarget.value)} />
      <button type="submit" className="btn-secondary" disabled={!valid || working || busy}>
        {copy('Create the local copy', '保存本地副本')}
      </button>
      {error && <p role="alert">{error}</p>}
    </form>}
  </section>;
}
