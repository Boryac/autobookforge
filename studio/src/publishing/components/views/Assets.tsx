// 模块 6：资产与技能注册表。上下文 = 分类 / 成本路由 / 搜索；画布 = 字体卡 + 纹样库 + CC0 博物馆 + 内置技能卡。
import { useStudio } from '../../state/store';
import { api } from '../../ipc';
import { SkillsPlayground } from './SkillsPlayground';
import type { AssetsReportDto } from '../../types';
import { Book, Copyright, Diamond, Plus } from '../icons';
import { anchorOf, replayClass, shootSightline } from '../fx';
import { stagger } from '../stagger';
import { useCachedResource } from '../useCachedResource';
import { createLocalStore } from '../useLocalStore';
import type { I18nKey } from '../../i18n';

type AssetCategory = 'all' | 'fonts' | 'patterns' | 'cc0' | 'skills';

/** 资产库展示态：当前分类、搜索词、选中的纹样、内置技能开关。上下文栏与画布共享。 */
interface AssetsUi {
  category: AssetCategory;
  query: string;
  selectedIdx: number;
  skills: Record<string, boolean>;
}

const assetsStore = createLocalStore<AssetsUi>({
  category: 'all',
  query: '',
  selectedIdx: 0,
  skills: { 'art-direction': true, 'semantic-chapter': true, 'format-normalizer': true },
});

const PATTERNS = [
  { name: 'Tang Lotus Lattice · 唐风宝相花纹', license: 'MIT - Commercial Use Approved', svg: '<svg viewBox="0 0 100 100" fill="none" stroke="#1F1F23" stroke-width="1.5"><rect x="6" y="6" width="88" height="88" rx="4"/><circle cx="50" cy="50" r="24"/><circle cx="50" cy="50" r="10"/><path d="M50 6v88M6 50h88M19 19l62 62M81 19L19 81"/><circle cx="24" cy="24" r="9"/><circle cx="76" cy="24" r="9"/><circle cx="24" cy="76" r="9"/><circle cx="76" cy="76" r="9"/></svg>' },
  { name: 'Ice-Crackle Window · 冰裂窗棂纹', license: 'MIT - Commercial Use Approved', svg: '<svg viewBox="0 0 100 100" fill="none" stroke="#1F1F23" stroke-width="1.5"><rect x="6" y="6" width="88" height="88"/><path d="M6 34l32 12 24-28 32 10M38 46l-10 48M62 18l10 44 22 14M72 62L28 94M6 68l32-22 34 16"/></svg>' },
  { name: 'Ruyi Cloud Knot · 如意云头纹', license: 'MIT - Commercial Use Approved', svg: '<svg viewBox="0 0 100 100" fill="none" stroke="#1F1F23" stroke-width="1.6"><rect x="8" y="8" width="84" height="84" rx="8"/><path d="M25 50c0-14 11-25 25-25s25 11 25 25-11 25-25 25-25-11-25-25z"/><path d="M50 12c10 0 14 10 8 18M88 50c0 10-10 14-18 8M50 88c-10 0-14-10-8-18M12 50c0-10 10-14 18-8"/></svg>' },
  { name: 'Coin Brocade · 铜钱锦纹', license: 'MIT - Commercial Use Approved', svg: '<svg viewBox="0 0 100 100" fill="none" stroke="#1F1F23" stroke-width="1.5"><circle cx="30" cy="30" r="22"/><circle cx="70" cy="30" r="22"/><circle cx="30" cy="70" r="22"/><circle cx="70" cy="70" r="22"/><rect x="43" y="43" width="14" height="14" transform="rotate(45 50 50)"/></svg>' },
  { name: 'Octagon Palace Grid · 八角宫灯纹', license: 'MIT - Commercial Use Approved', svg: '<svg viewBox="0 0 100 100" fill="none" stroke="#1F1F23" stroke-width="1.5"><polygon points="32,8 68,8 92,32 92,68 68,92 32,92 8,68 8,32"/><polygon points="50,18 82,50 50,82 18,50"/><circle cx="50" cy="50" r="14"/></svg>' },
  { name: 'Huiwen Meander · 回纹边饰', license: 'MIT - Commercial Use Approved', svg: '<svg viewBox="0 0 100 100" fill="none" stroke="#1F1F23" stroke-width="1.7"><path d="M10 10h80v80H10V22h68v56H22V34h56v32H34V46h32v8H46"/></svg>' },
];

const FONTS: Array<{ key: I18nKey; sub: I18nKey; family: string; license: string; layout: 'serif' | 'kaiti' | 'sans' }> = [
  { key: 'ast_font_songti', sub: 'ast_font_songti_sub', family: 'var(--font-serif)', license: 'OFL', layout: 'serif' },
  { key: 'ast_font_kaiti', sub: 'ast_font_kaiti_sub', family: 'var(--font-kaiti)', license: 'OFL', layout: 'kaiti' },
  { key: 'ast_font_heiti', sub: 'ast_font_heiti_sub', family: 'var(--font-sans)', license: 'Apache', layout: 'sans' },
];

/** 引擎内置 Editorial Skills（abf-skills `builtin_skills`）。 */
const SKILLS: Array<{ id: string; key: I18nKey }> = [
  { id: 'art-direction', key: 'skill_art' },
  { id: 'semantic-chapter', key: 'skill_chapter' },
  { id: 'format-normalizer', key: 'skill_format' },
];

const CATEGORY_ICON = {
  all: <span className="mono" style={{ width: 13, textAlign: 'center', fontWeight: 700 }}>T</span>,
  fonts: <span className="mono" style={{ width: 13, textAlign: 'center', fontWeight: 700 }}>T</span>,
  patterns: <Diamond size={13} />,
  cc0: <Copyright size={13} />,
  skills: <Book size={13} />,
} as const;

function useAssetsPlan(tier: string, chapters: number, commercial: boolean): AssetsReportDto | null {
  return useCachedResource(`assets|${tier}|${chapters}|${commercial}`, () => api.planAssets(tier, chapters, commercial));
}

export function AssetsContext() {
  const { t, ast, options } = useStudio();
  const [ui, setUi] = assetsStore.use();
  const assets = useAssetsPlan(options.cost_tier, ast?.chapters.length ?? 12, options.commercial);

  const categories: Array<{ key: AssetCategory; label: I18nKey; count: number }> = [
    { key: 'all', label: 'ast_explorer', count: FONTS.length + PATTERNS.length + (assets?.museum.length ?? 0) + SKILLS.length },
    { key: 'fonts', label: 'ast_cat_fonts', count: FONTS.length },
    { key: 'patterns', label: 'ast_cat_patterns', count: PATTERNS.length },
    { key: 'cc0', label: 'ast_cat_cc0', count: assets?.museum.length ?? 0 },
    { key: 'skills', label: 'ast_cat_skills', count: SKILLS.length },
  ];

  const tierShare = assets?.tier === 'L2' ? '62%' : assets?.tier === 'L1' ? '28%' : '8%';
  const cost = !assets || assets.total_cost_micros === 0 ? t('ast_free') : `${(assets.total_cost_micros / 1000).toFixed(0)}k µ`;

  return (
    <>
      <div className="stagger-item" style={stagger(0)}>
        <h1 className="panel-title">{t('ast_title')}</h1>
        <div className="panel-subtitle">{t('ast_sub')}</div>
      </div>

      <div className="stagger-item" style={stagger(1, { marginTop: 16, display: 'flex', flexDirection: 'column', gap: 4 })}>
        {categories.map((c) => (
          <div key={c.key} className={`ir-node ${ui.category === c.key ? 'active' : ''}`} style={{ paddingLeft: 10 }} onClick={() => setUi({ category: c.key })}>
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>{CATEGORY_ICON[c.key]}{t(c.label)}</span>
            <span className="mono" style={{ fontSize: 11, opacity: 0.7 }}>{c.count}</span>
          </div>
        ))}
      </div>

      {assets && (
        <div className="obsidian-card stagger-item" style={stagger(2, { marginTop: 18 })}>
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <span style={{ fontSize: 12, fontWeight: 700 }}>{t('ast_routing')}</span>
            <span className="mono" style={{ fontSize: 11, color: '#F79009' }}>{assets.tier}</span>
          </div>
          <div className="mono" style={{ fontSize: 12, color: '#D4D4D8', marginTop: 6 }}>{assets.notes}</div>
          <div style={{ height: 5, background: 'rgba(255,255,255,0.14)', borderRadius: 99, margin: '10px 0', overflow: 'hidden' }}>
            <div style={{ width: tierShare, height: '100%', background: 'linear-gradient(90deg,#F04438,#F79009)', transition: 'width 0.6s var(--ease-expo)' }} />
          </div>
          <div style={{ fontSize: 11, color: '#12B76A', lineHeight: 1.5 }}>
            {t('ast_licensed', { allowed: assets.allowed, isolated: assets.isolated, cost })}
          </div>
        </div>
      )}

      <div className="stagger-item" style={stagger(3, { marginTop: 16, position: 'relative' })}>
        <SearchBox value={ui.query} placeholder={t('ast_filter')} onChange={(query) => setUi({ query })} />
      </div>
    </>
  );
}

function SearchBox({ value, placeholder, onChange }: { value: string; placeholder: string; onChange: (v: string) => void }) {
  return (
    <>
      <input type="text" className="field-input" id="asset-search" aria-label={placeholder} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} style={{ paddingLeft: 30 }} />
      <span style={{ position: 'absolute', left: 10, top: 11, color: 'var(--slate-light)', display: 'inline-flex' }}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round"><circle cx="11" cy="11" r="8" /><path d="M21 21l-4.35-4.35" /></svg>
      </span>
    </>
  );
}

export function AssetsCanvas() {
  const { t, lang, ast, options, toast, setView, setLayout } = useStudio();
  const [ui, setUi] = assetsStore.use();
  const assets = useAssetsPlan(options.cost_tier, ast?.chapters.length ?? 12, options.commercial);

  const q = ui.query.trim().toLowerCase();
  const visible = (cat: AssetCategory, haystack: string) => (ui.category === 'all' || ui.category === cat) && (!q || haystack.toLowerCase().includes(q));
  const selPat = PATTERNS[ui.selectedIdx] ?? PATTERNS[0];

  return (
    <>
      <div className="stagger-item" style={stagger(0, { fontSize: 19, fontWeight: 700, marginBottom: 14 })}>{t('ast_explorer')}</div>

      <div className="asset-layout">
        <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
          {FONTS.some((f) => visible('fonts', t(f.key))) && (
            <div className="stagger-item" style={stagger(1, { display: 'grid', gridTemplateColumns: 'repeat(3,1fr)', gap: 10 })}>
              {FONTS.filter((f) => visible('fonts', t(f.key))).map((f) => (
                <div className="glass-card" style={{ padding: 14, cursor: 'pointer' }} key={f.key}
                  onClick={() => { setLayout({ fontFamily: f.layout }); toast(t('toast_font_applied', { name: t(f.key), lic: f.license }), '#F04438'); }}>
                  <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'flex-start' }}>
                    <div style={{ fontFamily: f.family, fontSize: 22, fontWeight: 700 }}>{t(f.key)}</div>
                    <span className="mono" style={{ fontSize: 9.5, padding: '2px 6px', borderRadius: 4, background: 'rgba(17,17,19,0.06)' }}>{f.license}</span>
                  </div>
                  <div style={{ fontSize: 11.5, color: 'var(--slate-light)', marginTop: 4 }}>{t(f.sub)}</div>
                </div>
              ))}
            </div>
          )}

          {PATTERNS.some((p) => visible('patterns', p.name)) && (
            <div className="glass-card stagger-item" style={stagger(2, { padding: 14 })}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                <span style={{ fontSize: 12.5, fontWeight: 700 }}>{t('ast_patterns_title')}</span>
                <span className="mono" style={{ fontSize: 10, padding: '2px 7px', borderRadius: 5, background: 'var(--stone)' }}>MIT License</span>
              </div>
              <div className="pattern-grid">
                {PATTERNS.map((p, idx) => visible('patterns', p.name) && (
                  <div
                    key={p.name}
                    className={`pattern-tile ${idx === ui.selectedIdx ? 'active' : ''}`}
                    title={p.name}
                    onClick={(e) => {
                      setUi({ selectedIdx: idx });
                      const inspector = document.getElementById('inspector-svg');
                      replayClass(inspector, 'redraw');
                      shootSightline(anchorOf(e.currentTarget), inspector);
                    }}
                    dangerouslySetInnerHTML={{ __html: p.svg }}
                  />
                ))}
              </div>
            </div>
          )}

          {visible('cc0', t('ast_cc0_title')) && (
            <div className="glass-card stagger-item" style={stagger(3, { padding: 14 })}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                <span style={{ fontSize: 12.5, fontWeight: 700 }}>{t('ast_cc0_title')}</span>
                <span className="mono" style={{ fontSize: 10, padding: '2px 7px', borderRadius: 5, background: 'var(--stone)' }}>CC0 Public Domain</span>
              </div>
              {(assets?.museum.length ?? 0) === 0 ? (
                <div style={{ fontSize: 12, color: 'var(--slate-light)' }}>{t('ast_cc0_offline')}</div>
              ) : (
                <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 8 }}>
                  {assets!.museum.map((m) => (
                    <div key={m.id} className="mono" style={{ fontSize: 11, padding: '8px 10px', border: '1px solid var(--border)', borderRadius: 8, background: '#fff' }}>
                      <div style={{ fontWeight: 700, color: 'var(--obsidian)' }}>{m.title}</div>
                      <div style={{ color: 'var(--slate-light)', marginTop: 2 }}>{m.provider} · {m.license}</div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {(assets?.fonts?.length ?? 0) > 0 && (ui.category === 'all' || ui.category === 'fonts') && (
            <div className="glass-card stagger-item" style={stagger(3, { padding: 14 })}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                <span style={{ fontSize: 12.5, fontWeight: 700 }}>{lang === 'en' ? 'Font Registry Matrix' : '35 字族登记矩阵'}</span>
                <span className="mono" style={{ fontSize: 10, padding: '2px 7px', borderRadius: 5, background: 'var(--stone)' }}>
                  {assets!.fonts!.filter((f) => f.state === 'verified').length} / {assets!.fonts!.length} verified
                </span>
              </div>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6, maxHeight: 260, overflowY: 'auto' }}>
                {assets!.fonts!
                  .filter((f) => !q || `${f.id} ${f.family} ${f.chinese_name ?? ''} ${f.group}`.toLowerCase().includes(q))
                  .map((f) => (
                    <div key={f.id} className="mono" style={{ fontSize: 10.5, padding: '6px 9px', border: '1px solid var(--border)', borderRadius: 7, background: '#fff', display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
                      <div style={{ minWidth: 0, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                        <strong style={{ color: 'var(--obsidian)' }}>{f.chinese_name ?? f.family}</strong>
                        <span style={{ color: 'var(--slate-light)', marginLeft: 5 }}>{f.plan}</span>
                      </div>
                      <span className={f.state === 'verified' ? 'pill-pass' : 'pill-warn'} style={{ flexShrink: 0, fontSize: 9.5 }}>
                        {f.state === 'verified' ? (f.license ?? 'OK') : f.state}
                      </span>
                    </div>
                  ))}
              </div>
            </div>
          )}

          {(assets?.official_sources?.length ?? 0) > 0 && (ui.category === 'all' || ui.category === 'patterns' || ui.category === 'cc0') && (
            <div className="glass-card stagger-item" style={stagger(4, { padding: 14 })}>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: 10 }}>
                <span style={{ fontSize: 12.5, fontWeight: 700 }}>{lang === 'en' ? 'Official Asset Sources' : '官方开源资产源矩阵'}</span>
                <span className="mono" style={{ fontSize: 10, padding: '2px 7px', borderRadius: 5, background: 'var(--stone)' }}>
                  {assets!.official_sources!.length} sources · lib {assets!.library_count ?? 0}
                </span>
              </div>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 6 }}>
                {assets!.official_sources!
                  .filter((s) => !q || `${s.id} ${s.name} ${s.description} ${s.license}`.toLowerCase().includes(q))
                  .map((s) => (
                    <div key={s.id} className="mono" style={{ fontSize: 10.5, padding: '7px 9px', border: '1px solid var(--border)', borderRadius: 7, background: '#fff' }}>
                      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6 }}>
                        <strong style={{ color: 'var(--obsidian)' }}>{s.name}</strong>
                        <span className={s.commercial_ok ? 'pill-pass' : 'pill-warn'} style={{ fontSize: 9.5 }}>{s.license}</span>
                      </div>
                      <div style={{ color: 'var(--slate-light)', marginTop: 2 }}>{s.description}</div>
                    </div>
                  ))}
              </div>
            </div>
          )}

          {(ui.category === 'all' || ui.category === 'skills') && !q && (
            <details className="glass-card" style={{ padding: 14 }}>
              <summary>{lang === 'en' ? 'Skills Playground' : '技能调试'}</summary>
              <SkillsPlayground locale={lang} initialManuscript={Array.from(ast?.chapters[0]?.blocks.slice(0, 12).map(block => block.text).join('\n') ?? '').slice(0, 4000).join('')} runPlayground={api.skillPlayground} />
            </details>
          )}

          {SKILLS.some((s) => visible('skills', t(s.key))) && (
            <div className="stagger-item" style={stagger(4, { display: 'grid', gridTemplateColumns: 'repeat(3,1fr)', gap: 10 })}>
              {SKILLS.filter((s) => visible('skills', t(s.key))).map((s) => {
                const on = ui.skills[s.id] !== false;
                return (
                  <div
                    key={s.id}
                    className="glass-card"
                    style={{ padding: 12, cursor: 'pointer' }}
                    onClick={() => {
                      setUi({ skills: { ...ui.skills, [s.id]: !on } });
                      toast(t(on ? 'toast_skill_paused' : 'toast_skill_activated'), '#12B76A');
                    }}
                  >
                    <div style={{ fontSize: 12.5, fontWeight: 700, lineHeight: 1.35 }}>{t(s.key)}</div>
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginTop: 10 }}>
                      <span className="mono" style={{ fontSize: 10, color: 'var(--slate-light)' }}>SKILL.md</span>
                      <span className={on ? 'pill-pass' : 'pill-warn'}>{t(on ? 'ast_active' : 'ast_paused')}</span>
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {q && !FONTS.some((f) => visible('fonts', t(f.key))) && !PATTERNS.some((p) => visible('patterns', p.name)) && !SKILLS.some((s) => visible('skills', t(s.key))) && (
            <div className="glass-card" style={{ padding: 18, fontSize: 12.5, color: 'var(--slate-light)', textAlign: 'center' }}>{t('ast_empty')}</div>
          )}
        </div>

        {visible('patterns', selPat.name) && (
          <div className="glass-card stagger-item" style={stagger(2, { padding: 16, height: 'fit-content' })}>
            <div style={{ fontSize: 13.5, fontWeight: 700, lineHeight: 1.35 }}>{selPat.name}</div>
            <div className="draw-svg redraw" id="inspector-svg" style={{ margin: '14px 0', padding: 18, borderRadius: 10, background: 'var(--stone)', border: '1px solid var(--border)' }} dangerouslySetInnerHTML={{ __html: selPat.svg }} />
            <div style={{ fontSize: 11.5, color: 'var(--slate)', lineHeight: 1.6 }}>
              <div><strong>{t('ast_license')}</strong>{selPat.license}</div>
              <div className="mono" style={{ fontSize: 11, marginTop: 4 }}>{t('ast_vectorized')}</div>
            </div>
            <button className="btn-vermilion" style={{ width: '100%', marginTop: 14, padding: 9, fontSize: 12 }}
              onClick={(e) => { setView('cover', e.currentTarget); toast(t('toast_mount_asset', { name: selPat.name }), '#F04438'); }}>
              <Plus /> {t('ast_insert')}
            </button>
          </div>
        )}
      </div>
    </>
  );
}
