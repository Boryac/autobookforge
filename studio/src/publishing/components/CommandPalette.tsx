// ⌘K 指令面板：与原型一致的双语指令列表 + 书稿全文检索 / 替换（走 search_replace IPC），
// 支持 ↑ / ↓ / Enter 键盘导航。
import { useEffect, useId, useMemo, useRef, useState } from 'react';
import { useStudio, type Vars, type ViewName } from '../state/store';
import { translate, type I18nKey, type Lang } from '../i18n';
import { startCinemaTour } from './cinema';
import { Search } from './icons';
import { api } from '../ipc';
import { commandAvailability, describeCommand, queryRegisteredCommands, type CommandCategory, type CommandId } from '../core/commandRegistry';
import { useCommandShortcutBindings } from './views/Settings';
import type { BookAst, SearchMatch } from '../types';
import { MAX_SELECTED_SEARCH_CHAPTERS, selectableSearchChapters } from '../core/searchChapterScope';
import { buildOverlayIndex, replacementTextSection, reviewReplacement, undoReplacement, type ReplacementLocation, type ReplacementUndo } from '../core/replacementPreview';

type Hit = SearchMatch & { chapterId: string; chapterTitle: string; suggestionId?: number };
type Surface = 'draft' | 'original' | 'suggestions';

/** Never resolve a missing or ambiguous edition chapter to an unrelated ordinal. */
function uniqueChapterIndex(book: BookAst | null, id: string | undefined): number | undefined {
  if (!book || !id) return undefined;
  const index = book.chapters.findIndex(chapter => chapter.id === id);
  return index >= 0 && !book.chapters.some((chapter, i) => i !== index && chapter.id === id) ? index : undefined;
}
interface PendingReplacement {
  source: BookAst;
  key: string;
  revised: BookAst;
  blocks: number;
  total: number;
  locations: ReplacementLocation[];
}

interface Cmd {
  id: CommandId;
  label: string;
  sub: string;
  /** 另一语言的文案：中英文关键词都能搜到同一条指令。 */
  alt: string;
  act: () => void;
}

const GO_KEYS: Record<ViewName, CommandId & I18nKey> = {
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
    setView, setLayout, layout, toast, ast, original, busy, options, setOptions, t, lang, setAst, proof, setProofSelectedId,
  } = useStudio();
  const [q, setQ] = useState('');
  const [category, setCategory] = useState<CommandCategory | 'all'>('all');
  const shortcuts = useCommandShortcutBindings();
  const [active, setActive] = useState(0);
  const [replaceMode, setReplaceMode] = useState(false);
  const [replacement, setReplacement] = useState('');
  const [regex, setRegex] = useState(false);
  const [ignoreCase, setIgnoreCase] = useState(false);
  const [scope, setScope] = useState<'all' | 'chapter' | 'chosen' | 'chapter_set'>('all');
  const [chapterSetChoice, setChapterSetChoice] = useState<{ source: BookAst; ids: string[] } | null>(null);
  const [chapterFilter, setChapterFilter] = useState('');
  const [chapterLimit, setChapterLimit] = useState(60);
  const [chapterChoice, setChapterChoice] = useState<{ imported: BookAst | null; id: string } | null>(null);
  const [surface, setSurface] = useState<Surface>('draft');
  const [results, setResults] = useState<{ request: object; hits: Hit[]; total: number } | null>(null);
  const [replacing, setReplacing] = useState(false);
  const [pending, setPending] = useState<PendingReplacement | null>(null);
  const [lastReplacement, setLastReplacement] = useState<ReplacementUndo | null>(null);
  const undoCandidate = undoReplacement(ast, original, lastReplacement);
  useEffect(() => {
    if (lastReplacement && (original !== lastReplacement.imported || ast?.chapters !== lastReplacement.after)) {
      setLastReplacement(null);
    }
  }, [ast, original, lastReplacement]);
  const reviewing = useRef(false);
  const copy = (zh: string, en: string) => lang === 'en' ? en : zh;
  const inputRef = useRef<HTMLInputElement>(null);
  const rowRefs = useRef<Array<HTMLDivElement | null>>([]);
  const commandOptionPrefix = useId();
  const commandOptionId = (command: Cmd) => `${commandOptionPrefix}-${command.id}`;
  const other: Lang = lang === 'zh' ? 'en' : 'zh';

  useEffect(() => {
    if (!open) return;
    setQ('');
    setCategory('all');
    setActive(0);
    setReplaceMode(false);
    setSurface('draft');
    setScope('all');
    setChapterSetChoice(null);
    setChapterFilter('');
    setChapterLimit(60);
    setPending(null);
    const id = setTimeout(() => inputRef.current?.focus(), 60);
    return () => clearTimeout(id);
  }, [open]);

  const commands = useMemo<Cmd[]>(() => {
    const mk = (key: CommandId & I18nKey, sub: string, act: () => void, vars?: Vars): Cmd => ({
      id: key,
      label: t(key, vars),
      sub,
      alt: translate(other, key, vars),
      act,
    });
    const go = (view: ViewName) => {
      const shortcut = shortcuts[GO_KEYS[view]];
      return mk(GO_KEYS[view], shortcut ? t('cmd_sub_shortcut', { n: shortcut.replace('Primary+', 'Ctrl/⌘+') }) : '', () => setView(view));
    };
    const list: Cmd[] = [
      go('overview'),
      go('layout'),
      mk('cmd_sim_kindle', t('nav_layout'), () => {
        setLayout({ device: 'kindle' });
        setView('layout');
      }),
      mk('cmd_toggle_vrl', layout.verticalRL ? t('cmd_sub_now_on') : t('cmd_sub_now_off'), () => {
        setLayout({ verticalRL: !layout.verticalRL });
        setView('layout');
      }),
      go('cover'),
      go('proofread'),
      go('preflight'),
      go('assets'),
      go('settings'),
    ];
    if (ast) {
      const output = mk('cmd_forge_book', t('cmd_sub_forge'), () => setView('preflight'), { title: ast.title });
      list.push({ ...output, label: lang === 'en' ? 'Review export options' : '检查并选择导出', sub: ast.title });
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
  }, [ast, layout.verticalRL, options.formats, setView, setLayout, setOptions, toast, lang, shortcuts, t, other]);

  const needle = q.trim();
  const categoryLabels: Record<CommandCategory | 'all', string> = {
    all: copy('全部命令', 'All commands'), navigation: copy('导航', 'Navigation'), layout: copy('排版', 'Layout'),
    output: copy('输出', 'Output'), workspace: copy('工作台', 'Workspace'), help: copy('帮助', 'Help'),
  };
  const context = { hasBook: Boolean(ast), busy };
  const cmdFiltered = queryRegisteredCommands(commands, needle, context)
    .filter(command => category === 'all' || describeCommand(command.id).category === category);
  const regexInvalid = regex && needle.length > 0 && !validRegex(needle);
  const sourceIndex = useMemo(() => surface === 'suggestions' && ast ? buildOverlayIndex(ast, proof) : null, [surface, ast, proof]);
  const searchBook = surface === 'original' ? original : sourceIndex?.book ?? ast;
  const currentChapterId = ast?.chapters[layout.chapterIdx]?.id;
  const chosenId = chapterChoice?.imported === original ? chapterChoice.id : undefined;
  const selectableChapters = useMemo(() => {
    if (scope !== 'chosen' || !searchBook) return [];
    const counts = new Map<string, number>();
    for (const { id } of searchBook.chapters) counts.set(id, (counts.get(id) ?? 0) + 1);
    return searchBook.chapters.flatMap(({ id, title }, i) => id && counts.get(id) === 1 ? [{ id, title, ordinal: i + 1 }] : []);
  }, [scope, searchBook]);
  const scopeId = scope === 'chosen' ? chosenId : currentChapterId;
  const scopeChapter = scope === 'all' || scope === 'chapter_set' ? null : uniqueChapterIndex(searchBook, scopeId);
  const chapterSetIds = scope === 'chapter_set' && chapterSetChoice?.source === searchBook ? chapterSetChoice.ids : undefined;
  const selectionCandidates = useMemo(() => scope === 'chapter_set' && searchBook ? selectableSearchChapters(searchBook) : [], [scope, searchBook]);
  const filteredCandidates = selectionCandidates.filter(chapter => chapter.title.toLocaleLowerCase().includes(chapterFilter.trim().toLocaleLowerCase()));
  const missingScopedChapter = scope === 'chapter_set' ? !chapterSetIds?.length : scopeChapter === undefined;
  const scopeIds = chapterSetIds?.length ? chapterSetIds : undefined;
  const searchRequest = useMemo(() => open && searchBook && needle && !regexInvalid && !missingScopedChapter
    ? { book: searchBook, query: needle, regex, case_insensitive: ignoreCase, scope_chapter: scopeChapter,
        ...(scopeIds ? { scope_chapter_ids: scopeIds } : {}) }
    : null, [open, searchBook, needle, regexInvalid, missingScopedChapter, scopeChapter, scopeIds, regex, ignoreCase]);

  function toggleChapter(id: string) {
    if (!searchBook || scope !== 'chapter_set') return;
    const wanted = new Set(chapterSetIds);
    if (wanted.has(id)) wanted.delete(id);
    else if (wanted.size < MAX_SELECTED_SEARCH_CHAPTERS) wanted.add(id);
    else return;
    const ids = selectionCandidates.filter(chapter => wanted.has(chapter.id)).map(chapter => chapter.id);
    if (ids.length !== wanted.size) return;
    setChapterSetChoice(ids.length ? { source: searchBook, ids } : null);
    setPending(null);
    setActive(0);
  }
  const wantSearch = searchRequest !== null;
  const currentResults = results?.request === searchRequest ? results : null;
  const hits = currentResults?.hits ?? [];
  const total = currentResults?.total ?? 0;
  const searching = wantSearch && !currentResults;
  const requestKey = JSON.stringify([needle, regex, ignoreCase, scope, scope === 'all' ? null : scopeId, scopeChapter, scopeIds, replacement, surface, replaceMode]);
  const latest = useRef({ ast, requestKey, open });
  latest.current = { ast, requestKey, open };
  const draft = open && pending?.source === ast && pending.key === requestKey ? pending : null;

  // Results belong only to the exact searched snapshot/request, never an older layer.
  useEffect(() => {
    if (!searchRequest) return;
    let alive = true;
    const id = setTimeout(() => {
      const { book, ...query } = searchRequest;
      api.searchReplace(book, { ...query, replacement: '', replace: false })
        .then((r) => {
          if (!alive) return;
          if (r.error) throw new Error(r.error);
          const hits = r.matches.slice(0, MAX_HITS).flatMap(match => {
            const chapter = book.chapters[match.chapter_index];
            if (!chapter) return [];
            const anchored = { ...match, chapterId: chapter.id, chapterTitle: chapter.title };
            if (!sourceIndex) return [anchored];
            const proposal = sourceIndex.records[match.chapter_index]?.[match.block_index];
            return proposal ? [{ ...anchored, block_index: proposal.patch.block_index, suggestionId: proposal.id }] : [];
          });
          setResults({ request: searchRequest, hits, total: r.total });
        })
        .catch((e) => {
          if (!alive) return;
          setResults({ request: searchRequest, hits: [], total: 0 });
          toast(t('toast_search_fail', { msg: (e as Error).message }), '#F04438');
        });
    }, SEARCH_DEBOUNCE_MS);
    return () => {
      alive = false;
      clearTimeout(id);
    };
  }, [searchRequest, sourceIndex, t, toast]);

  // 可键盘遍历的行：指令在前，书稿命中在后。
  const rows: Array<{ kind: 'cmd' | 'hit'; item: Cmd | Hit }> = [
    ...cmdFiltered.map((c) => ({ kind: 'cmd' as const, item: c })),
    ...(replaceMode || wantSearch ? hits.map((h) => ({ kind: 'hit' as const, item: h })) : []),
  ];
  const idx = Math.min(active, Math.max(0, rows.length - 1));
  const selected = rows[idx];
  const activeCommandId = open && selected?.kind === 'cmd' ? commandOptionId(selected.item as Cmd) : undefined;

  useEffect(() => {
    rowRefs.current[idx]?.scrollIntoView?.({ block: 'nearest' });
  }, [idx, activeCommandId]);

  const currentHitIndex = (hit: Hit): number | undefined => {
    const index = uniqueChapterIndex(ast, hit.chapterId);
    if (index === undefined || surface !== 'original') return index;
    const imported = original?.chapters[hit.chapter_index]?.blocks[hit.block_index];
    const current = ast?.chapters[index]?.blocks[hit.block_index];
    return imported && current && imported.kind === current.kind && imported.text === current.text ? index : undefined;
  };

  function run(row: { kind: 'cmd' | 'hit'; item: Cmd | Hit } | undefined) {
    if (!row) return;
    if (row.kind === 'cmd' && commandAvailability((row.item as Cmd).id, context) !== 'available') return;
    if (row.kind === 'cmd') {
      onClose();
      (row.item as Cmd).act();
      return;
    }
    const hit = row.item as Hit;
    if (hit.suggestionId != null) {
      onClose();
      setProofSelectedId(hit.suggestionId);
      setView('proofread');
      return;
    }
    const currentIndex = currentHitIndex(hit);
    if (currentIndex === undefined) return;
    onClose();
    setLayout({ chapterIdx: currentIndex });
    setView('layout');
  }

  async function previewReplacement() {
    if (!ast || busy || !needle || reviewing.current || regexInvalid || surface !== 'draft' || missingScopedChapter) return;
    const source = ast;
    const key = requestKey;
    reviewing.current = true;
    setReplacing(true);
    setPending(null);
    try {
      // The engine returns a new in-memory AST. No editor or source state is changed here.
      const r = await api.searchReplace(source, {
        query: needle, regex, case_insensitive: ignoreCase, scope_chapter: scopeChapter,
        ...(scopeIds ? { scope_chapter_ids: scopeIds } : {}), replacement, replace: true,
      });
      if (!latest.current.open || latest.current.ast !== source || latest.current.requestKey !== key) return;
      if (r.replacement_hold === 'match_limit' || r.replacement_hold === 'zero_width_match') {
        toast(r.replacement_hold === 'match_limit'
          ? copy('替换超过 500 处匹配，草稿未改动。请缩小检索范围。', 'More than 500 matches. Draft unchanged. Narrow your search.')
          : copy('替换命中了空位置，草稿未改动。请改用能匹配正文文字的表达式。', 'This pattern matches an empty position. Draft unchanged. Use a pattern that matches text.'), '#F79009');
        return;
      }
      if (r.error) throw new Error(r.error);
      if (!r.ast || r.replaced_blocks === 0) {
        toast(copy('没有需要替换的内容。', 'No text would change.'), '#F79009');
        return;
      }
      const allowIds = scopeIds ? new Set(scopeIds) : undefined;
      const reviewed = reviewReplacement(source, r.ast, r.replaced_blocks, (chapter, id) =>
        allowIds ? allowIds.has(id) : scopeChapter === null || scopeChapter === chapter);
      if (!reviewed) {
        toast(copy('返回的替换结果与选定范围不一致，草稿未改。', 'Replacement results did not match the requested scope. Draft unchanged.'), '#F79009');
        return;
      }
      setPending({ source, key, ...reviewed, blocks: r.replaced_blocks, total: r.total });
    } catch (e) {
      if (latest.current.ast === source && latest.current.requestKey === key) {
        toast(t('toast_search_fail', { msg: e instanceof Error ? e.message : String(e) }), '#F04438');
      }
    } finally {
      reviewing.current = false;
      setReplacing(false);
    }
  }

  function commitReplacement() {
    if (!draft || busy || latest.current.ast !== draft.source || latest.current.requestKey !== draft.key) return;
    if (original) setLastReplacement({ imported: original, before: draft.source.chapters, after: draft.revised.chapters });
    setAst(draft.revised);
    setPending(null);
    toast(t('toast_replaced', { n: draft.total, blocks: draft.blocks }), '#12B76A');
    onClose();
  }

  function undoLastReplacement() {
    if (!latest.current.open || latest.current.ast !== ast || busy || !undoCandidate) return;
    setLastReplacement(null);
    setPending(null);
    setAst(undoCandidate);
    toast(copy('已撤销上次替换。', 'Last replacement undone.'), '#12B76A');
  }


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
            aria-activedescendant={activeCommandId}
            aria-autocomplete="list"
            value={q}
            placeholder={t('cmd_placeholder')}
            onChange={(e) => { setQ(e.target.value); setActive(0); }}
            onKeyDown={(e) => {
              if (e.nativeEvent.isComposing || e.key === 'Process') return;
              if (e.key === 'ArrowDown') { e.preventDefault(); setActive((a) => (rows.length ? (a + 1) % rows.length : 0)); }
              else if (e.key === 'ArrowUp') { e.preventDefault(); setActive((a) => (rows.length ? (a - 1 + rows.length) % rows.length : 0)); }
              else if (e.key === 'Enter') { e.preventDefault(); if (replaceMode && (e.ctrlKey || e.metaKey)) void previewReplacement(); else run(rows[idx]); }
            }}
            style={{ flex: 1, border: 'none', outline: 'none', background: 'transparent', fontSize: 14, color: 'var(--obsidian)' }}
          />
          {ast && (
            <button className={`tag-pill ${replaceMode ? 'active' : ''}`} style={{ fontSize: 11 }} aria-pressed={replaceMode} onClick={() => { setPending(null); setReplaceMode(!replaceMode); }}>
              {t('cmd_replace_mode')}
            </button>
          )}
          <kbd style={{ fontFamily: 'var(--font-mono)', fontSize: 11, padding: '2px 7px', borderRadius: 5, background: 'rgba(17,17,19,0.08)' }}>ESC</kbd>
        </div>

        <div style={{ padding: '6px 18px', borderBottom: '1px solid var(--border)' }}>
          <label>{copy('命令类别', 'Command category')}{' '}
            <select value={category} onChange={e => { setCategory(e.target.value as CommandCategory | 'all'); setActive(0); }}>
              {(Object.keys(categoryLabels) as Array<CommandCategory | 'all'>).map(key => <option key={key} value={key}>{categoryLabels[key]}</option>)}
            </select>
          </label>
        </div>
        {ast && (
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '10px 18px', borderBottom: '1px solid var(--border)', flexWrap: 'wrap', background: 'rgba(244,241,237,0.55)' }}>
            <button className={`tag-pill ${regex ? 'active' : ''}`} style={{ fontSize: 11 }} onClick={() => setRegex(!regex)}>{t('cmd_regex')}</button>
            <button className={`tag-pill ${ignoreCase ? 'active' : ''}`} style={{ fontSize: 11 }} onClick={() => setIgnoreCase(!ignoreCase)}>{t('cmd_ignore_case')}</button>
            <div className="lang-switch" role="group" aria-label={copy('章节范围', 'Chapter scope')} style={{ marginLeft: 4 }}>
              <button className={`lang-opt ${scope === 'all' ? 'active' : ''}`} aria-pressed={scope === 'all'} onClick={() => { setScope('all'); setActive(0); }}>{t('cmd_scope_all')}</button>
              <button className={`lang-opt ${scope === 'chapter' ? 'active' : ''}`} aria-pressed={scope === 'chapter'} onClick={() => { setScope('chapter'); setActive(0); }}>{t('cmd_scope_chapter')}</button>
              <button className={`lang-opt ${scope === 'chosen' ? 'active' : ''}`} aria-pressed={scope === 'chosen'} onClick={() => { setScope('chosen'); setActive(0); }}>{copy('选定章节', 'Chosen chapter')}</button>
              <button className={`lang-opt ${scope === 'chapter_set' ? 'active' : ''}`} aria-pressed={scope === 'chapter_set'}
                onClick={() => { setScope('chapter_set'); setPending(null); setActive(0); }}>
                {copy('多章节', 'Selected chapters')}
              </button>
            </div>
            {scope === 'chapter_set' && <fieldset style={{ width: '100%', minWidth: 0 }}>
              <legend>{copy('勾选检索章节', 'Choose chapters to search')}</legend>
              <label>{copy('筛选章节标题', 'Filter chapter titles')}{' '}
                <input type="search" value={chapterFilter} onChange={event => { setChapterFilter(event.target.value); setChapterLimit(60); }} />
              </label>{' '}
              <span role="status">{copy(`已选 ${scopeIds?.length ?? 0} 章`, `${scopeIds?.length ?? 0} chapters selected`)}</span>{' '}
              <button type="button" className="btn-secondary" disabled={!chapterSetChoice}
                onClick={() => { setChapterSetChoice(null); setPending(null); setActive(0); }}>
                {copy('清空章节选择', 'Clear chapter selection')}
              </button>
              {chapterSetChoice && !scopeIds && <p role="status">{copy('当前文稿或检索层已变化，请重新选择章节。', 'The draft or search layer changed. Choose chapters again.')}</p>}
              {filteredCandidates.length === 0 && <p>{copy('没有匹配的可选章节。', 'No matching selectable chapters.')}</p>}
              <div style={{ maxHeight: 140, overflowY: 'auto' }}>
                {filteredCandidates.slice(0, chapterLimit).map(chapter => {
                  const checked = scopeIds?.includes(chapter.id) ?? false;
                  return <label key={chapter.id} style={{ display: 'block' }}>
                    <input type="checkbox" checked={checked}
                      disabled={!checked && (scopeIds?.length ?? 0) >= MAX_SELECTED_SEARCH_CHAPTERS}
                      onChange={() => toggleChapter(chapter.id)} /> {chapter.ordinal}. {chapter.title}
                  </label>;
                })}
              </div>
              {filteredCandidates.length > chapterLimit && <button type="button" className="btn-secondary" onClick={() => setChapterLimit(limit => limit + 60)}>
                {copy('显示更多章节', 'Show more chapters')}
              </button>}
            </fieldset>}
            {scope === 'chosen' && <select aria-label={copy('选择章节', 'Choose a chapter')}
              value={scopeChapter === undefined ? '' : chosenId ?? ''} style={{ minWidth: 0, maxWidth: '100%' }}
              onChange={event => {
                const id = event.target.value;
                setChapterChoice(id ? { imported: original, id } : null);
                setActive(0);
                setPending(null);
              }}>
              <option value="">{copy('选择章节…', 'Choose a chapter…')}</option>
              {selectableChapters.map(chapter => <option key={chapter.id} value={chapter.id}>{chapter.ordinal}. {chapter.title}</option>)}
            </select>}
            <div role="group" aria-label={copy('检索对象', 'Search layers')} style={{ display: 'flex', gap: 4 }}>
              <button className="tag-pill" aria-pressed={surface === 'draft'} onClick={() => { setSurface('draft'); setActive(0); setPending(null); }}>{copy('正文草稿', 'Draft text')}</button>
              <button className="tag-pill" aria-pressed={surface === 'original'} disabled={!original} onClick={() => { setSurface('original'); setActive(0); setPending(null); }}>{copy('导入原稿', 'Imported original')}</button>
              <button className="tag-pill" aria-pressed={surface === 'suggestions'} onClick={() => { setSurface('suggestions'); setActive(0); setPending(null); }}>{copy('修订建议', 'Suggestions')}</button>
            </div>
            {surface !== 'draft' && <span>{surface === 'original'
              ? copy('本次导入时的文本快照，仅供查阅。', 'Read-only text snapshot from this import.')
              : copy('建议只检索，不替换。', 'Suggestions are searchable, not replaceable.')}</span>}
            {scope === 'chosen' && missingScopedChapter && <span role="status">{chosenId
              ? copy('所选章节在此版本无唯一对应，请重新选择。', 'The chosen chapter has no unique counterpart in this version. Choose another chapter.')
              : copy('先选择要检索的章节。', 'Choose which chapter to search first.')}</span>}
            {scope === 'chapter' && missingScopedChapter && <span role="status">{copy('当前章节在此版本中没有唯一对应。', 'This chapter has no unique counterpart in the selected version.')}</span>}
            {replaceMode && surface === 'draft' && <>
            <input
              type="text"
              value={replacement}
              aria-label={t('cmd_replace_with')}
              placeholder={t('cmd_replace_with')}
              onChange={(e) => setReplacement(e.target.value)}
              onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); void previewReplacement(); } }}
              style={{ flex: 1, minWidth: 120, height: 30, padding: '0 10px', borderRadius: 8, border: '1px solid var(--border-strong)', background: '#fff', fontSize: 13, color: 'var(--obsidian)', outline: 'none' }}
            />
            <button className="btn-vermilion" style={{ padding: '6px 12px', fontSize: 12 }} disabled={busy || !needle || regexInvalid || missingScopedChapter || replacing || total === 0 || searching} onClick={() => void previewReplacement()}>
              {copy('预览替换', 'Preview replacement')}{searching ? '' : ` (${total})`}
            </button>
            </>}
          </div>
        )}

        {open && undoCandidate && <button className="btn-secondary" type="button" disabled={busy} onClick={undoLastReplacement} style={{ margin: '8px 18px' }}>
          {copy('撤销上次替换', 'Undo last replacement')}
        </button>}

        {draft && <section aria-label={copy('确认替换', 'Confirm replacement')} style={{ padding: 14, borderBottom: '1px solid var(--border)' }}>
          <p role="status">{copy(`将修改草稿中的 ${draft.blocks} 个段落或标题。原始文件不会改变。`, `This changes ${draft.blocks} text blocks in the draft. The source file stays unchanged.`)}</p>
          {scopeIds && <p>{copy(`仅限已选的 ${scopeIds.length} 章。`, `Limited to the ${scopeIds.length} selected chapters.`)}</p>}
          <ReplacementCompare key={draft.key} draft={draft} copy={copy} />
          <button className="btn-secondary" onClick={() => setPending(null)}>{copy('取消', 'Cancel')}</button>{' '}
          <button className="btn-vermilion" disabled={busy} onClick={commitReplacement}>{copy('确认替换', 'Confirm replacement')}</button>
        </section>}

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
                id={commandOptionId(c)}
                role="option"
                aria-selected={i === idx}
                ref={(el) => { rowRefs.current[i] = el; }}
                className={`ir-node ${i === idx ? 'active' : ''}`}
                style={{ padding: '10px 14px', marginBottom: 2 }}
                onMouseEnter={() => setActive(i)}
                onClick={() => run(rows[i])}
              >
                <span style={{ fontWeight: 600, color: 'var(--obsidian)' }}>{c.label}</span>
                <span className="mono" style={{ fontSize: 11, color: 'var(--slate-light)' }}>{categoryLabels[describeCommand(c.id).category]}{c.sub ? ` · ${c.sub}` : ''}</span>
              </div>
            );
          })}

          {needle && searchBook && !regexInvalid && !missingScopedChapter && (
            <>
              <div className="mono" style={{ fontSize: 10.5, color: 'var(--slate-light)', padding: '8px 14px 2px', letterSpacing: '0.06em' }}>
                {t('cmd_section_hits')} · {searching ? t('cmd_searching') : total}
              </div>
              {hits.map((m) => {
                const i = rows.findIndex((r) => r.kind === 'hit' && r.item === m);
                const missingTarget = m.suggestionId == null && currentHitIndex(m) === undefined;
                return (
                  <div
                    key={`${m.suggestionId ?? surface}:${m.chapter_index}:${m.block_index}:${m.start}`}
                    role="option"
                    aria-disabled={missingTarget}
                    aria-selected={i === idx}
                    ref={(el) => { rowRefs.current[i] = el; }}
                    className={`ir-node ${i === idx ? 'active' : ''}`}
                    style={{ padding: '9px 14px', marginBottom: 2, flexDirection: 'column', alignItems: 'stretch', gap: 2 }}
                    onMouseEnter={() => setActive(i)}
                    onClick={() => run(rows[i])}
                  >
                    <span className="mono" style={{ fontSize: 10.5, color: 'var(--slate-light)' }}>{m.chapterTitle} · {t('cmd_block')} {m.block_index + 1}</span>
                    <span style={{ fontSize: 12.5, color: 'var(--obsidian)', overflowWrap: 'anywhere', lineHeight: 1.6 }}>
                      {m.before}
                      <mark style={{ background: 'var(--vermilion-soft)', color: '#B42318', fontWeight: 700, borderRadius: 3, padding: '0 2px' }}>{m.text}</mark>
                      {m.after}
                      {missingTarget && <small> · {copy('当前草稿中没有相同位置的对应文本', 'No matching text at this position in the draft')}</small>}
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

function ReplacementCompare({ draft, copy }: {
  draft: PendingReplacement; copy: (zh: string, en: string) => string;
}) {
  const [selected, setSelected] = useState(0);
  const index = Math.min(selected, draft.locations.length - 1);
  const { chapter, block } = draft.locations[index];
  const subject = draft.source.chapters[chapter];
  return <div>
    <label>{copy('修改段落', 'Changed block')}{' '}
      <select aria-label={copy('修改段落', 'Changed block')} value={index}
        onChange={event => setSelected(Number(event.currentTarget.value))}>
        {draft.locations.map((loc, i) => <option key={i} value={i}>
          {i + 1}. {copy(`第 ${loc.chapter + 1} 章 · 第 ${loc.block + 1} 段`, `Chapter ${loc.chapter + 1} · Block ${loc.block + 1}`)}
        </option>)}
      </select>
    </label>
    <p>{subject.title.slice(0, 120)} · {block + 1}</p>
    <div key={`${chapter}:${block}`} style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
      <ReplacementSide kind="before" text={subject.blocks[block].text} copy={copy} />
      <ReplacementSide kind="after" text={draft.revised.chapters[chapter].blocks[block].text} copy={copy} />
    </div>
  </div>;
}

function ReplacementSide({ kind, text, copy }: {
  kind: 'before' | 'after'; text: string; copy: (zh: string, en: string) => string;
}) {
  const [part, setPart] = useState(0);
  const section = replacementTextSection(text, part);
  const label = kind === 'before' ? copy('替换前', 'Before replacement') : copy('替换后', 'After replacement');
  return <section data-replacement-side={kind} aria-label={label} style={{ flex: '1 1 15rem', minWidth: 0 }}>
    <strong>{label}</strong>
    <div style={{ maxHeight: 160, overflowY: 'auto', whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
      {kind === 'before' ? <del>{section.text}</del> : <ins>{section.text || copy('（已清空）', '(cleared)')}</ins>}
    </div>
    {section.total > 1 && <div>
      <button type="button" className="btn-secondary" disabled={part === 0}
        onClick={() => setPart(part - 1)}>{copy('上一片段', 'Previous section')}</button>{' '}
      <span role="status">{part + 1}/{section.total}</span>{' '}
      <button type="button" className="btn-secondary" disabled={part + 1 >= section.total}
        onClick={() => setPart(part + 1)}>{copy('下一片段', 'Next section')}</button>
    </div>}
  </section>;
}
