import { useEffect, useRef, useState } from 'react';
import { buildPublicHistoryPowerShell } from '../core/authoredPythonHandoff';
import { encodePublicEditionHistory, PUBLIC_HISTORY_STYLES, publicEditionHistoryError, publicHistoryDigest,
  verifyPublicHistorySource, type PublicHistoryEntry, type PublicHistoryStyle } from '../core/studioPublicEditionHistory';

type FormEntry = { key: number; version: string; date: string; changes: string };
const empty = (key: number): FormEntry => ({ key, version: '', date: '', changes: '' });
export function StudioPublicEditionHistory() {
  const [open, setOpen] = useState(false), [entries, setEntries] = useState([empty(0), empty(1)]);
  const [confirm, setConfirm] = useState(false), [saved, setSaved] = useState(false), [status, setStatus] = useState('');
  const serial = useRef(2);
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
        {saved && json && <PublicHistoryPreview key={json} json={json} />}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}

function PublicHistoryPreview({ json }: { json: string }) {
  const [source, setSource] = useState<{ name: string; sha: string } | null>(null);
  const [style, setStyle] = useState<PublicHistoryStyle>('literary');
  const [approved, setApproved] = useState(false), [command, setCommand] = useState('');
  const [status, setStatus] = useState('');
  const generation = useRef(0), field = useRef<HTMLTextAreaElement>(null);
  useEffect(() => () => { generation.current++; }, []);

  function reset() {
    setApproved(false); setCommand(''); setStatus('');
    return ++generation.current;
  }

  async function choose(file?: File) {
    const token = reset();
    setSource(null);
    if (!file) return;
    const checked = await verifyPublicHistorySource(file);
    if (token !== generation.current) return;
    setSource(checked);
    if (!checked) setStatus('无法核验原稿。请选择 4 MiB 以内的非空 UTF-8 TXT。');
  }

  async function confirm(checked: boolean) {
    const token = reset();
    if (!checked || !source) return;
    setApproved(true);
    try {
      const manifestSha = await publicHistoryDigest(new TextEncoder().encode(json));
      const preview = buildPublicHistoryPowerShell(source.name, source.sha, manifestSha, style);
      if (token !== generation.current) return;
      if (preview) setCommand(preview);
      else throw new Error();
    } catch {
      if (token === generation.current) { setApproved(false); setStatus('无法核验文件名或清单摘要，未生成命令。'); }
    }
  }

  async function copy() {
    if (!command) return;
    const token = generation.current;
    try {
      await navigator.clipboard.writeText(command);
      if (token === generation.current) setStatus('已复制预览命令，未执行。');
    } catch {
      if (token === generation.current) { field.current?.focus(); field.current?.select(); setStatus('已选中命令，请手动复制。'); }
    }
  }

  return <section aria-label="公开版本历史 EPUB 预览">
    <p>请选择要生成预览的原稿，不会读取当前编辑器、Git 历史或私有记录。这里只核对你选中的文件字节。</p>
    <label>选择实际原始 TXT <input name="history-source" type="file" accept=".txt,text/plain" onChange={event => {
      void choose(event.currentTarget.files?.[0]); event.currentTarget.value = '';
    }} /></label>
    <label>版本历史样式 <select name="history-style" disabled={!source} value={style} onChange={event => {
      const value = PUBLIC_HISTORY_STYLES.find(item => item === event.currentTarget.value);
      if (source && value) { reset(); setStyle(value); }
    }}>
      <option value="literary">文艺（默认）</option><option value="revisionledger">版纪（候选）</option>
    </select></label>
    {source && <label><input name="history-preview-consent" type="checkbox" checked={approved}
      onChange={event => { void confirm(event.currentTarget.checked); }} /> 确认用 {source.name} 和下载的公开历史清单预览</label>}
    {command && <>
      <p>将原始 TXT 和 history.json 放在同一文件夹，不要改动文件；从该文件夹手动运行。命令按摘要核验两份文件，只生成新的横排 EPUB 预览，不写原稿、不发布。</p>
      <label>PowerShell 预览命令 <textarea name="history-command" ref={field} readOnly value={command} rows={6} /></label>
      <button type="button" onClick={() => void copy()}>复制预览命令</button>
    </>}
    {status && <p role="status">{status}</p>}
  </section>;
}
