import { useMemo, useState, type CSSProperties } from 'react';
import { useStudio } from '../state/store';
import { bodyFontSize, DEVICES, DEFAULT_TOGGLES, frameClasses, frameStyle, type ViewToggles } from '../devices';

export function PreviewPane() {
  const { ast } = useStudio();
  const [deviceId, setDeviceId] = useState('kindle');
  const [toggles, setToggles] = useState<ViewToggles>(DEFAULT_TOGGLES);

  const device = useMemo(() => DEVICES.find((d) => d.id === deviceId) ?? DEVICES[0], [deviceId]);
  const base = 16;
  const className = frameClasses(device, toggles);
  const style = { ...frameStyle(device), ['--abf-body-size' as string]: `${bodyFontSize(base, toggles)}px` };

  if (!ast) return null;

  return (
    <div className="abf-preview">
      <div className="abf-device-bar">
        <div className="abf-device-tabs" role="tablist" aria-label="设备预设">
          {DEVICES.map((d) => (
            <button
              key={d.id}
              role="tab"
              aria-selected={d.id === deviceId}
              className={d.id === deviceId ? 'active' : ''}
              onClick={() => setDeviceId(d.id)}
              title={d.note}
            >
              {d.name}
            </button>
          ))}
        </div>
        <div className="abf-toggles">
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

      <div className="abf-frame-scroll">
        <div className={className} style={style as CSSProperties} data-device={device.id}>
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
                  return <p key={i} className="abf-p">{b.text}</p>;
                })}
              </section>
            ))}
          </div>
        </div>
      </div>
      <div className="abf-frame-note">{device.name} · {device.width}px · {device.note}</div>
    </div>
  );
}
