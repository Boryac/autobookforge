
import { useState } from 'react';
import { buildTranscriptCompositionPowerShell } from '../core/authoredPythonHandoff';
import type { StoredCompositionSelection } from '../core/authoredCompositionManifest';

export function isTranscriptPair(selections: readonly StoredCompositionSelection[]) {
  return selections.length === 2 && selections[0].index === selections[1].index &&
    selections.some(item => item.kind === 'chat') && selections.some(item => item.kind === 'sidenote');
}

export function StudioTranscriptCompositionPreview({ selections, sourceName, sourceSha, designSha, busy, current }: {
  selections: readonly StoredCompositionSelection[];
  sourceName: string; sourceSha: string; designSha: string; busy: boolean; current: () => boolean;
}) {
  const [consent, setConsent] = useState(false);
  if (!isTranscriptPair(selections)) return null;
  const chat = selections.find(item => item.kind === 'chat')!;
  const note = selections.find(item => item.kind === 'sidenote')!;
  if (!chat.chatSides || chat.chatSides.length * 2 !== chat.rows.length) return null;
  const command = !busy && current() ? buildTranscriptCompositionPowerShell(sourceName, sourceSha, designSha,
    selections.map(item => ({ name: item.name, sha: item.sha256 ?? '' }))) : null;
  return <section aria-label="对录与旁注核对" style={{ overflowWrap: 'anywhere' }}>
    <h3>对录（transcriptfolio）</h3>
    <dl>{chat.chatSides.map((side, index) => <div key={index}>
      <dt>{chat.rows[index * 2]}（{side === 'left' ? '左侧' : '右侧'}）</dt>
      <dd>{chat.rows[index * 2 + 1]}</dd>
    </div>)}
      <dt>旁注对应段落</dt><dd>{note.rows[0]}</dd>
      <dt>旁注原文</dt><dd>{note.rows[1]}</dd>
    </dl>
    <p>对录保留左右标注，正文仍按原文顺序排成单栏。说话人以文字标明，不用颜色代替。</p>
    {!command ? <p>原稿、组合清单及两份子清单均须具备已核对的摘要；未提供预览命令。</p> :
      <label><input type="checkbox" name="transcript-consent" checked={consent} onChange={event => {
        if (current()) setConsent(event.currentTarget.checked);
      }} /> 我已核对说话人、位置标注、正文与旁注，使用对录样式。</label>}
    {command && consent && <>
      <p>把下载的原样 design.json、两个原样子清单和 TXT 放到同一目录，手动运行命令。Studio 不执行或发布。</p>
      <label>PowerShell 预览命令 <textarea name="transcript-command" value={command} rows={5} readOnly
        onFocus={event => event.currentTarget.select()} /></label>
    </>}
  </section>;
}
