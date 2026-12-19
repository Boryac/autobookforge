import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { api } from '../ipc';
import { useStudio } from '../state/store';
import { bodyFontSize, DEVICES, DEFAULT_TOGGLES, frameClasses, frameStyle, type DevicePreset, type ViewToggles } from '../devices';

/** 单个设备内的书稿渲染（React DOM 直绘）。 */
function BookDom({ ast }: { ast: NonNullable<ReturnType<typeof useStudio>['ast']> }) {
  return (
    <div className="abf-book">
      <h1 className="abf-book-title">{ast.title}</h1>
      {ast.author && <p className="abf-book-author">{ast.author}</p>}
      {ast.chapters.map((ch) => (
        <section key={ch.id} className="abf-chapter">
          <h2 className="abf-chapter-title">{ch.title}</h2>
          {ch.blocks.map((b, i) => {
            if (b.kind === 'heading') {
              const Tag = (`h${Math.min(6, Math.max(3, (b.level ?? 1) + 2))}`) as 'h3';
              return <Tag key={i} className="abf-h">{b.text}</Tag>;
            }
            if (b.kind === 'quote') return <blockquote key={i} className="abf-quote">{b.text}</blockquote>;
            if (b.kind === 'separator') return <hr key={i} className="abf-sep" />;
            return (
              <p key={i} className="abf-p">
                {b.text}
                {b.translation && <span className="abf-translation">{b.translation}</span>}
              </p>
            );
          })}
        </section>
      ))}
    </div>
  );
}

interface FrameProps {
  device: DevicePreset;
  toggles: ViewToggles;
  html: string | null;
  ast: NonNullable<ReturnType<typeof useStudio>['ast']>;
  scrollRef?: React.RefObject<HTMLDivElement>;
  onScroll?: (el: HTMLDivElement) => void;
}

function Frame({ device, toggles, html, ast, scrollRef, onScroll }: FrameProps) {
  const base = 16;
  const className = frameClasses(device, toggles);
  const style = { ...frameStyle(device), ['--abf-body-size' as string]: `${bodyFontSize(base, toggles)}px` };
  return (
    <div
      className="abf-frame-scroll"
      ref={scrollRef}
      onScroll={(e) => onScroll?.(e.currentTarget)}
    >
      <div className={className} style={style as CSSProperties} data-device={device.id}>
        {html ? (
          <iframe
            title={`preview-${device.id}`}
            srcDoc={html}
            sandbox="allow-same-origin"
            style={{ width: '100%', border: 'none', minHeight: '70vh', display: 'block' }}
          />
        ) : (
          <BookDom ast={ast} />
        )}
      </div>
    </div>
  );
}

/** 多端仿真预览：设备 tab、暗黑/超大字号、同源渲染（与导出一致的 HTML）、双端并排 + 滚动同步。 */
export function PreviewPane() {
  const { ast, options } = useStudio();
  const [deviceId, setDeviceId] = useState('kindle');
  const [deviceIdB, setDeviceIdB] = useState('phone');
  const [toggles, setToggles] = useState<ViewToggles>(DEFAULT_TOGGLES);
  const [sameSource, setSameSource] = useState(false);
  const [compare, setCompare] = useState(false);
  const [html, setHtml] = useState<string | null>(null);
  const scrollA = useRef<HTMLDivElement>(null);
  const scrollB = useRef<HTMLDivElement>(null);
  const syncing = useRef(false);

  const device = useMemo(() => DEVICES.find((d) => d.id === deviceId) ?? DEVICES[0], [deviceId]);
  const deviceB = useMemo(() => DEVICES.find((d) => d.id === deviceIdB) ?? DEVICES[1], [deviceIdB]);

  // 同源渲染：AST → 与导出一致的 Reflowable HTML。
  useEffect(() => {
    if (!sameSource || !ast) return;
    let alive = true;
    api
      .renderPreviewHtml(ast, options)
      .then((h) => {
        if (alive) setHtml(h);
      })
      .catch(() => setHtml(null));
    return () => {
      alive = false;
    };
  }, [sameSource, ast, options]);

  function syncScroll(src: HTMLDivElement) {
    const dst = src === scrollA.current ? scrollB.current : scrollA.current;
    if (!dst || syncing.current) return;
    syncing.current = true;
    const range = Math.max(1, src.scrollHeight - src.clientHeight);
    dst.scrollTop = (src.scrollTop / range) * Math.max(1, dst.scrollHeight - dst.clientHeight);
    requestAnimationFrame(() => {
      syncing.current = false;
    });
  }

  if (!ast) return null;

  return (
    <div className="abf-preview">
      <div className="abf-device-bar">
        <div className="abf-device-tabs" role="tablist" aria-label="设备预设">
          {(compare ? [device, deviceB] : [device]).map((d, i) => (
            <select
              key={i}
              value={d.id}
              onChange={(e) => (i === 0 ? setDeviceId(e.target.value) : setDeviceIdB(e.target.value))}
              aria-label={i === 0 ? '设备 A' : '设备 B'}
            >
              {DEVICES.map((dv) => (
                <option key={dv.id} value={dv.id}>{dv.name}</option>
              ))}
            </select>
          ))}
        </div>
        <div className="abf-toggles">
          <label>
            <input
              type="checkbox"
              checked={compare}
              onChange={(e) => setCompare(e.target.checked)}
            />
            并排对比
          </label>
          <label>
            <input
              type="checkbox"
              checked={sameSource}
              onChange={(e) => setSameSource(e.target.checked)}
            />
            同源渲染
          </label>
          <label>
            <input
              type="checkbox"
              checked={toggles.dark}
              onChange={(e) => setToggles((t) => ({ ...t, dark: e.target.checked }))}
            />
            暗黑
          </label>
          <label>
            <input
              type="checkbox"
              checked={toggles.largeFont}
              onChange={(e) => setToggles((t) => ({ ...t, largeFont: e.target.checked }))}
            />
            超大字号
          </label>
        </div>
      </div>

      {compare ? (
        <div className="abf-preview-duo">
          <Frame device={device} toggles={toggles} html={sameSource ? html : null} ast={ast} scrollRef={scrollA} onScroll={syncScroll} />
          <Frame device={deviceB} toggles={toggles} html={sameSource ? html : null} ast={ast} scrollRef={scrollB} onScroll={syncScroll} />
        </div>
      ) : (
        <Frame device={device} toggles={toggles} html={sameSource ? html : null} ast={ast} />
      )}

      <div className="abf-frame-note">
        {compare
          ? `${device.name} ⇆ ${deviceB.name} · 滚动同步`
          : `${device.name} · ${device.width}px · ${device.note}`}
        {sameSource && ' · 与导出同源'}
      </div>
    </div>
  );
}
