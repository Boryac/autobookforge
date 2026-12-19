// ⌘K 指令面板：与原型一致的双语指令列表 + 书稿全文检索 / 替换（走 search_replace IPC），
// 支持 ↑ / ↓ / Enter 键盘导航。
import { useEffect, useMemo, useRef, useState } from 'react';
import { useStudio, type Vars, type ViewName } from '../state/store';
import { translate, type I18nKey, type Lang } from '../i18n';
import { startCinemaTour } from './cinema';
import { Search } from './icons';
import { api } from '../ipc';
import type { SearchMatch } from '../types';

interface Cmd {
  id: string;
  label: string;
  sub: string;
  /** 另一语言的文案：中英文关键词都能搜到同一条指令。 */
  alt: string;
  act: () => void;
}

const GO_KEYS: Record<ViewName, I18nKey> = {
  overview: 'cmd_go_overview',
  layout: 'cmd_go_layout',
  cover: 'cmd_go_cover',
  proofread: 'cmd_go_proofread',
  preflight: 'cmd_go_preflight',
  assets: 'cmd_go_assets',
  settings: 'cmd_go_settings',
};

const SEARCH_DEBOUNCE_MS = 180;
const MAX_HITS = 8;

export function CommandPalette({ open, onClose }: { open: boolean; onClose: () => void }) {
  const {
    setView, setLayout, layout, toast, ast, options, setOptions, build, t, lang, setAst, runPreflight,
  } = useStudio();
  const [q, setQ] = useState('');
  const [active, setActive] = useState(0);
  const [replaceMode, setReplaceMode] = useState(false);
  const [replacement, setReplacement] = useState('');
  const [regex, setRegex] = useState(false);
  const [ignoreCase, setIgnoreCase] = useState(false);
  const [scope, setScope] = useState<'all' | 'chapter'>('all');
  const [hits, setHits] = useState<SearchMatch[]>([]);
  const [total, setTotal] = useState(0);
  const [searching, setSearching] = useState(false);
  const [replacing, setReplacing] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const rowRefs = useRef<Array<HTMLDivElement | null>>([]);
  const other: Lang = lang === 'zh' ? 'en' : 'zh';

  useEffect(() => {
    if (!open) return;
    setQ('');
    setActive(0);
    setReplaceMode(false);
    const id = setTimeout(() => inputRef.current?.focus(), 60);
    return () => clearTimeout(id);
  }, [open]);

  const commands = useMemo<Cmd[]>(() => {
    const mk = (key: I18nKey, sub: string, act: () => void, vars?: Vars): Cmd => ({
      id: key,
      label: t(key, vars),
      sub,
      alt: translate(other, key, vars),
      act,
    });
    const go = (view: ViewName, n: number) => mk(GO_KEYS[view], t('cmd_sub_shortcut', { n }), () => setView(view));
    const list: Cmd[] = [
      go('overview', 1),
      go('layout', 2),
      mk('cmd_sim_kindle', t('nav_layout'), () => {
        setLayout({ device: 'kindle' });
        setView('layout');
      }),
      mk('cmd_toggle_vrl', layout.verticalRL ? t('cmd_sub_now_on') : t('cmd_sub_now_off'), () => {
        setLayout({ verticalRL: !layout.verticalRL });
        setView('layout');
      }),
      go('cover', 3),
      go('proofread', 4),
      go('preflight', 5),
      go('assets', 6),
      go('settings', 7),
    ];
    if (ast) {
      list.push(mk('cmd_forge_book', t('cmd_sub_forge'), () => void build(), { title: ast.title }));
      list.push(mk('cmd_toggle_web', t('cmd_sub_build'), () => {
        const on = !options.formats.includes('web');
        setOptions({ formats: on ? [...options.formats, 'web'] : options.formats.filter((f) => f !== 'web') });
        toast(t(on ? 'toast_target_on' : 'toast_target_off', { label: 'WEB' }), '#F04438');
      }));
    } else {
      list.push(mk('cmd_forge', t('cmd_sub_action'), () => setView('overview')));
    }
    list.push(mk('cmd_tour', t('cmd_sub_showcase'), () => startCinemaTour(setView, toast, (k) => t(k))));
    return list;
  }, [ast, layout.verticalRL, options.formats, setView, setLayout, setOptions, toast, build, t, other]);

  const needle = q.trim();
  const cmdFiltered = commands.filter((c) => !needle || `${c.label} ${c.sub} ${c.alt}`.toLowerCase().includes(needle.toLowerCase()));
  const regexInvalid = regex && needle.length > 0 && !validRegex(needle);
  const wantSearch = open && !!ast && needle.length > 0 && !regexInvalid;
  const scopeChapter = scope === 'chapter' ? layout.chapterIdx : null;

  // 书稿全文检索（防抖）；替换态下同样实时预览命中数。
  useEffect(() => {
    if (!wantSearch || !ast) {
      setHits([]);
      setTotal(0);
      return;
    }
    let alive = true;
    setSearching(true);
    const id = setTimeout(() => {
      api
        .searchReplace(ast, { query: needle, regex, case_insensitive: ignoreCase, scope_chapter: scopeChapter, replacement, replace: false })
        .then((r) => {
          if (!alive) return;
          setHits(r.matches.slice(0, MAX_HITS));
          setTotal(r.total);
          setSearching(false);
        })
        .catch((e) => {
          if (!alive) return;
          setHits([]);
          setTotal(0);
          setSearching(false);
          toast(t('toast_search_fail', { msg: (e as Error).message }), '#F04438');
        });
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      alive = false;
      clearTimeout(id);
    };
    // needle / ast 的变化即触发；layout.chapterIdx 仅在 scope === 'chapter' 时相关。
  }, [wantSearch, needle, ast, regex, ignoreCase, scopeChapter, t, toast]);

  // 可键盘遍历的行：指令在前，书稿命中在后。
  const rows: Array<{ kind: 'cmd' | 'hit'; item: Cmd | SearchMatch }> = [
    ...cmdFiltered.map((c) => ({ kind: 'cmd' as const, item: c })),
    ...(replaceMode || wantSearch ? hits.map((h) => ({ kind: 'hit' as const, item: h })) : []),
  ];
  const idx = Math.min(active, Math.max(0, rows.length - 1));

  useEffect(() => {
    rowRefs.current[idx]?.scrollIntoView({ block: 'nearest' });
  }, [idx]);

  function run(row: { kind: 'cmd' | 'hit'; item: Cmd | SearchMatch } | undefined) {
    if (!row) return;
    onClose();
    if (row.kind === 'cmd') {
      (row.item as Cmd).act();
      return;
    }
    const m = row.item as SearchMatch;
    setLayout({ chapterIdx: m.chapter_index });
    setView('layout');
  }

  async function replaceAll() {
    if (!ast || !needle || replacing || regexInvalid) return;
    setReplacing(true);
    try {
      const r = await api.searchReplace(ast, {
        query: needle, regex, case_insensitive: ignoreCase, scope_chapter: scopeChapter, replacement, replace: true,
      });
      if (r.ast) setAst(r.ast);
      toast(t('toast_replaced', { n: r.total, blocks: r.replaced_blocks }), r.total > 0 ? '#12B76A' : '#F79009');
      void runPreflight();
      onClose();
    } catch (e) {
      toast(t('toast_search_fail', { msg: (e as Error).message }), '#F04438');
    } finally {
      setReplacing(false);
    }
  }

  const chTitle = (i: number) => ast?.chapters[i]?.title ?? `Ch.${i + 1}`;

  return (
    <div
      className={`glass-overlay ${open ? 'open' : ''}`}
      id="cmd-overlay"
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}
    >
      <div className="cmd-modal" role="dialog" aria-label={t('shell_search')}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '14px 18px', borderBottom: '1px solid var(--border)' }}>
          <Search size={18} style={{ stroke: '#F04438', strokeWidth: 2.2 }} />
          <input
            ref={inputRef}
            id="cmd-input"
            type="text"
            role="combobox"
            aria-expanded={open}
            aria-controls="cmd-results"
            aria-autocomplete="list"
            value={q}
            placeholder={t('cmd_placeholder')}
            onChange={(e) => { setQ(e.target.value); setActive(0); }}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') { e.preventDefault(); setActive((a) => (rows.length ? (a + 1) % rows.length : 0)); }
              else if (e.key === 'ArrowUp') { e.preventDefault(); setActive((a) => (rows.length ? (a - 1 + rows.length) % rows.length : 0)); }
              else if (e.key === 'Enter') { e.preventDefault(); if (replaceMode && (e.ctrlKey || e.metaKey)) void replaceAll(); else run(rows[idx]); }
            }}
            style={{ flex: 1, border: 'none', outline: 'none', background: 'transparent', fontSize: 14, color: 'var(--obsidian)' }}
          />
          {ast && (
            <button className={`tag-pill ${replaceMode ? 'active' : ''}`} style={{ fontSize: 11 }} onClick={() => setReplaceMode(!replaceMode)}>
              {t('cmd_replace_mode')}
            </button>
          )}
          <kbd style={{ fontFamily: 'var(--font-mono)', fontSize: 11, padding: '2px 7px', borderRadius: 5, background: 'rgba(17,17,19,0.08)' }}>ESC</kbd>
        </div>

        {replaceMode && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '10px 18px', borderBottom: '1px solid var(--border)', flexWrap: 'wrap', background: 'rgba(244,241,237,0.55)' }}>
            <button className={`tag-pill ${regex ? 'active' : ''}`} style={{ fontSize: 11 }} onClick={() => setRegex(!regex)}>{t('cmd_regex')}</button>
            <button className={`tag-pill ${ignoreCase ? 'active' : ''}`} style={{ fontSize: 11 }} onClick={() => setIgnoreCase(!ignoreCase)}>{t('cmd_ignore_case')}</button>
            <div className="lang-switch" role="group" aria-label={t('cmd_replace_mode')} style={{ marginLeft: 4 }}>
              <button className={`lang-opt ${scope === 'all' ? 'active' : ''}`} onClick={() => setScope('all')}>{t('cmd_scope_all')}</button>
              <button className={`lang-opt ${scope === 'chapter' ? 'active' : ''}`} onClick={() => setScope('chapter')}>{t('cmd_scope_chapter')}</button>
            </div>
            <input
              type="text"
              value={replacement}
              aria-label={t('cmd_replace_with')}
              placeholder={t('cmd_replace_with')}
              onChange={(e) => setReplacement(e.target.value)}
              onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void replaceAll(); } }}
              style={{ flex: 1, minWidth: 120, height: 30, padding: '0 10px', borderRadius: 8, border: '1px solid var(--border-strong)', background: '#fff', fontSize: 13, color: 'var(--obsidian)', outline: 'none' }}
            />
            <button className="btn-vermilion" style={{ padding: '6px 12px', fontSize: 12 }} disabled={!needle || regexInvalid || replacing || total === 0 || searching} onClick={() => void replaceAll()}>
              {t('cmd_replace_all')}{searching ? '' : ` (${total})`}
            </button>
          </div>
        )}

        <div id="cmd-results" role="listbox" style={{ maxHeight: 380, overflowY: 'auto', padding: 8 }}>
          {regexInvalid && (
            <div style={{ padding: 12, textAlign: 'center', color: 'var(--vermilion)', fontSize: 12.5 }}>{t('toast_regex_invalid')}</div>
          )}

          {cmdFiltered.length > 0 && needle && (
            <div className="mono" style={{ fontSize: 10.5, color: 'var(--slate-light)', padding: '6px 14px 2px', letterSpacing: '0.06em' }}>{t('cmd_section_commands')}</div>
          )}
          {cmdFiltered.map((c) => {
            const i = rows.findIndex((r) => r.kind === 'cmd' && r.item === c);
            return (
              <div
                key={c.id}
                role="option"
                aria-selected={i === idx}
                ref={(el) => { rowRefs.current[i] = el; }}
                className={`ir-node ${i === idx ? 'active' : ''}`}
                style={{ padding: '10px 14px', marginBottom: 2 }}
                onMouseEnter={() => setActive(i)}
                onClick={() => run(rows[i])}
              >
                <span style={{ fontWeight: 600, color: 'var(--obsidian)' }}>{c.label}</span>
                <span className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{c.sub}</span>
              </div>
            );
          })}

          {needle && ast && !regexInvalid && (
            <>
              <div className="mono" style={{ fontSize: 10.5, color: 'var(--slate-light)', padding: '8px 14px 2px', letterSpacing: '0.06em' }}>
                {t('cmd_section_hits')} · {searching ? t('cmd_searching') : total}
              </div>
              {hits.map((m) => {
                const i = rows.findIndex((r) => r.kind === 'hit' && r.item === m);
                return (
                  <div
                    key={`${m.chapter_index}:${m.block_index}:${m.start}`}
                    role="option"
                    aria-selected={i === idx}
                    ref={(el) => { rowRefs.current[i] = el; }}
                    className={`ir-node ${i === idx ? 'active' : ''}`}
                    style={{ padding: '9px 14px', marginBottom: 2, flexDirection: 'column', alignItems: 'stretch', gap: 2 }}
                    onMouseEnter={() => setActive(i)}
                    onClick={() => run(rows[i])}
                  >
                    <span className="mono" style={{ fontSize: 10.5, color: 'var(--slate-light)' }}>{chTitle(m.chapter_index)} · {t('cmd_block')} {m.block_index + 1}</span>
                    <span style={{ fontSize: 12.5, color: 'var(--obsidian)', overflowWrap: 'anywhere', lineHeight: 1.6 }}>
                      {m.before}
                      <mark style={{ background: 'var(--vermilion-soft)', color: '#B42318', fontWeight: 700, borderRadius: 3, padding: '0 2px' }}>{m.text}</mark>
                      {m.after}
                    </span>
                  </div>
                );
              })}
              {!searching && hits.length === 0 && (
                <div style={{ padding: 12, textAlign: 'center', color: 'var(--slate-light)', fontSize: 12.5 }}>{t('cmd_no_hits')}</div>
              )}
              {total > hits.length && !searching && (
                <div className="mono" style={{ fontSize: 10.5, color: 'var(--slate-light)', textAlign: 'center', padding: 6 }}>{t('cmd_hits_more', { n: total, shown: hits.length })}</div>
              )}
            </>
          )}

          {needle && cmdFiltered.length === 0 && !ast && (
            <div style={{ padding: 16, textAlign: 'center', color: 'var(--slate-light)', fontSize: 12.5 }}>{t('cmd_empty')}</div>
          )}
        </div>
      </div>
    </div>
  );
}

/** 正则合法性预检（引擎报错前先在前端拦住）。 */
function validRegex(pattern: string): boolean {
  try {
    new RegExp(pattern);
    return true;
  } catch {
    return false;
  }
}
