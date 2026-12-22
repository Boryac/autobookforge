import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from 'react';
import { useStudio } from '../../state/store';
import { browserPrintProof, printSpec, type PrintSpread, type RectMm, type Trim } from '../../core/printProof';
import { api, isTauri } from '../../ipc';

export function PrintPreview({ count, pageBody }: { count: number; pageBody: (page: number) => ReactNode }) {
  const { lang } = useStudio();
  const label = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [trim, setTrim] = useState<Trim>('a5');
  const [number, setNumber] = useState(0);
  const max = Math.floor(count / 2);
  const index = Math.min(number, max);
  const spec = useMemo(() => printSpec(trim, Math.max(count, 1)), [trim, count]);
  const [resolved, setResolved] = useState<{ spec: typeof spec; index: number; proof: PrintSpread | null } | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    let active = true;
    api.printProof(spec, index).then(
      proof => { if (active) setResolved({ spec, index, proof }); },
      () => { if (active) setResolved({ spec, index, proof: null }); },
    );
    return () => { active = false; };
  }, [spec, index]);

  const current = resolved?.spec === spec && resolved.index === index;
  const proof = isTauri() ? (current ? resolved?.proof : undefined) : browserPrintProof(spec, index);
  const pct = (v: number, total: number) => `${100 * v / total}%`;
  const place = (box: RectMm): CSSProperties => ({
    position: 'absolute',
    left: pct(box.x, proof?.bleed.width ?? 1),
    top: pct(box.y, proof?.bleed.height ?? 1),
    width: pct(box.width, proof?.bleed.width ?? 1),
    height: pct(box.height, proof?.bleed.height ?? 1),
    boxSizing: 'border-box',
  });
  return (
    <section style={{ width: '100%', padding: 12, boxSizing: 'border-box' }} aria-label={label('印前对页仿真', 'Facing-page print simulation')}>
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'center', marginBottom: 10 }}>
        <label>{label('开本 ', 'Trim ')}
          <select value={trim} onChange={e => setTrim(e.target.value as Trim)}>
            <option value="a5">A5 · 148 × 210 mm</option>
            <option value="b5">B5 · 176 × 250 mm</option>
            <option value="trade">6 × 9 in</option>
          </select>
        </label>
        <button className="btn-secondary" disabled={index === 0} onClick={() => setNumber(index - 1)} aria-label={label('上一跨页', 'Previous spread')}>‹</button>
        <output>{index + 1} / {max + 1}</output>
        <button className="btn-secondary" disabled={index >= max} onClick={() => setNumber(index + 1)} aria-label={label('下一跨页', 'Next spread')}>›</button>
      </div>
      <p style={{ fontSize: 12 }}>{label('按当前章节估算分页，不代表最终 Typst PDF。红：出血；紫：装订线；蓝：版心。', 'Pagination is estimated for this chapter, not the final Typst PDF. Red: bleed; purple: fold; blue: content box.')}</p>
      {proof ? <>
        <div style={{ position: 'relative', border: '1px dashed #9f1239', background: '#fde8eb', aspectRatio: `${proof.bleed.width} / ${proof.bleed.height}`, maxWidth: 980, margin: 'auto', overflow: 'hidden' }}>
          {[proof.left, proof.right].map((page, i) => (
            <div key={i}>
              <div style={{ ...place(page.trim), background: '#fff', border: '1px solid #334155' }} />
              {page.number !== null && <div style={{ ...place(page.content), border: '1px dashed #0369a1', color: '#1e293b', overflow: 'hidden', padding: '3%', fontSize: 12 }}>
                {pageBody(page.number)}
              </div>}
              {page.number !== null && <span aria-hidden style={{ position: 'absolute', left: pct(page.trim.x + page.trim.width / 2, proof.bleed.width), top: pct(page.content.y + page.content.height + 1, proof.bleed.height), color: '#334155', transform: 'translateX(-50%)', fontSize: 11 }}>{page.number}</span>}
            </div>
          ))}
          <span aria-hidden style={{ position: 'absolute', top: 0, bottom: 0, left: pct(proof.fold_x_mm, proof.bleed.width), borderLeft: '1px dashed #7c3aed' }} />
        </div>
        <p style={{ fontSize: 12 }}>{label('出血 ', 'Bleed ')}{spec.bleed_mm} mm · {label('章节纸芯估厚 ', 'Estimated chapter paper block ')}{proof.estimated_spine_mm.toFixed(2)} mm</p>
      </> : <p role={proof === null ? 'alert' : 'status'}>{proof === null ? label('无法生成对页。', 'Could not produce a print spread.') : label('正在生成对页…', 'Preparing the print spread…')}</p>}
    </section>
  );
}
