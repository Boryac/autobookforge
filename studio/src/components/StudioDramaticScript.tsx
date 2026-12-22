import { useState } from 'react';
import { buildPromptbookPowerShell } from '../core/authoredPythonHandoff';
import { prepareDramaticScript, type ScriptKind } from '../core/studioDramaticScript';

export function StudioDramaticScript({ rows, chapterIndex, sourceName, sourceSha, busy, current }: {
  rows: readonly string[]; chapterIndex: number; sourceName: string; sourceSha?: string; busy: boolean; current: () => boolean;
}) {
  const [start, setStart] = useState('');
  const [kinds, setKinds] = useState<ScriptKind[]>([]);
  const [confirmed, setConfirmed] = useState(false);
  const taken = kinds.reduce((count, kind) => count + (kind === 'speech' ? 2 : 1), 0);
  const next = Number(start) + taken;
  const valid = current() && !busy;
  const plan = start !== '' && valid ? prepareDramaticScript(rows, chapterIndex, Number(start), kinds) : null;
  const command = plan && sourceSha ? buildPromptbookPowerShell(sourceName, sourceSha) : null;

  function append(kind: ScriptKind) {
    if (!valid || start === '' || kinds.length >= 16 || rows.length - next < (kind === 'speech' ? 2 : 1)) return;
    setKinds([...kinds, kind]); setConfirmed(false);
  }

  return <section aria-label="剧本场记选段">
    <p>从已核对的原稿选择连续段落。对白按原稿中的「角色提示、台词」两段配对；舞台提示占一段。不自动推断或改写。</p>
    <label>选段起始行 <select name="script-start" disabled={!valid} value={start} onChange={event => {
      setStart(event.currentTarget.value); setKinds([]); setConfirmed(false);
    }}>
      <option value="">请选择</option>
      {rows.slice(0, -1).map((row, index) =>
        <option key={index} value={index}>第 {index + 1} 行：{row.slice(0, 80)}</option>)}
    </select></label>
    {start !== '' && <>
      <p>下一行：{next < rows.length ? rows[next] : '已到章末'}</p>
      <button type="button" disabled={!valid || kinds.length >= 16 || next + 2 > rows.length}
        onClick={() => append('speech')}>将接下来两段设为对白</button>
      <button type="button" disabled={!valid || kinds.length >= 16 || next + 1 > rows.length}
        onClick={() => append('direction')}>将下一段设为舞台提示</button>
      {kinds.length > 0 && <button type="button" disabled={!valid} onClick={() => {
        setKinds(kinds.slice(0, -1)); setConfirmed(false);
      }}>撤销上一项</button>}
      <ol aria-label="已标注的剧本段落" style={{ overflowWrap: 'anywhere' }}>
        {kinds.map((kind, index) => {
          const first = Number(start) + kinds.slice(0, index).reduce((total, previous) => total + (previous === 'speech' ? 2 : 1), 0);
          return <li key={index}>{kind === 'speech' ? <>角色：{rows[first]}<br />台词：{rows[first + 1]}</> :
            <>舞台提示：{rows[first]}</>}</li>;
        })}
      </ol>
      {!plan && kinds.length > 0 && <p>选段至少包含一组对白，且连续原文须在本章唯一。清单上限 16 KiB。</p>}
    </>}
    {plan && !command && <p>无法绑定原稿摘要或文件名不可用于命令，本次不提供预览命令。</p>}
    {plan && command && <>
      <label><input type="checkbox" name="script-consent" checked={confirmed} onChange={event => {
        if (current()) setConfirmed(event.currentTarget.checked);
      }} /> 我已核对原稿、对白与舞台提示。</label>
      {confirmed && <>
        <p>在原稿目录保存 UTF-8 清单 script.json 后手动运行命令。命令先核对原稿摘要，再生成本地候选 EPUB；Studio 不执行或发布。</p>
        <label>script.json <textarea name="script-json" readOnly rows={4} value={JSON.stringify(plan, null, 2)}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="script-command" readOnly rows={4} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </>}
  </section>;
}
