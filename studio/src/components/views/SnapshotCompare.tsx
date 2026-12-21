import { useLayoutEffect, useId, useRef, useState } from 'react';
import type { CSSProperties } from 'react';
import { clampRatio, compareInputs, isolateSnapshotHtml, wipeClip } from '../../core/snapshotCompare';
import type { SnapshotInput, SnapshotRenderer } from '../../core/snapshotCompare';
import { previewQueue } from '../../core/previewQueue';

interface Props { before: SnapshotInput | null; after: SnapshotInput | null; render: SnapshotRenderer }
interface Captured { before: SnapshotInput; after: SnapshotInput; first: string; second: string }
const frameStyle: CSSProperties = { display:'block', width:'100%', height:460, border:0, background:'white' };
const boxes: CSSProperties = { display:'flex', flexWrap:'wrap', gap:12 };
const box: CSSProperties = { flex:'1 1 280px', minWidth:0, border:'1px solid var(--line, #ccc)', borderRadius:8, overflow:'hidden', margin:0 };
const chromeless: CSSProperties = { width:'100%', height:'100%', border:0, background:'white', pointerEvents:'none', display:'block' };
const match = (saved: SnapshotInput, latest: SnapshotInput | null) => latest &&
  saved.sourceId===latest.sourceId && saved.label===latest.label && saved.ast===latest.ast && saved.options===latest.options;

const same = (saved: SnapshotInput | null, current: SnapshotInput | null) =>
  saved === null ? current === null : !!match(saved,current);
async function renderSide(input: SnapshotInput, render: SnapshotRenderer, live: () => boolean) {
  const raw = await render(structuredClone(input.ast),structuredClone(input.options));
  return live() ? isolateSnapshotHtml(raw,input.ast.language) : undefined;
}


export function SnapshotCompare({before,after,render}: Props) {
  const [capture,setCapture] = useState<Captured|null>(null);
  const [pending,setPending] = useState<{before: SnapshotInput; after: SnapshotInput} | null>(null);
  const [failure,setFailure] = useState<{before: SnapshotInput; after: SnapshotInput; message: string} | null>(null);
  const [view,setView] = useState<'side'|'wipe'>('side');
  const [ratio,setRatio] = useState(50);
  const [viewport, setViewport] = useState<'workspace' | '320' | '768'>('workspace');
  const viewportId = useId();
  const width = viewport === 'workspace' ? undefined : Number(viewport);
  const scroll: CSSProperties = { maxWidth: '100%', minWidth: 0, overflowX: 'auto' };
  const latest = useRef(0);
  const owner = useRef(Symbol('snapshot comparison'));
  const inputs = useRef({before,after,render});
  const titleId = useId();
  const ratioId = useId();
  const modeDescription = useId();
  // Match semantic input references rather than freshly created wrapper props.
  // Invalidate before either side can present output from an older draft/settings.
  useLayoutEffect(()=>{
    const previous=inputs.current;
    inputs.current={before,after,render};
    if (!same(previous.before,before) || !same(previous.after,after) || previous.render!==render) {
      latest.current+=1;
      previewQueue.cancel(owner.current);
      setCapture(null);setPending(null);setFailure(null);
    }
  });
  useLayoutEffect(()=>{
    const id=owner.current;
    return ()=>{latest.current+=1;previewQueue.cancel(id);};
  },[]);
  const pair = compareInputs(before,after);
  const current = capture && match(capture.before,before) && match(capture.after,after) ? capture : null;
  const busy = pending && match(pending.before,before) && match(pending.after,after);
  const error = failure && match(failure.before,before) && match(failure.after,after) ? failure.message : null;
  const older = before?.label.trim() || '优化前';
  const newer = after?.label.trim() || '优化后';
  const frame = (label: string, html:string, style: CSSProperties, decorative=false) =>
    <iframe title={label} srcDoc={html} sandbox="" referrerPolicy="no-referrer"
      aria-hidden={decorative || undefined} tabIndex={decorative ? -1 : undefined} style={width ? { ...style, width, maxWidth: 'none' } : style} />;
  async function generate() {
    if (pair!=='ready' || !before || !after) return;
    const job=++latest.current;
    setCapture(null);setPending({before,after});setFailure(null);
    try {
      const result = await previewQueue.enqueue(owner.current,async stillQueued=>{
        const live = () => stillQueued() && job===latest.current;
        if (!live()) return undefined;
        // Release the first raw HTML and AST clone before starting the revised render.
        const first = await renderSide(before,render,live);
        if (first===undefined || !live()) return undefined;
        const second = await renderSide(after,render,live);
        if (second===undefined || !live()) return undefined;
        return {before,after,first,second};
      });
      if (result && job===latest.current) setCapture(result);
    } catch {
      if (job===latest.current) setFailure({before,after,message:'无法生成安全预览。请重试，或选择较短的书稿。'});
    } finally {
      if (job===latest.current) setPending(null);
    }
  }

  return <section aria-labelledby={titleId} aria-busy={!!busy} style={{ minWidth: 0, maxWidth: '100%' }}>
    <h3 id={titleId}>版式快照对比</h3>
    <div style={{display:'flex',gap:8,flexWrap:'wrap',alignItems:'center'}}>
      <button type="button" className="btn" onClick={()=>void generate()} disabled={pair!=='ready'||!!busy}>生成对比快照</button>
      {current && <>
        <label htmlFor={viewportId}>比较视口</label>
        <select id={viewportId} value={viewport} onChange={e => {
          const value = e.target.value;
          if (value === 'workspace' || value === '320' || value === '768') setViewport(value);
        }}>
          <option value="workspace">工作区宽度</option><option value="320">320 px</option><option value="768">768 px</option>
        </select>
        <button type="button" className="btn" aria-pressed={view==='side'} onClick={()=>setView('side')}>并排</button>
        <button type="button" className="btn" aria-pressed={view==='wipe'} onClick={()=>setView('wipe')}>分割滑块</button>
      </>}
    </div>
    {pair==='empty' && <p>需要两份明确选定的快照。先导入原稿，再选择要比较的版本。</p>}
    {pair==='unidentified' && <p role="status">缺少原稿标识，无法确认两份快照来自同一书稿。</p>}
    {pair==='mismatch' && <p role="status">两份快照来自不同书稿，请选择同一原稿的两个版本。</p>}
    {pair==='ready' && !current && !busy && !error && <p>将使用两侧分别指定的排版选项，不会修改原稿。</p>}
    {busy && <p role="status">正在渲染两份快照…</p>}
    {error && <p role="alert">{error}</p>}
    {current && <>
      {width && <p>两侧使用相同的 CSS 视口，不代表真实阅读器测试。</p>}
      {current.first===current.second && <p role="status">两次渲染的预览内容相同。</p>}
      <div style={{...boxes,marginTop:12}} aria-label="快照来源">
        <p><strong>{older}</strong>：{current.before.ast.title || '未命名书稿'}</p>
        <p><strong>{newer}</strong>：{current.after.ast.title || '未命名书稿'}</p>
      </div>
      {view==='side' ? <div style={scroll} tabIndex={width ? 0 : undefined}><div style={width ? { ...boxes, flexWrap: 'nowrap', width: 2 * width + 16 } : boxes}>
        <figure style={width ? { ...box, width, flex: `0 0 ${width}px`, boxSizing: 'content-box' } : box}>{frame(older,current.first,frameStyle)}</figure>
        <figure style={width ? { ...box, width, flex: `0 0 ${width}px`, boxSizing: 'content-box' } : box}>{frame(newer,current.second,frameStyle)}</figure>
      </div></div> : <div style={{display:'grid',gap:8,minWidth:0}}>
        <label htmlFor={ratioId}>分割位置：{older} {ratio}% / {newer} {100-ratio}%</label>
        <input id={ratioId} type="range" min={0} max={100} step={1} value={ratio}
          aria-describedby={modeDescription} aria-valuetext={older+' '+ratio+'%，'+newer+' '+(100-ratio)+'%'}
          onChange={e=>setRatio(clampRatio(e.target.valueAsNumber))} />
        <p id={modeDescription}>方向键微调，Home / End 移至两端。滑块固定比较同一可视区域；滚动正文请切回并排。</p>
        <div style={scroll} tabIndex={width ? 0 : undefined}><div aria-hidden="true" style={{ width, boxSizing: 'content-box', height:460,position:'relative',overflow:'hidden',border:'1px solid var(--line, #ccc)',borderRadius:8 }}>
          {frame(newer,current.second,chromeless,true)}
          {frame(older,current.first,{...chromeless,position:'absolute',inset:0,clipPath:wipeClip(ratio)},true)}
          <div style={{position:'absolute',insetBlock:0,left:ratio+'%',width:2,background:'var(--accent, #6953a3)',pointerEvents:'none'}} />
        </div></div>
      </div>}
    </>}
  </section>;
}
