import { useRef, useState } from 'react';
import { buildInlineFigurePowerShell } from '../core/authoredPythonHandoff';
import { prepareStudioInlineFigure } from '../core/studioInlineFigure';
import { LESSON_PNG_MAX, verifyLessonImage, type VerifiedLessonImage } from '../core/studioIllustratedLesson';
import { StudioInlineMapLegend } from './StudioInlineMapLegend';

export function StudioInlineFigure({ rows, chapterIndex, sourceName, sourceSha, busy, current, physical }: {
  rows: readonly string[]; chapterIndex: number; sourceName: string; sourceSha?: string; physical?: readonly string[]; busy: boolean; current: () => boolean;
}) {
  const [anchor, setAnchor] = useState(''), [alt, setAlt] = useState(''), [caption, setCaption] = useState('');
  const [image, setImage] = useState<VerifiedLessonImage | null>(null), [status, setStatus] = useState('');
  const [confirmed, setConfirmed] = useState(false), [withLegend, setWithLegend] = useState(false);
  const generation = useRef(0);
  const active = current() && !busy;
  const manifest = active && image && anchor !== '' ? prepareStudioInlineFigure(rows, chapterIndex, Number(anchor), image, alt, caption) : null;
  const command = manifest && sourceSha ? buildInlineFigurePowerShell(sourceName, sourceSha, manifest.png, manifest.sha256) : null;

  async function load(file?: File) {
    const token = ++generation.current;
    setImage(null); setConfirmed(false); setStatus('');
    if (!file || !active) return;
    try {
      if (!file.size || file.size > LESSON_PNG_MAX) throw new Error();
      const bytes = await file.arrayBuffer();
      if (!current() || token !== generation.current) return;
      const verified = bytes.byteLength === file.size ? await verifyLessonImage(file.name, bytes) : null;
      if (!current() || token !== generation.current) return;
      if (!verified) throw new Error();
      setImage(verified);
    } catch {
      if (current() && token === generation.current) setStatus('无法核对 PNG。请选择 8 MiB 以内、文件名便携的本地静态 PNG。');
    }
  }

  return <section aria-label="段后插图预览">
    <p>从已核对的原稿选择一段唯一正文。插图将放在该段之后，不是章首图或底纹。文件仅在本机读取并计算摘要。</p>
    <label>插入位置 <select name="inline-figure-anchor" disabled={!active} value={anchor} onChange={event => {
      setAnchor(event.currentTarget.value); setConfirmed(false);
    }}>
      <option value="">请选择</option>
      {rows.map((row, index) => <option key={index} value={index}>第 {index + 1} 行：{row.slice(0, 80)}</option>)}
    </select></label>
    {anchor !== '' && <p style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{rows[Number(anchor)]}</p>}
    <label>本地 PNG <input name="inline-figure-image" type="file" accept=".png,image/png" disabled={!active} onChange={event => {
      void load(event.currentTarget.files?.[0]); event.currentTarget.value = '';
    }} /></label>
    {image && <p style={{ overflowWrap: 'anywhere' }}>{image.name}，SHA-256：{image.sha256}</p>}
    <label>替代文字 <input name="inline-figure-alt" value={alt} maxLength={1024} disabled={!active} onChange={event => {
      setAlt(event.currentTarget.value); setConfirmed(false);
    }} /></label>
    <label>图注（需要时注明来源及署名） <input name="inline-figure-caption" value={caption} maxLength={1024} disabled={!active} onChange={event => {
      setCaption(event.currentTarget.value); setConfirmed(false);
    }} /></label>
    {status && <p role="status">{status}</p>}
    {!manifest && <p>原文锚点必须唯一；请填写非空的单行替代文字与图注。二者各限 512 字符。</p>}
    {manifest && !command && <p>缺少可用的原稿摘要，或原稿文件名不适用于命令。</p>}
    {physical && sourceSha && <label><input name="inline-figure-map-mode" type="checkbox" checked={withLegend} disabled={!active}
      onChange={event => { if (current()) { setWithLegend(event.currentTarget.checked); setConfirmed(false); } }} />
      配对同一原段中已写好的地图图例</label>}
    {withLegend && physical && sourceSha && manifest && <StudioInlineMapLegend rows={rows} physical={physical} anchor={Number(anchor)}
      figure={manifest} sourceName={sourceName} sourceSha={sourceSha} current={current} busy={busy} />}
    {!withLegend && manifest && command && <>
      <label><input type="checkbox" name="inline-figure-consent" checked={confirmed} onChange={event => {
        if (current()) setConfirmed(event.currentTarget.checked);
      }} /> 我已核对插图、位置、替代文字和图注，确认素材可用于此次预览。</label>
      {confirmed && <>
        <p>将原稿、原名 PNG 和 UTF-8 清单 inline-figure.json 放在同一目录，手动运行命令。命令先核对两个本地文件的摘要；Studio 不执行、上传或发布。</p>
        <label>inline-figure.json <textarea name="inline-figure-json" readOnly rows={4} value={JSON.stringify(manifest, null, 2)}
          onFocus={event => event.currentTarget.select()} /></label>
        <label>PowerShell 预览命令 <textarea name="inline-figure-command" readOnly rows={4} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </>}
  </section>;
}
