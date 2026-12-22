import { useState } from 'react';
import { prepareAnnotatedVerseNote } from '../core/studioAnnotatedVerse';
import { buildAnnotatedVersePowerShell } from '../core/authoredPythonHandoff';
import type { StudioVerseManifest } from '../core/authoredVerseManifest';

export function StudioAnnotatedVerse({ verse, rows, sourceName, sourceSha, current, busy }: {
  verse: StudioVerseManifest; rows: readonly string[]; sourceName: string; sourceSha: string; current: () => boolean; busy: boolean;
}) {
  const [open, setOpen] = useState(false), [selected, setSelected] = useState('');
  const [label, setLabel] = useState(''), [text, setText] = useState(''), [confirmed, setConfirmed] = useState(false);
  const note = selected === '' ? null : prepareAnnotatedVerseNote(rows, verse, Number(selected), label, text);
  const command = note && current() ? buildAnnotatedVersePowerShell(sourceName, sourceSha) : null;

  return <section aria-label="诗注 EPUB 预览">
    <button type="button" aria-expanded={open} disabled={busy} onClick={() => {
      if (current()) { setOpen(!open); setConfirmed(false); }
    }}>为诗节搭配章末校注</button>
    {open && <>
      <p>从同一已核对的 TXT 选一句不属于诗节的普通段落。校注由作者填写，不会修改原稿或自动导出。</p>
      <label>校注对应的原文段落 <select name="verse-note-anchor" disabled={busy} value={selected} onChange={event => {
        setSelected(event.currentTarget.value); setConfirmed(false);
      }}>
        <option value="">请选择</option>
        {rows.map((row, index) => !verse.stanzas.some(stanza => stanza.includes(row)) &&
          <option key={index} value={index}>第 {index + 1} 行：{[...row.slice(0, 84)].slice(0, 40).join('')}</option>)}
      </select></label>
      <label>注号 <input name="verse-note-label" value={label} maxLength={80} disabled={busy} onChange={event => {
        setLabel(event.currentTarget.value); setConfirmed(false);
      }} /></label>
      <label>校注 <textarea name="verse-note-text" value={text} rows={3} maxLength={8192} disabled={busy} onChange={event => {
        setText(event.currentTarget.value); setConfirmed(false);
      }} /></label>
      {!note ? <p>填写单行注号和校注，原文段落必须唯一、且不与诗节重叠。</p> : <>
        <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{JSON.stringify(note, null, 2)}</pre>
        {!command && <p>原稿文件名不适用于此命令。请改用简短、安全的 TXT 文件名重新核对。</p>}
        {command && <label><input type="checkbox" name="verse-note-consent" disabled={busy} checked={confirmed} onChange={event => {
          if (current()) setConfirmed(event.currentTarget.checked);
        }} /> 我已核对这份原稿、诗节和独立校注。</label>}
      </>}
      {note && confirmed && command && !busy && <>
        <p>将原文件与以下两个 UTF-8 JSON 放在同一目录，手动运行 PowerShell 命令。命令先核对 TXT 摘要，再生成本地候选 EPUB。</p>
        <label>verse.json <textarea readOnly rows={3} value={JSON.stringify(verse, null, 2)} onFocus={event => event.currentTarget.select()} /></label>
        <label>scholarly-note.json <textarea readOnly rows={3} value={JSON.stringify(note, null, 2)} onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="verse-note-command" readOnly rows={4} value={command} onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </>}
  </section>;
}
