import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import {
  buildStudioFxlCommand, checkStudioFxlPng, FXL_MANIFEST_MAX, FXL_PNG_MAX, readStudioFxlPlan, studioFxlSha256, studioFxlTotals,
  type StudioFxlPlan, type StudioFxlPng,
} from '../core/studioFixedLayoutPlan';

type CurrentPlan = { plan: StudioFxlPlan; filename: string; sha256: string; current: () => boolean };
const coordinate = (box: { x: number; y: number; width: number; height: number }) =>
  'x=' + box.x + '，y=' + box.y + '，宽=' + box.width + '，高=' + box.height;

export function StudioFixedLayoutPlan() {
  const { busy, captureStudioBuild } = useStudio();
  const [open,setOpen] = useState(false);
  const [currentPlan,setCurrentPlan] = useState<CurrentPlan | null>(null);
  const [images,setImages] = useState<StudioFxlPng[]>([]);
  const [reading,setReading] = useState(false);
  const [showCommand,setShowCommand] = useState(false);
  const [status,setStatus] = useState('');
  const generation = useRef(0), pendingImages = useRef(0), output = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => () => { generation.current++; pendingImages.current++; }, []);
  const active = currentPlan?.current() ? currentPlan : null;
  const totals = active && studioFxlTotals(active.plan,images);
  const command = showCommand && active ? buildStudioFxlCommand(active.filename,active.plan,images) : null;

  function clear() {
    generation.current++; pendingImages.current++;
    setCurrentPlan(null); setImages([]); setReading(false); setShowCommand(false); setStatus('');
  }

  async function readPlan(file?: File) {
    clear();
    if (!file || busy) return;
    const token = generation.current, revision = captureStudioBuild();
    const current = () => generation.current === token && revision();
    if (!file.name.toLowerCase().endsWith('.json') || !file.size || file.size > FXL_MANIFEST_MAX) {
      setStatus('请选择 24 KiB 内的原固定版式 JSON 清单。'); return;
    }
    try {
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      const plan = readStudioFxlPlan(bytes);
      if (!plan) {
        setStatus('清单字段、坐标、原文注音位置或文字容量不符合固定版式规则。未核对任何图片。'); return;
      }
      const sha256 = await studioFxlSha256(bytes);
      if (current()) setCurrentPlan({ plan, filename: file.name, sha256, current });
    } catch { if (current()) setStatus('无法读取原固定版式清单。'); }
  }

  async function readImages(files: File[]) {
    const token = ++pendingImages.current;
    setImages([]); setShowCommand(false); setStatus('');
    if (!active?.current() || !files.length || busy) return;
    const current = () => pendingImages.current === token && active.current();
    const expected = new Set(active.plan.pages.map(page => page.png));
    if (files.length !== expected.size || new Set(files.map(file => file.name)).size !== expected.size ||
        files.some(file => !expected.has(file.name) || !file.size || file.size > FXL_PNG_MAX)) {
      setStatus('请一次选择所有不同的登记 PNG；文件名须一一对应、大小各在 4 MiB 内。'); return;
    }
    setReading(true);
    try {
      const checked: StudioFxlPng[] = [];
      for (const file of files) {
        const result = await checkStudioFxlPng(active.plan,file.name,await file.arrayBuffer());
        if (!current()) return;
        if (!result) { setStatus('至少一张 PNG 的原字节摘要、静态结构或尺寸不符。'); return; }
        checked.push(result);
      }
      if (!studioFxlTotals(active.plan,checked)) {
        setStatus('按页累计的 PNG 超出字节或像素预算。');
        return;
      }
      setImages(checked);
      setStatus('已核对 PNG 原字节和尺寸上限；尚未由 CLI 解码或导出。');
    } catch { if (current()) setStatus('无法读取所选本地 PNG。'); }
    finally { if (pendingImages.current === token) setReading(false); }
  }

  async function copy() {
    if (!command || !active?.current() || busy || reading) return;
    try {
      await navigator.clipboard.writeText(command);
      if (active.current()) setStatus('已复制导出命令，未执行。');
    } catch {
      if (active.current()) {
        output.current?.focus(); output.current?.select();
        setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }

  return <section aria-label="本地固定版式清单核对" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={open} onClick={() => {
      clear(); setOpen(!open);
    }}>核对固定版式与儿童区注音</button>
    {open && <>
      <p>核对作者已提供的图页清单、坐标和 PNG，不猜测位置、图像或拼音。这里不是固定页渲染、阅读器或印刷验收。</p>
      <label>原固定版式 JSON <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { void readPlan(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      {active && <>
        <p>{active.plan.title} · {active.plan.language} · {active.plan.pages.length} 页</p>
        <p>原清单 SHA-256：<code>{active.sha256}</code></p>
        <ol aria-label="固定版式页与注音">
          {active.plan.pages.map(page => <li key={page.label}>
            <details><summary>{page.label} · {page.width} × {page.height} px · {page.png}</summary>
              <dl><dt>原图框坐标</dt><dd>{coordinate(page.image)}</dd>
                <dt>原图注框坐标与原文</dt><dd>{coordinate(page.captionBox)}；{page.caption}（保守容量 {page.captionCapacity}）</dd>
                <dt>原图替代文字</dt><dd>{page.alt}</dd>
                <dt>清单记录的图片 SHA-256</dt><dd><code>{page.sha256}</code></dd>
                {page.child && <><dt>原儿童区坐标与原文</dt><dd>{coordinate(page.child.box)}；{page.child.text}
                  （保守估算 {page.child.measured}/{page.child.capacity}）</dd></>}
                {page.parent && <><dt>原家长区坐标与原文</dt><dd>{coordinate(page.parent.box)}；{page.parent.text}
                  （保守估算 {page.parent.measured}/{page.parent.capacity}）</dd></>}
              </dl>
              {!!page.child?.ruby.length && <table>
                <caption>作者已写入的儿童区注音（从 0 开始的 Unicode 字符位置）</caption>
                <thead><tr><th scope="col">位置</th><th scope="col">原词</th><th scope="col">原注音</th></tr></thead>
                <tbody>{page.child.ruby.map(row => <tr key={row.start}><td>{row.start}</td><td>{row.base}</td><td>{row.reading}</td></tr>)}</tbody>
              </table>}
            </details>
          </li>)}
        </ol>
        <label>选择清单引用的全部本地 PNG <input type="file" accept=".png,image/png" multiple disabled={busy || reading}
          onChange={event => { void readImages(Array.from(event.currentTarget.files ?? [])); event.currentTarget.value = ''; }} /></label>
        {reading && <p role="status">正在逐张核对原始文件字节。</p>}
        {totals && <p>按页总计：{totals.bytes} 字节，{totals.pixels} 像素（未进行完整解码）。</p>}
        <button type="button" disabled={busy || reading || !totals} onClick={() => {
          if (active.current()) { setShowCommand(true); setStatus(''); }
        }}>预览本地固定版式导出命令</button>
        {showCommand && !command && <p>文件名不能安全用于自动生成的 PowerShell 命令，请参照工具说明手动运行。</p>}
        {command && <section aria-label="本地固定版式导出命令">
          <p>把原清单和同名 PNG 保持相邻，在该目录手动运行。CLI 会重新核对、解码并生成新的 EPUB，不覆盖已有成品。</p>
          <label>PowerShell 固定版式命令 <textarea ref={output} value={command} readOnly rows={3} spellCheck={false} /></label>
          <button type="button" disabled={busy} onClick={() => void copy()}>复制固定版式导出命令</button>
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
