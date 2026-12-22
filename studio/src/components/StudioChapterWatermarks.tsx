import { useLayoutEffect, useRef, useState } from 'react';
import type { BookAst } from '../types';
import { useStudio } from '../state/store';
import {
  buildStudioWatermarks, studioWatermarkMatchesChapter, verifyStudioWatermarkFiles, verifyStudioWatermarkPool,
  WATERMARK_EVIDENCE_MAX, WATERMARK_JSON_MAX, WATERMARK_PNG_MAX,
  type CheckedStudioWatermark, type RegisteredStudioWatermark, type StudioWatermarkPool,
} from '../core/studioChapterWatermarks';

function WatermarkAssetCheck({ asset, current, busy, chosen, onChange }: {
  asset: RegisteredStudioWatermark; current: () => boolean; busy: boolean; chosen: boolean;
  onChange: (result: CheckedStudioWatermark | null) => void;
}) {
  const [png, setPng] = useState<File | null>(null);
  const [evidence, setEvidence] = useState<File | null>(null);
  const [error, setError] = useState('');
  const generation = useRef(0);
  useLayoutEffect(() => () => { generation.current++; }, []);
  async function verify() {
    if (!png || !evidence || !current() || busy) return;
    const token = ++generation.current;
    setError('');
    const valid = () => token === generation.current && current();
    if (png.size > WATERMARK_PNG_MAX || evidence.size > WATERMARK_EVIDENCE_MAX || png.name !== asset.native.png) {
      setError('PNG 文件名或文件大小不符合原记录。'); return;
    }
    try {
      const raster = await png.arrayBuffer();
      if (!valid()) return;
      const proof = await evidence.arrayBuffer();
      if (!valid()) return;
      const checked = await verifyStudioWatermarkFiles(asset, png.name, raster, proof);
      if (!valid()) return;
      if (!checked) { setError('PNG 或来源证据与原摘要不符，或 PNG 结构超过上限。'); return; }
      onChange(checked);
    } catch { if (valid()) setError('无法读取或核对这些本地文件。'); }
  }
  function changed() { generation.current++; setError(''); onChange(null); }

  return <li>
    <fieldset>
      <legend>{asset.native.chapter_index} · {asset.native.chapter_title}</legend>
      <p>已登记文件：<code>{asset.native.png}</code> · 署名：{asset.native.credit}</p>
      <p>来源记录：<code>{asset.assetId}</code> · {asset.openAssetId ? '外部素材记录 ' + asset.openAssetId : '原程序素材记录'}</p>
      <label>选择登记 PNG <input type="file" accept=".png,image/png" disabled={busy}
        onChange={event => { changed(); setPng(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <label>选择原来源证据 <input type="file" disabled={busy}
        onChange={event => { changed(); setEvidence(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <button type="button" disabled={busy || !png || !evidence || chosen} onClick={() => void verify()}>核对并选择此章底纹</button>
      {chosen && <button type="button" disabled={busy} onClick={changed}>取消选择此章</button>}
      {error && <p role="status">{error}</p>}
    </fieldset>
  </li>;
}

export function StudioChapterWatermarks({ source }: { source: BookAst }) {
  const { dirty, importOrigin, busy, captureStudioBuild } = useStudio();
  const [open, setOpen] = useState<(() => boolean) | null>(null);
  const [receipt, setReceipt] = useState<File | null>(null);
  const [manifest, setManifest] = useState<File | null>(null);
  const [receiptPin, setReceiptPin] = useState('');
  const [pool, setPool] = useState<StudioWatermarkPool | null>(null);
  const [selected, setSelected] = useState<CheckedStudioWatermark[]>([]);
  const [sameScope, setSameScope] = useState(false);
  const [review, setReview] = useState<ReturnType<typeof buildStudioWatermarks>>(null);
  const [status, setStatus] = useState('');
  const generation = useRef(0);
  useLayoutEffect(() => () => { generation.current++; }, [source]);
  if (dirty || importOrigin !== 'desktop-local' || source.source_kind !== 'txt' || source.chapters.length < 2) return null;
  const active = open?.() ? open : null;

  function invalidate() {
    generation.current++; setPool(null); setSelected([]); setSameScope(false); setReview(null); setStatus('');
  }

  async function verifyPool() {
    if (!receipt || !manifest || !active?.() || busy) return;
    invalidate();
    const token = generation.current;
    const valid = () => token === generation.current && active();
    if (receipt.size > WATERMARK_JSON_MAX || manifest.size > WATERMARK_JSON_MAX) {
      setStatus('准备回执和原底纹清单均须在 16 KiB 内。'); return;
    }
    try {
      const report = await receipt.arrayBuffer();
      if (!valid()) return;
      const originalManifest = await manifest.arrayBuffer();
      if (!valid()) return;
      const approved = await verifyStudioWatermarkPool(report, receiptPin.trim(), manifest.name, originalManifest);
      if (!valid()) return;
      if (!approved) { setStatus('准备回执或原底纹清单与所填摘要不符，或者记录格式不支持。'); return; }
      setPool(approved);
      if (approved.assets.filter(row => studioWatermarkMatchesChapter(source, row)).length < 2)
        setStatus('不足两条原放置记录与当前章号及章名精确一致；请重新准备，而非改用其他章节。');
    } catch { if (valid()) setStatus('无法读取文件或进行本地摘要检查。'); }
  }

  function download() {
    if (!active?.() || !pool || !sameScope || !review || busy) return;
    const exact = buildStudioWatermarks(source, selected);
    if (!exact) return;
    const bytes = new TextEncoder().encode(JSON.stringify(exact, null, 2) + '\n');
    if (bytes.byteLength > WATERMARK_JSON_MAX) return;
    const link = document.createElement('a');
    const url = URL.createObjectURL(new Blob([bytes], { type: 'application/json' }));
    link.href = url; link.download = 'studio-watermarks.json'; document.body.append(link);
    try { link.click(); }
    finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url), 1000); }
    setStatus('已请求本地下载底纹清单；没有复制或修改图片与证据。');
  }

  return <section aria-label="多章底纹清单" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" disabled={busy} aria-expanded={!!active} onClick={() => {
      invalidate(); setReceipt(null); setReceiptPin(''); setManifest(null); setOpen(active ? null : () => captureStudioBuild());
    }}>核对多章底纹清单</button>
    {active && <>
      <p>只从既有准备回执中选 2–4 条原放置记录；不能改变原章或使用范围。摘要一致不等于版权、审批者身份或出版批准。</p>
      <label>选择原准备回执 <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { invalidate(); setReceipt(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <label>独立保存的回执 SHA-256 <input value={receiptPin} maxLength={64} autoComplete="off" disabled={busy}
        onChange={event => { invalidate(); setReceiptPin(event.currentTarget.value); }} /></label>
      <label>选择回执对应的原清单 <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { invalidate(); setManifest(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <button type="button" disabled={busy || !receipt || !manifest || receiptPin.trim().length !== 64}
        onClick={() => void verifyPool()}>核对回执与原清单</button>
      {pool && <>
        <p>原登记用途：{pool.scope}</p>
        {pool.approvalPin && <p>原回执记录的独立人工选用文件摘要：<code>{pool.approvalPin}</code>。Studio 不重新审签此文件。</p>}
        <ul>{pool.assets.map(asset => studioWatermarkMatchesChapter(source, asset) ?
          <WatermarkAssetCheck key={asset.assetId} asset={asset} current={active} busy={busy}
            chosen={selected.some(row => row.assetId === asset.assetId)} onChange={result => {
              if (!active()) return;
              setSelected(items => [...items.filter(row => row.assetId !== asset.assetId), ...(result ? [result] : [])]);
              setReview(null); setStatus('');
            }} /> : <li key={asset.assetId}>{asset.native.chapter_index} · {asset.native.chapter_title}：章号或章名不再匹配，不能选择。</li>)}</ul>
        <label><input type="checkbox" checked={sameScope} disabled={busy} onChange={event => {
          setSameScope(event.currentTarget.checked); setReview(null);
        }} />本次使用不改变原登记用途与章节位置</label>
        <button type="button" disabled={busy || !sameScope || selected.length < 2} onClick={() => {
          if (!active()) return;
          const next = buildStudioWatermarks(source, selected);
          setReview(next); setStatus(next ? '' : '底纹集合不匹配，或超出合计大小、像素上限。');
        }}>预览已选底纹清单</button>
      </>}
      {review && <section aria-label="多章底纹清单预览">
        <ol>{review.watermarks.map(row => <li key={row.chapter_index}>{row.chapter_index} · {row.chapter_title} · <code>{row.png}</code> · {row.credit}</li>)}</ol>
        <details><summary>核对精确 PNG 摘要与 JSON</summary><pre style={{ whiteSpace: 'pre-wrap' }}>{JSON.stringify(review, null, 2)}</pre></details>
        <p>下载后将 JSON 放在这些 PNG 的同一目录。只有 Python CLI 会核对最终分章、目录和解码；这里没有授予新的批准。</p>
        <button type="button" disabled={busy} onClick={download}>下载多章底纹清单 JSON</button>
      </section>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
