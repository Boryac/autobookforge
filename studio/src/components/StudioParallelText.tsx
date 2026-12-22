import { useRef, useState } from 'react';
import { buildParallelTextPowerShell } from '../core/authoredPythonHandoff';
import { PARALLEL_STYLES, prepareStudioParallelText, type ParallelDetails, type ParallelStyle } from '../core/studioParallelText';

const groups = [['source_lang', '原文语言'], ['translation_lang', '译文语言'], ['source_dir', '原文方向'], ['translation_dir', '译文方向']] as const;
const labels: Record<ParallelStyle, string> = { parallelfolio: '并栏对照', interlinearfolio: '逐段笺译' };

export function StudioParallelText({ rows, chapterIndex, sourceName, sourceSha, busy, current }: {
  rows: readonly string[]; chapterIndex: number; sourceName: string; sourceSha?: string; busy: boolean; current: () => boolean;
}) {
  const serial = useRef(1);
  const [pairs, setPairs] = useState([{ id: 0, row: '', translation: '' }]);
  const [style, setStyle] = useState<ParallelStyle | ''>('');
  const [details, setDetails] = useState<ParallelDetails>({ source_lang: '', translation_lang: '', source_dir: '', translation_dir: '' });
  const [confirmed, setConfirmed] = useState(false);
  const active = current() && !busy;
  const selection = active && pairs.every(pair => pair.row !== '') ?
    prepareStudioParallelText(rows, chapterIndex, pairs.map(({ row, translation }) => ({ row: Number(row), translation })), details) : null;
  const command = selection && style && sourceSha ? buildParallelTextPowerShell(sourceName, sourceSha, style) : null;

  function update(id: number, partial: { row?: string; translation?: string }) {
    setPairs(previous => previous.map(pair => pair.id === id ? { ...pair, ...partial } : pair));
    setConfirmed(false);
  }
  return <section aria-label="双语对照预览">
    <p>选择原文段落，并粘贴原稿下一非空段落中的译文（必须逐字一致）。Studio 不会生成译文、改动原稿或自动匹配。</p>
    <label>对照样式 <select name="parallel-style" value={style} disabled={!active} onChange={event => {
      const value = event.currentTarget.value;
      setStyle(PARALLEL_STYLES.find(option => option === value) ?? ''); setConfirmed(false);
    }}>
      <option value="">请选择</option>
      {PARALLEL_STYLES.map(option => <option key={option} value={option}>{labels[option]}</option>)}
    </select></label>
    {groups.map(([key, title]) => <label key={key}>{title}{key.endsWith('_dir') ?
      <select name={key} value={details[key]} disabled={!active} onChange={event => {
        setDetails({ ...details, [key]: event.currentTarget.value }); setConfirmed(false);
      }}>
        <option value="">请选择</option><option value="ltr">从左到右</option><option value="rtl">从右到左</option>
      </select> :
      <input name={key} value={details[key]} maxLength={70} placeholder="zh-Hans" disabled={!active} onChange={event => {
        setDetails({ ...details, [key]: event.currentTarget.value }); setConfirmed(false);
      }} />}</label>)}
    {pairs.map((pair, index) => <fieldset key={pair.id} disabled={!active}>
      <legend>对照段落 {index + 1}</legend>
      <label>原文段落 <select name="parallel-source" value={pair.row} onChange={event => update(pair.id, { row: event.currentTarget.value, translation: '' })}>
        <option value="">请选择</option>
        {rows.slice(0, -1).map((row, i) => <option key={i} value={i}>第 {i + 1} 行：{row.slice(0, 80)}</option>)}
      </select></label>
      {pair.row !== '' && <p style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{rows[Number(pair.row)]}</p>}
      <label>译文原样录入 <textarea name="parallel-translation" value={pair.translation} maxLength={16 * 1024} rows={2}
        onChange={event => update(pair.id, { translation: event.currentTarget.value })} /></label>
      {pairs.length > 1 && <button type="button" onClick={() => {
        setPairs(previous => previous.filter(row => row.id !== pair.id)); setConfirmed(false);
      }}>移除此对</button>}
    </fieldset>)}
    {pairs.length < 16 && <button type="button" disabled={!active} onClick={() => {
      const id = serial.current++;
      setPairs(previous => [...previous, { id, row: '', translation: '' }]); setConfirmed(false);
    }}>添加对照段落</button>}
    {!selection && <p>填写语言、方向和相邻的准确译文。每对必须唯一且互不重叠，清单上限 16 KiB。</p>}
    {selection && <pre style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{JSON.stringify(selection, null, 2)}</pre>}
    {selection && style && !command && <p>缺少可用的原稿摘要，或文件名不适用于命令。未提供预览命令。</p>}
    {selection && command && <>
      <label><input type="checkbox" name="parallel-consent" checked={confirmed} onChange={event => {
        if (current()) setConfirmed(event.currentTarget.checked);
      }} /> 我已核对选段、译文、语言和阅读方向。</label>
      {confirmed && <>
        <p>将 UTF-8 清单 parallel.json 保存到原稿目录，再手动运行 PowerShell 命令。命令先检查原稿摘要，再生成本地候选 EPUB；Studio 不执行或发布。</p>
        <label>parallel.json <textarea name="parallel-json" readOnly rows={4} value={JSON.stringify(selection, null, 2)}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="parallel-command" readOnly rows={4} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </>}
  </section>;
}
