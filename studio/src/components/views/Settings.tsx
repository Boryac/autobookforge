// 模块 7：项目设置。Bookfile.toml 双向同步（表单 ↔ 实时 TOML 预览），保存即增量重编译。
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { useStudio } from '../../state/store';
import { Bolt } from '../icons';
import { stagger } from '../stagger';
import { createLocalStore } from '../useLocalStore';
import { useCachedResource } from '../useCachedResource';
import { api } from '../../ipc';
import { APP_MILESTONE, APP_VERSION } from '../../appInfo';
import type { I18nKey } from '../../i18n';
import type { BookAst, BuildOptions, ProofreadOptions, TemplateInfo } from '../../types';

type Section = 'bookfile' | 'tokens' | 'proof' | 'export';
type Mode = 'form' | 'raw';

const settingsStore = createLocalStore<{ section: Section; mode: Mode }>({ section: 'bookfile', mode: 'form' });

const SECTIONS: Array<{ key: Section; label: I18nKey }> = [
  { key: 'bookfile', label: 'set_nav_bookfile' },
  { key: 'tokens', label: 'set_nav_tokens' },
  { key: 'proof', label: 'set_nav_proof' },
  { key: 'export', label: 'set_nav_export' },
];

type MetaKey =
  | 'title' | 'author' | 'subtitle' | 'description' | 'publisher'
  | 'isbn' | 'publish_date' | 'subject' | 'series_name' | 'series_index';

interface MetaField {
  key: MetaKey;
  label: I18nKey;
  placeholder: I18nKey;
  area?: boolean;
}

const META_FIELDS: MetaField[] = [
  { key: 'title', label: 'set_f_title', placeholder: 'set_ph_title' },
  { key: 'author', label: 'set_f_author', placeholder: 'set_ph_author' },
  { key: 'subtitle', label: 'set_f_subtitle', placeholder: 'set_ph_subtitle' },
  { key: 'description', label: 'set_f_description', placeholder: 'set_f_description_ph', area: true },
  { key: 'publisher', label: 'set_f_publisher', placeholder: 'set_ph_publisher' },
  { key: 'isbn', label: 'set_f_isbn', placeholder: 'set_f_isbn' },
  { key: 'publish_date', label: 'set_f_date', placeholder: 'set_f_date' },
  { key: 'subject', label: 'set_f_subject', placeholder: 'set_ph_subject' },
  { key: 'series_name', label: 'set_f_series', placeholder: 'set_f_series' },
  { key: 'series_index', label: 'set_f_series_index', placeholder: 'set_f_series_index' },
];

const PRESETS: Array<[string, I18nKey]> = [
  ['classic', 'tpl_classical'], ['simple', 'tpl_modern'], ['literary', 'tpl_light_novel'], ['business', 'tpl_mono'],
];
/** 模板家族（与 abf-layout TemplateFamily::ALL 顺序一致）。 */
const FAMILIES: Array<{ id: string; name: [string, string] }> = [
  { id: 'classic', name: ['严肃文学与经典', 'Literary Classics'] },
  { id: 'academic', name: ['历史、人文与学术', 'History & Academia'] },
  { id: 'genre', name: ['类型小说与轻阅读', 'Genre & Light Reading'] },
  { id: 'practical', name: ['实用、教材与技术', 'Practical & Technical'] },
];
const FONT_SIZES = [13, 14, 15, 16, 17, 18];
const FORMATS: Array<[string, I18nKey]> = [['epub', 'tgt_epub'], ['pdf', 'tgt_pdf'], ['web', 'tgt_web']];
/** 发行渠道预设（与 abf-export Channel::ALL 一致）。 */
const CHANNELS: Array<{ id: string; name: string }> = [
  { id: 'kdp', name: 'Amazon KDP' },
  { id: 'apple-books', name: 'Apple Books' },
  { id: 'wechat-read', name: '微信读书 · WeChat Read' },
  { id: 'jd-read', name: '京东读书 · JD Read' },
  { id: 'dangdang', name: '当当阅读 · Dangdang' },
  { id: 'publisher', name: '出版社渠道 · Publisher' },
];
const ONLINE_LEVELS = ['L1', 'L2'];
const OFFLINE_LEVELS = ['L3', 'L4'];
const PROTECTS: Array<[string, I18nKey]> = [
  ['code', 'set_protect_code'], ['ascii_table', 'set_protect_table'], ['poetry', 'set_protect_poetry'],
];
const FLASH_MS = 900;

interface TomlLine {
  kind: 'sec' | 'key' | 'gap';
  key: string;
  value: string;
  isString: boolean;
}

/** 依 Bookfile.toml 的真实段落结构生成预览（空的可选字段不出现）。 */
function buildToml(ast: BookAst | null, o: BuildOptions, p: ProofreadOptions): TomlLine[] {
  const lines: TomlLine[] = [];
  const str = (v?: string | null) => (v && v.trim() ? `"${v.replace(/"/g, '\\"')}"` : null);
  const list = (xs: string[]) => `[${xs.map((x) => `"${x}"`).join(', ')}]`;
  const sec = (name: string) => {
    if (lines.length) lines.push({ kind: 'gap', key: '', value: '', isString: false });
    lines.push({ kind: 'sec', key: name, value: '', isString: false });
  };
  const key = (k: string, value: string | null, isString = false) => {
    if (value !== null) lines.push({ kind: 'key', key: k, value, isString });
  };

  sec('book');
  key('title', str(ast?.title || 'Untitled'), true);
  key('author', str(ast?.author), true);
  key('language', str(ast?.language || 'zh-CN'), true);
  key('description', str(ast?.description), true);
  key('subtitle', str(ast?.subtitle), true);
  key('publisher', str(ast?.publisher), true);
  key('isbn', str(ast?.isbn), true);
  key('publish_date', str(ast?.publish_date), true);
  key('subject', str(ast?.subject), true);
  key('series_name', str(ast?.series_name), true);
  key('series_index', str(ast?.series_index), true);

  sec('style');
  key('preset', `"${o.preset}"`, true);
  key('base_font_size', String(o.base_font_size ?? 15));
  key('category', `"${o.category}"`, true);
  key('template', str(o.template), true);
  key('title_page', o.title_page === null ? null : String(o.title_page));

  sec('layout');
  key('vertical', String(o.vertical));
  key('enable_ruby', String(o.enable_ruby));
  key('enable_bilingual', String(o.enable_bilingual));

  sec('visual');
  key('palette', String(o.palette));
  key('pattern', '"geo"', true);
  key('art_direction', str(o.art_direction), true);
  key('cost_tier', `"${o.cost_tier}"`, true);
  key('commercial', String(o.commercial));

  sec('export');
  key('formats', list(o.formats));
  key('colophon', String(o.colophon));
  key('channel', str(o.channel), true);
  key('sample_chapters', o.sample_chapters && o.sample_chapters > 0 ? String(o.sample_chapters) : null);

  sec('proofread');
  key('levels', list(p.levels.split(',').map((x) => x.trim().toLowerCase()).filter(Boolean)));
  key('protect_regions', list(p.protect));
  return lines;
}

function ToggleRow({ label, checked, onChange, hint }: {
  label: string;
  checked: boolean;
  onChange: (next: boolean) => void;
  hint?: ReactNode;
}) {
  return (
    <div className="token-row" style={{ padding: '8px 0' }}>
      <span style={{ fontSize: 12.5, display: 'flex', flexDirection: 'column', gap: 2 }}>
        <span>{label}</span>
        {hint && <span style={{ fontSize: 11, color: 'var(--slate-light)' }}>{hint}</span>}
      </span>
      <button
        className={`toggle-switch ${checked ? 'on' : ''}`}
        role="switch"
        aria-checked={checked}
        aria-label={label}
        onClick={() => onChange(!checked)}
      />
    </div>
  );
}

export function SettingsContext() {
  const { t, lang, setLang } = useStudio();
  const [ui, setUi] = settingsStore.use();

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('set_title')}</h1>
        <div className="panel-subtitle">{t('set_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 16, display: 'flex', flexDirection: 'column', gap: 4 })}>
        {SECTIONS.map((s) => (
          <div key={s.key} className={`ir-node ${ui.section === s.key ? 'active' : ''}`} style={{ paddingLeft: 10 }} onClick={() => setUi({ section: s.key })}>
            <span>{t(s.label)}</span>
          </div>
        ))}
      </div>

      <div className="glass-card stagger-item" style={stagger(2, { marginTop: 20, padding: 14 })}>
        <div style={{ fontSize: 12, fontWeight: 700, marginBottom: 8 }}>{t('set_f_lang')}</div>
        <div className="lang-switch" role="group" aria-label="Language / 语言">
          <button className={`lang-opt ${lang === 'en' ? 'active' : ''}`} onClick={() => setLang('en')}>EN / 双语</button>
          <button className={`lang-opt ${lang === 'zh' ? 'active' : ''}`} onClick={() => setLang('zh')}>中文优先</button>
        </div>
        <div style={{ fontSize: 11, color: 'var(--slate-light)', marginTop: 8 }}>{t('set_f_lang_hint')}</div>
      </div>

      <div className="glass-card stagger-item" style={stagger(3, { marginTop: 14, padding: 14 })}>
        <div style={{ fontSize: 13, fontWeight: 700 }}>autobookforge</div>
        <div className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{APP_VERSION} · {APP_MILESTONE}</div>
        <div style={{ fontSize: 11, color: 'var(--slate)', marginTop: 8 }}>{t('set_engine')}</div>
      </div>
    </>
  );
}

export function SettingsCanvas() {
  const {
    t, lang, ast, options, setOptions, setAst, build, toast, busy, proofOpts, setProofOpts, runProofread,
  } = useStudio();
  const [ui, setUi] = settingsStore.use();
  const [flash, setFlash] = useState<string | null>(null);
  const flashTimer = useRef<number | undefined>(undefined);
  const templates = useCachedResource<TemplateInfo[]>('template_catalog', () => api.templateCatalog());
  const categories = useCachedResource<TemplateInfo[]>('category_catalog', () => api.categoryCatalog());

  useEffect(() => () => window.clearTimeout(flashTimer.current), []);

  /** 高亮 TOML 预览里刚改动的键。 */
  function mark(key: string) {
    window.clearTimeout(flashTimer.current);
    setFlash(key);
    flashTimer.current = window.setTimeout(() => setFlash(null), FLASH_MS);
  }

  function upd(key: MetaKey, value: string) {
    if (!ast) return;
    const v = value.trim();
    setAst({ ...ast, [key]: key === 'title' ? value : v ? value : undefined } as BookAst);
    mark(key);
  }

  const levels = proofOpts.levels.split(',').map((x) => x.trim()).filter(Boolean);
  function toggleLevel(level: string) {
    const next = levels.includes(level) ? levels.filter((x) => x !== level) : [...levels, level];
    if (next.length === 0) return;
    setProofOpts({ levels: next.join(',') });
    mark('levels');
  }

  const toml = useMemo(() => buildToml(ast, options, proofOpts), [ast, options, proofOpts]);

  function renderToml() {
    return toml.map((l, i) => {
      if (l.kind === 'gap') return <div key={i} style={{ height: 10 }} />;
      if (l.kind === 'sec') {
        return <div className="toml-line" key={i}><span className="tok-sec">[{l.key}]</span></div>;
      }
      return (
        <div className={`toml-line ${flash === l.key ? 'flash' : ''}`} key={i}>
          <span className="tok-key">{l.key}</span>
          {' = '}
          <span className={l.isString ? 'tok-str' : 'tok-bool'}>{l.value}</span>
        </div>
      );
    });
  }

  function renderSection(): ReactNode {
    switch (ui.section) {
      case 'bookfile':
        return (
          <>
            {META_FIELDS.map((f) => (
              <div className="field-group" key={f.key}>
                <label className="field-label" htmlFor={`set-${f.key}`}>{t(f.label)}</label>
                {f.area ? (
                  <textarea
                    id={`set-${f.key}`}
                    className="field-input"
                    style={{ height: 92, padding: '10px 12px', resize: 'vertical', fontFamily: 'inherit', lineHeight: 1.6 }}
                    value={ast?.[f.key] ?? ''}
                    placeholder={t(f.placeholder)}
                    onChange={(e) => upd(f.key, e.target.value)}
                  />
                ) : (
                  <input
                    id={`set-${f.key}`}
                    className="field-input"
                    value={ast?.[f.key] ?? ''}
                    placeholder={t(f.placeholder)}
                    onChange={(e) => upd(f.key, e.target.value)}
                  />
                )}
              </div>
            ))}
          </>
        );
      case 'tokens': {
        const selectedTemplate = options.template ? templates?.find((x) => x.id === options.template) : undefined;
        const category = categories?.find((x) => x.id === options.category);
        const current = selectedTemplate ?? category;
        const titlePage = options.title_page ?? current?.title_page ?? false;
        const tplLabel = (tpl: TemplateInfo) => (lang === 'zh' ? `${tpl.name[0]} · ${tpl.name[1]}` : `${tpl.name[1]} · ${tpl.name[0]}`);
        return (
          <>
            <div className="field-group">
              <label className="field-label" htmlFor="set-preset">{t('set_f_preset')}</label>
              <select id="set-preset" className="field-input" value={options.preset} onChange={(e) => { setOptions({ preset: e.target.value }); mark('preset'); }}>
                {PRESETS.map(([v, k]) => <option key={v} value={v}>{t(k)}</option>)}
              </select>
            </div>
            <div className="field-group">
              <label className="field-label" htmlFor="set-category">{t('set_f_category')}</label>
              <select
                id="set-category"
                className="field-input"
                value={options.category}
                onChange={(e) => { setOptions({ category: e.target.value, title_page: null }); mark('category'); }}
              >
                {(categories ?? []).map((tpl) => (
                  <option key={tpl.id} value={tpl.id}>{tplLabel(tpl)}</option>
                ))}
              </select>
            </div>
            <div className="field-group">
              <label className="field-label" htmlFor="set-template">{t('set_f_template')}</label>
              <select
                id="set-template"
                className="field-input"
                value={options.template ?? ''}
                onChange={(e) => { setOptions({ template: e.target.value || null, title_page: null }); mark('template'); }}
              >
                <option value="">{t('set_f_template_follow')}</option>
                {FAMILIES.map((fam) => (
                  <optgroup key={fam.id} label={lang === 'zh' ? `${fam.name[0]} · ${fam.name[1]}` : `${fam.name[1]} · ${fam.name[0]}`}>
                    {(templates ?? []).filter((tpl) => tpl.family === fam.id).map((tpl) => (
                      <option key={tpl.id} value={tpl.id}>{tplLabel(tpl)}</option>
                    ))}
                  </optgroup>
                ))}
              </select>
              <div style={{ fontSize: 11, marginTop: 6, lineHeight: 1.7 }}>
                <span style={{ color: 'var(--slate-light)' }}>
                  {current ? (lang === 'zh' ? current.blurb[0] : current.blurb[1]) : t('set_f_category_hint')}
                </span>
                {current && current.font_scale !== 1 && (
                  <span className="mono" style={{ color: 'var(--vermilion)', marginLeft: 8 }}>×{current.font_scale}</span>
                )}
                {selectedTemplate && selectedTemplate.vertical && (
                  <span className="mono" style={{ color: 'var(--vermilion)', marginLeft: 8 }}>Vertical-RL</span>
                )}
                {selectedTemplate && (
                  <span className="mono" style={{ color: 'var(--slate-light)', marginLeft: 8 }}>{selectedTemplate.id}</span>
                )}
              </div>
            </div>
            <div className="field-group">
              <label className="field-label" htmlFor="set-font-size">{t('set_f_font_size')}</label>
              <select id="set-font-size" className="field-input" value={options.base_font_size ?? 15} onChange={(e) => { setOptions({ base_font_size: Number(e.target.value) }); mark('base_font_size'); }}>
                {FONT_SIZES.map((v) => <option key={v} value={v}>{v}px</option>)}
              </select>
            </div>
            <ToggleRow
              label={t('set_f_title_page')}
              hint={t('set_f_title_page_hint')}
              checked={titlePage}
              onChange={(v) => { setOptions({ title_page: v }); mark('title_page'); }}
            />
            <ToggleRow label={t('set_f_vertical')} checked={options.vertical} onChange={(v) => { setOptions({ vertical: v }); mark('vertical'); }} />
            <ToggleRow label={t('set_f_ruby')} checked={options.enable_ruby} onChange={(v) => { setOptions({ enable_ruby: v }); mark('enable_ruby'); }} />
            <ToggleRow label={t('set_f_bilingual')} checked={options.enable_bilingual} onChange={(v) => { setOptions({ enable_bilingual: v }); mark('enable_bilingual'); }} />
          </>
        );
      }
      case 'proof':
        return (
          <>
            <div className="field-group">
              <label className="field-label">{t('set_f_levels')}</label>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap', paddingTop: 4 }}>
                {ONLINE_LEVELS.map((l) => (
                  <button key={l} className={`tag-pill ${levels.includes(l) ? 'active' : ''}`} onClick={() => toggleLevel(l)}>{l}</button>
                ))}
                {OFFLINE_LEVELS.map((l) => (
                  <button key={l} className="tag-pill" disabled title={t('set_f_levels_hint')} style={{ opacity: 0.45, cursor: 'not-allowed' }}>{l}</button>
                ))}
              </div>
              <div style={{ fontSize: 11, color: 'var(--slate-light)', marginTop: 6 }}>{t('set_f_levels_hint')}</div>
            </div>
            <div className="field-group">
              <label className="field-label">{t('set_f_protect')}</label>
              <div style={{ paddingTop: 4 }}>
                {PROTECTS.map(([id, k]) => (
                  <ToggleRow
                    key={id}
                    label={t(k)}
                    checked={proofOpts.protect.includes(id)}
                    onChange={(v) => {
                      const next = v ? [...proofOpts.protect, id] : proofOpts.protect.filter((x) => x !== id);
                      setProofOpts({ protect: next });
                      mark('protect_regions');
                    }}
                  />
                ))}
              </div>
            </div>
            <button className="btn-secondary" style={{ marginTop: 8 }} onClick={() => void runProofread().then(() => toast(t('toast_rerun'), '#12B76A'))}>
              <Bolt /> {t('set_rerun_proof')}
            </button>
          </>
        );
      case 'export':
        return (
          <>
            <div className="field-group">
              <label className="field-label">{t('set_f_formats')}</label>
              <div style={{ display: 'flex', gap: 14, fontSize: 13, paddingTop: 4 }}>
                {FORMATS.map(([f, k]) => (
                  <label key={f} style={{ cursor: 'pointer' }}>
                    <input
                      type="checkbox"
                      checked={options.formats.includes(f)}
                      style={{ accentColor: 'var(--vermilion)' }}
                      onChange={(e) => {
                        const set = new Set(options.formats);
                        if (e.target.checked) set.add(f);
                        else set.delete(f);
                        setOptions({ formats: Array.from(set) });
                        mark('formats');
                      }}
                    />{' '}
                    {t(k)}
                  </label>
                ))}
              </div>
            </div>
            <ToggleRow label={t('set_f_colophon')} checked={!!options.colophon} hint={t('set_f_colophon_hint')} onChange={(v) => { setOptions({ colophon: v }); mark('colophon'); }} />
            <div className="field-group">
              <label className="field-label" htmlFor="set-channel">{t('set_f_channel')}</label>
              <select
                id="set-channel"
                className="field-input"
                value={options.channel ?? ''}
                onChange={(e) => { setOptions({ channel: e.target.value || null }); mark('channel'); }}
              >
                <option value="">{t('set_f_channel_none')}</option>
                {CHANNELS.map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
              </select>
              <div style={{ fontSize: 11, marginTop: 6, color: 'var(--slate-light)' }}>{t('set_f_channel_hint')}</div>
            </div>
            <div className="field-group">
              <label className="field-label" htmlFor="set-sample">{t('set_f_sample')}</label>
              <input
                id="set-sample"
                className="field-input"
                type="number"
                min={1}
                step={1}
                value={options.sample_chapters ?? ''}
                placeholder={t('set_f_sample_ph')}
                onChange={(e) => {
                  const n = Number(e.target.value);
                  setOptions({ sample_chapters: Number.isFinite(n) && n > 0 ? Math.floor(n) : null });
                  mark('sample_chapters');
                }}
              />
              <div style={{ fontSize: 11, marginTop: 6, color: 'var(--slate-light)' }}>{t('set_f_sample_hint')}</div>
            </div>
            <ToggleRow label={t('set_f_commercial')} checked={options.commercial} onChange={(v) => { setOptions({ commercial: v }); mark('commercial'); }} />
            <div className="field-group">
              <label className="field-label" htmlFor="set-out-dir">{t('set_f_out_dir')}</label>
              <input id="set-out-dir" className="field-input" value={options.out_dir} aria-invalid={options.out_dir.trim() === ''} onChange={(e) => setOptions({ out_dir: e.target.value })} />
              <div style={{ fontSize: 11, marginTop: 6, color: options.out_dir.trim() === '' ? 'var(--vermilion)' : 'var(--slate-light)' }}>
                {options.out_dir.trim() === '' ? t('set_f_out_dir_invalid') : t('set_f_out_dir_hint')}
              </div>
            </div>
          </>
        );
    }
  }

  return (
    <>
      <div className="stagger-item" style={stagger(0, { display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' })}>
        <div style={{ fontSize: 19, fontWeight: 700 }}>{t('set_header')}</div>
        <div className="seg-group" style={{ width: 240, gridTemplateColumns: '1fr 1fr' }}>
          <button className={`seg-btn ${ui.mode === 'form' ? 'active' : ''}`} onClick={() => setUi({ mode: 'form' })}>{t('set_mode_form')}</button>
          <button className={`seg-btn ${ui.mode === 'raw' ? 'active' : ''}`} onClick={() => setUi({ mode: 'raw' })}>{t('set_mode_raw')}</button>
        </div>
      </div>

      {ui.mode === 'form' ? (
        <div className="settings-grid stagger-item" style={stagger(1)}>
          <div>{renderSection()}</div>
          <div className="toml-box" id="toml-preview">{renderToml()}</div>
        </div>
      ) : (
        <div className="toml-box stagger-item" style={stagger(1, { minHeight: 380, maxHeight: 'calc(100vh - 220px)' })}>{renderToml()}</div>
      )}

      <div style={{ display: 'flex', justifyContent: 'flex-end', marginTop: 20 }}>
        <button className="btn-vermilion" disabled={busy || !ast} onClick={() => void build().then(() => toast(t('toast_saved'), '#12B76A'))}>
          <Bolt /> {t('set_save')}
        </button>
      </div>
    </>
  );
}
