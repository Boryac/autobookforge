import { useRef, useState } from 'react';
import { encodePublicEditionHistory, PUBLIC_HISTORY_CLI, publicEditionHistoryError, type PublicHistoryEntry } from '../core/studioPublicEditionHistory';

type FormEntry = { key: number; version: string; date: string; changes: string };
const empty = (key: number): FormEntry => ({ key, version: '', date: '', changes: '' });
export function StudioPublicEditionHistory() {
  const [open, setOpen] = useState(false), [entries, setEntries] = useState([empty(0), empty(1)]);
  const [confirm, setConfirm] = useState(false), [saved, setSaved] = useState(false), [status, setStatus] = useState('');
  const serial = useRef(2), command = useRef<HTMLTextAreaElement>(null);
  const rows: PublicHistoryEntry[] = entries.map(({ version, date, changes }) => ({ version, date, changes: changes.split('\n') }));
  const error = publicEditionHistoryError(rows);
  const json = encodePublicEditionHistory(rows, confirm);
  function resetConsent() { setConfirm(false); setSaved(false); setStatus(''); }
  function update(next: FormEntry[]) { setEntries(next); resetConsent(); }
  function save() {
    if (!json) return;
    const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = 'history.json'; document.body.append(link);
    try { link.click(); setSaved(true); setStatus('已请求保存本地 JSON。未改稿、未发布。'); }
    finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
  }
  async function copy() {
    if (!json || !saved) return;
    try { await navigator.clipboard.writeText(PUBLIC_HISTORY_CLI); setStatus('已复制命令模板，未执行。'); }
    catch { command.current?.focus(); command.current?.select(); setStatus('已选中命令，请手动复制。'); }
  }
  return <section aria-label="公开版本历史清单">
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      setOpen(!open); resetConsent();
    }}>准备公开版本历史</button>
    {open && <>
      <p>只填写打算给发行版读者看的内容。不读取编辑器历史、Git、批注或私人记录。按日期从早到晚填写，允许同日。</p>
      {entries.map((entry, index) => <fieldset key={entry.key}>
        <legend>版本记录 {index + 1}</legend>
        <label>版本号 <input value={entry.version} maxLength={96} onChange={event => {
          const value = event.currentTarget.value; update(entries.map(item => item.key === entry.key ? { ...item, version: value } : item));
        }} /></label>
        <label>日期（YYYY-MM-DD） <input value={entry.date} maxLength={10} onChange={event => {
          const value = event.currentTarget.value; update(entries.map(item => item.key === entry.key ? { ...item, date: value } : item));
        }} /></label>
        <label>修改说明（一行一条，1–5 条） <textarea value={entry.changes} rows={3} maxLength={1804} onChange={event => {
          const value = event.currentTarget.value; update(entries.map(item => item.key === entry.key ? { ...item, changes: value } : item));
        }} /></label>
        {entries.length > 2 && <button type="button" onClick={() => update(entries.filter(item => item.key !== entry.key))}>移除本条记录</button>}
      </fieldset>)}
      <button type="button" disabled={entries.length >= 8} onClick={() => update([...entries, empty(serial.current++)])}>增加版本记录</button>
      {error ? <p>{error}</p> : <>
        <ol aria-label="发行版读者将看到的版本历史" style={{ overflowWrap: 'anywhere' }}>{rows.map((row, index) => <li key={entries[index].key}>
          <strong>{row.version}</strong> · <time dateTime={row.date}>{row.date}</time>
          <ul>{row.changes.map((change, i) => <li key={i}>{change}</li>)}</ul>
        </li>)}</ol>
        <label><input type="checkbox" checked={confirm} onChange={event => {
          setConfirm(event.currentTarget.checked); setSaved(false); setStatus('');
        }} /> 确认预览中的所有文字都可公开给发行版读者</label>
        <button type="button" disabled={!json} onClick={save}>保存公开 history.json</button>
        {confirm && !json && <p>JSON 超过 16 KiB，请缩短内容后重新核对。</p>}
        {saved && json && <>
          <p>将原书稿与 history.json 放在同一目录，替换示例 book.txt。只适用于横排 EPUB，Studio 不运行命令。</p>
          <label>Python 预览命令模板 <textarea ref={command} readOnly value={PUBLIC_HISTORY_CLI} rows={6} /></label>
          <button type="button" onClick={() => void copy()}>复制预览命令模板</button>
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
