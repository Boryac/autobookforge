import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { codeExampleDigest } from '../core/authoredCodeExampleManifest';
import { prepareMapPlateManifest, MAP_PLATE_STYLES, type MapInlineFigure, type MapPlateStyle } from '../core/authoredMapPlateManifest';
import { buildMapPlatePowerShell } from '../core/authoredPythonHandoff';

export function StudioInlineMapLegend({ rows, physical, anchor, figure, sourceName, sourceSha, current, busy }: {
  rows: readonly string[]; physical: readonly string[]; anchor: number; figure: MapInlineFigure;
  sourceName: string; sourceSha: string; current: () => boolean; busy: boolean;
}) {
  const [count, setCount] = useState(''), [style, setStyle] = useState<MapPlateStyle>('literary');
  const [confirmed, setConfirmed] = useState(false), [command, setCommand] = useState(''), [status, setStatus] = useState('');
  const generation = useRef(0);
  function reset() { setConfirmed(false); setCommand(''); setStatus(''); return ++generation.current; }
  const { after_paragraph, alt, caption, png, sha256, chapter_index } = figure;
  useLayoutEffect(() => { reset(); return () => { generation.current++; }; },
    [after_paragraph, alt, caption, png, sha256, chapter_index, sourceName, sourceSha]);
  const selected = useMemo(() => current() && count ? prepareMapPlateManifest(rows, physical, anchor, Number(count), figure) : null,
    [rows,physical,anchor,count, after_paragraph, alt, caption, png, sha256, chapter_index, current]);

  async function consent(yes: boolean) {
    const token = reset();
    if (!yes || !selected || !current() || busy) return;
    setConfirmed(true);
    try {
      const encoder = new TextEncoder();
      const [figureSha, legendSha] = await Promise.all([
        codeExampleDigest(encoder.encode(selected.figureJson)), codeExampleDigest(encoder.encode(selected.legendJson)),
      ]);
      const result = buildMapPlatePowerShell(sourceName,sourceSha,figure.png,figure.sha256,figureSha,legendSha,style);
      if (!current() || token !== generation.current) return;
      if (result) setCommand(result);
      else throw new Error();
    } catch {
      if (current() && token === generation.current) { setConfirmed(false); setStatus('无法核对文件名或摘要，未生成命令。'); }
    }
  }
  function save(name: string, json: string) {
    if (!current() || busy || !command || !confirmed) return;
    const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = name; document.body.append(link);
    try { link.click(); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
  }

  return <section aria-label="地图图例预览">
    <p>所选原段之后必须紧接原文图例标题，再接 2–8 条不同的原文图例。按物理行核对，不跳过空行或代码围栏，也不推断地名、图标或坐标。</p>
    <label>原文图例条数 <select name="map-plate-legend-count" value={count} disabled={busy} onChange={event => {
      if (current()) { setCount(event.currentTarget.value); reset(); }
    }}><option value="">请选择条数</option>{[2, 3, 4, 5, 6, 7, 8].map(value =>
      <option key={value} value={value}>{value} 条</option>)}</select></label>
    {count && !selected && <p role="status">未核对唯一且连续的原文位置。请检查空行、重复段、图例标题和围栏。</p>}
    {selected && <>
      <p>原始 TXT 第 {selected.start}–{selected.end} 行；PNG SHA-256：<code>{figure.sha256}</code></p>
      <p>原段：{selected.manifest.after_paragraph}</p>
      <h4>{selected.manifest.legend_title}</h4>
      <ol>{selected.manifest.legend_rows.map(line => <li key={line}>{line}</li>)}</ol>
      <label>地图预览样式 <select name="map-plate-style" value={style} disabled={busy} onChange={event => {
        const next = MAP_PLATE_STYLES.find(value => value === event.currentTarget.value);
        if (next && current()) { reset(); setStyle(next); }
      }}><option value="literary">文艺（对照）</option><option value="mapplate">地图图例（候选）</option></select></label>
      <label><input type="checkbox" name="map-plate-consent" checked={confirmed} disabled={busy}
        onChange={event => { void consent(event.currentTarget.checked); }} /> 我已核对原稿位置、PNG、替代文字、图注、图例顺序及样式</label>
      {command && !busy && current() && <>
        <p>将下载的两个清单、原始 TXT 和 PNG 放在同一文件夹，手动运行命令后只生成新的 EPUB 预览。Studio 不执行、不修改原稿，也不核实地理或授权。</p>
        <button type="button" onClick={() => save('map-image.json',selected.figureJson)}>下载地图插图 JSON</button>
        <button type="button" onClick={() => save('map-legend.json',selected.legendJson)}>下载地图图例 JSON</button>
        <label>PowerShell 预览命令 <textarea name="map-plate-command" readOnly rows={6} value={command}
          onFocus={event => event.currentTarget.select()} /></label>
      </>}
    </>}
    {status && <p role="status">{status}</p>}
  </section>;
}
