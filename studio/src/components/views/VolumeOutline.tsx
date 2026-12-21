import { useEffect, useId, useRef, useState } from 'react';
import type { BookAst, StudioVolume } from '../../types';
import { useStudio } from '../../state/store';
import { addVolume, assignVolume, contiguousVolumePlan, MAX_STUDIO_VOLUMES, validatedVolumeName } from '../../core/volumes';
import { api, isTauri } from '../../ipc';
import { isStudioDraftPath, styleForDraft } from '../../core/studioDraft';

export function VolumeOutline({ ast, original, chapterIndex, busy, choose, change, reorder }: {
  ast: BookAst; original: BookAst | null; chapterIndex: number; busy: boolean;
  choose: (index: number) => void; change: (volumes: StudioVolume[]) => void;
  reorder: (reviewed: BookAst, orderedIds: string[]) => void;
}) {
  const { lang, options, busy: appBusy } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const id = useId();
  const [name, setName] = useState('');
  const [query, setQuery] = useState('');
  const [management, setManagement] = useState<{ mode: 'rename' | 'remove'; volume: StudioVolume; name: string } | null>(null);
  const [managementNotice, setManagementNotice] = useState('');
  const [orderReview, setOrderReview] = useState<{
    source: BookAst; volumeName: string; plan: ReturnType<typeof contiguousVolumePlan>;
  } | null>(null);
  const actionFocus = useRef<HTMLButtonElement | null>(null);
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const [destination, setDestination] = useState('');
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const [receipt, setReceipt] = useState('');
  const saveLock = useRef(false);
  const generation = useRef(0);
  useEffect(() => {
    generation.current++;
    setName(''); setQuery(''); setCollapsed(new Set()); setDestination(''); setError(''); setReceipt('');
    setManagement(null); setManagementNotice(''); setOrderReview(null);
  }, [original]);
  const volumes = ast.studio_volumes ?? [];
  const active = ast.chapters[chapterIndex];
  const term = query.trim().toLocaleLowerCase();
  const owner = new Map<string, string>();
  for (const group of volumes) for (const member of group.chapter_ids) owner.set(member, group.id);
  const buckets = new Map<string, { chapter: BookAst['chapters'][number]; index: number }[]>();
  ast.chapters.forEach((chapter, index) => {
    const key = owner.get(chapter.id) ?? '';
    if (!buckets.has(key)) buckets.set(key, []);
    buckets.get(key)!.push({ chapter, index });
  });
  const groups = [...volumes.map(v => ({ id: v.id, name: v.name })), { id: '', name: t('未分卷', 'Unassigned') }]
    .map(group => {
      const all = buckets.get(group.id) ?? [];
      const nameMatch = group.name.toLocaleLowerCase().includes(term);
      return { ...group, rows: nameMatch ? all : all.filter(row => row.chapter.title.toLocaleLowerCase().includes(term)), count: all.length, nameMatch };
    }).filter(group => group.nameMatch || group.rows.length > 0);
  const blocked = busy || appBusy;
  const managed = management && volumes.find(volume => volume.id === management.volume.id);
  const stillCurrent = managed && management && managed === management.volume;
  const newName = management && validatedVolumeName(management.name);
  const searchInput = useRef<HTMLInputElement>(null);

  function finishManagement() {
    setManagement(null);
    setOrderReview(null);
    if (actionFocus.current?.isConnected) actionFocus.current.focus();
    else searchInput.current?.focus();
    actionFocus.current = null;
  }
  return <details style={{ padding: '4px 8px' }}>
    <summary>{t('卷与章', 'Volumes and chapters')}</summary>
    <p>{t('分卷不改变正文顺序。可在印前预检中选择把卷标题写入 EPUB 目录。', 'Volumes do not reorder the manuscript. Optionally include headings in the EPUB table of contents in Preflight.')}</p>
    <form onSubmit={e => {
      e.preventDefault();
      if (blocked) return;
      const next = addVolume(volumes, name);
      if (next) { change(next); setName(''); setError(''); }
      else setError(t('请输入有效卷名，最多 200 卷。', 'Enter a valid volume name. Up to 200 volumes are supported.'));
    }}>
      <label htmlFor={`${id}-name`}>{t('卷名', 'Volume name')}</label>{' '}
      <input id={`${id}-name`} value={name} maxLength={100} onChange={e => setName(e.target.value)} />{' '}
      <button className="btn-secondary" disabled={blocked || !name.trim() || volumes.length >= MAX_STUDIO_VOLUMES}>{t('新建卷', 'Create volume')}</button>
    </form>
    {active && volumes.length > 0 && <p>
      <label htmlFor={`${id}-assign`}>{t('当前章所属卷：', 'Move current chapter to: ')}{active.title}</label>{' '}
      <select id={`${id}-assign`} disabled={blocked} value={owner.get(active.id) ?? ''} onChange={e => change(assignVolume(volumes, active.id, e.target.value))}>
        <option value="">{t('未分卷', 'Unassigned')}</option>
        {volumes.map(v => <option key={v.id} value={v.id}>{v.name}</option>)}
      </select>
    </p>}
    <label htmlFor={`${id}-search`}>{t('搜索卷名或章名', 'Search volumes or chapters')}</label>{' '}
    <input type="search" ref={searchInput} id={`${id}-search`} value={query} onChange={e => setQuery(e.target.value)} />
    {management && <fieldset style={{ margin: '6px 0' }} onKeyDown={e => { if (e.key === 'Escape') { e.preventDefault(); finishManagement(); } }}>
      <legend>{management.mode === 'rename' ? t('重命名卷', 'Rename volume') : t('从大纲移除卷', 'Remove volume from outline')}: {management.volume.name}</legend>
      {!stillCurrent ? <p role="status">{t('卷已发生变化，请重新选择。', 'This volume changed. Select it again.')}</p>
        : management.mode === 'rename' ? <form onSubmit={e => {
          e.preventDefault();
          if (blocked || !newName || !stillCurrent) return;
          if (newName !== managed.name) {
            change(volumes.map(volume => volume.id === managed.id ? { ...volume, name: newName } : volume));
            setManagementNotice(t(`卷名已改为「${newName}」。`, `Volume renamed to “${newName}”.`));
            if (term && !newName.toLocaleLowerCase().includes(term)) actionFocus.current = null;
          }
          finishManagement();
        }}>
          <label htmlFor={`${id}-rename`}>{t('新卷名', 'New volume name')}</label>{' '}
          <input autoFocus id={`${id}-rename`} value={management.name} maxLength={Math.max(100, management.volume.name.length)}
            onChange={e => setManagement({ ...management, name: e.target.value })} />{' '}
          <button className="btn-secondary" disabled={blocked || !newName}>{t('保存卷名', 'Save volume name')}</button>
        </form>
        : <>
          <p>{t(`${managed.chapter_ids.length} 章将移到「未分卷」。不会删除任何章节，也不会改变原稿顺序。`,
            `${managed.chapter_ids.length} chapters will become unassigned. No chapter is deleted, and manuscript order stays the same.`)}</p>
          <button type="button" className="btn-secondary" disabled={blocked} onClick={() => {
            if (blocked || !stillCurrent) return;
            change(volumes.filter(volume => volume.id !== managed.id));
            setCollapsed(old => { const next = new Set(old); next.delete(managed.id); return next; });
            setManagementNotice(t(`已移除「${managed.name}」，原稿章节保留。`, `Removed “${managed.name}”; the manuscript chapters were kept.`));
            actionFocus.current = null; finishManagement();
          }}>{t('确认移除卷', 'Confirm remove volume')}</button>
        </>}
      <button type="button" className="btn-secondary" autoFocus={management.mode === 'remove'} onClick={finishManagement}>{t('取消', 'Cancel')}</button>
    </fieldset>}
    {orderReview && <fieldset style={{ margin: '6px 0' }} onKeyDown={e => { if (e.key === 'Escape') { e.preventDefault(); finishManagement(); } }}>
      <legend>{t('预览连续排列卷内章节', 'Preview contiguous volume order')}: {orderReview.volumeName}</legend>
      {orderReview.source !== ast ? <p role="status">{t('草稿已变化，请重新预览。', 'The draft changed. Review the order again.')}</p>
        : orderReview.plan.status === 'invalid' ? <p role="alert">{t('无法核对卷章关系，未更改草稿。', 'Could not validate volume membership. The draft is unchanged.')}</p>
          : orderReview.plan.status === 'unchanged' ? <p role="status">{t('这个卷的章节已连续排列。', 'This volume does not need to be regrouped.')}</p>
            : <>
              <p>{t('本卷章节会集中到本卷首章旁，其他章节的相对顺序不变。不修改正文或分卷。',
                'Collects this volume’s chapters beside its first chapter. Other chapters keep their relative order. Text and volume membership do not change.')}</p>
              <ol style={{ maxHeight: 220, overflowY: 'auto' }}>
                {orderReview.plan.changed.map(chapter => <li key={chapter.id}>{chapter.title}: {chapter.from} → {chapter.to}</li>)}
              </ol>
              <button type="button" className="btn-secondary" disabled={blocked} onClick={() => {
                if (blocked || orderReview.source !== ast || orderReview.plan.status !== 'ready') return;
                reorder(orderReview.source, orderReview.plan.ids);
                finishManagement();
              }}>{t('确认草稿排列', 'Apply order to draft')}</button>
            </>}
      <button type="button" className="btn-secondary" autoFocus onClick={finishManagement}>{t('关闭排列预览', 'Close order preview')}</button>
    </fieldset>}
    {managementNotice && <p role="status">{managementNotice}</p>}
    {groups.length === 0 && <p role="status">{t('没有匹配项。', 'No matches.')}</p>}
    {groups.map(group => {
      const open = !!term || !collapsed.has(group.id);
      const list = `${id}-volume-${group.id || 'unassigned'}`;
      return <div key={group.id}>
        <button type="button" className="btn-secondary" aria-controls={list} aria-expanded={open} disabled={!!term}
          onClick={() => setCollapsed(old => {
            const next = new Set(old); if (next.has(group.id)) next.delete(group.id); else next.add(group.id); return next;
          })}>{group.name} · {term ? group.rows.length : group.count}</button>
        {group.id && <span role="group" aria-label={t(`管理卷：${group.name}`, `Manage volume: ${group.name}`)}>
          <button type="button" className="btn-secondary" disabled={blocked} aria-label={t(`重命名卷：${group.name}`, `Rename volume: ${group.name}`)}
            onClick={e => {
              const volume = volumes.find(v => v.id === group.id);
              if (!volume) return;
              actionFocus.current = e.currentTarget; setManagementNotice(''); setOrderReview(null);
              setManagement({ mode: 'rename', volume, name: volume.name });
            }}>{t('重命名', 'Rename')}</button>
          <button type="button" className="btn-secondary" disabled={blocked} aria-label={t(`移除卷：${group.name}`, `Remove volume: ${group.name}`)}
            onClick={e => {
              const volume = volumes.find(v => v.id === group.id);
              if (!volume) return;
              actionFocus.current = e.currentTarget; setManagementNotice(''); setOrderReview(null);
              setManagement({ mode: 'remove', volume, name: volume.name });
            }}>{t('移除', 'Remove')}</button>
          <button type="button" className="btn-secondary" disabled={blocked}
            aria-label={t(`预览连续排列：${group.name}`, `Review contiguous order: ${group.name}`)}
            onClick={event => {
              actionFocus.current = event.currentTarget;
              setManagement(null);
              setOrderReview({ source: ast, volumeName: group.name, plan: contiguousVolumePlan(ast, group.id) });
            }}>{t('连续排列', 'Group chapters')}</button>
        </span>}
        <ul id={list} hidden={!open} style={{ maxHeight: 240, overflow: 'auto' }}>
          {open && group.rows.map(({ chapter, index }) => <li key={chapter.id}>
            <button type="button" className="btn-secondary" aria-current={index === chapterIndex ? 'location' : undefined} onClick={() => choose(index)}>{chapter.title}</button>
          </li>)}
        </ul>
      </div>;
    })}
    {isTauri() && <form onSubmit={e => {
      e.preventDefault();
      if (blocked || saveLock.current || !isStudioDraftPath(destination)) return;
      saveLock.current = true; setPending(true); setError(''); setReceipt('');
      const source = generation.current;
      void api.saveStudioDraft(destination.trim(), ast, styleForDraft(options)).then(
        path => { if (generation.current === source) setReceipt(path); },
        reason => { if (generation.current === source) setError(reason instanceof Error ? reason.message : String(reason)); },
      ).finally(() => { saveLock.current = false; setPending(false); });
    }}>
      <label htmlFor={`${id}-destination`}>{t('当前草稿另存为（.abfstudio 完整路径）', 'Save current draft as (full .abfstudio path)')}</label>
      <input id={`${id}-destination`} value={destination} onChange={e => setDestination(e.target.value)} disabled={pending} />
      <p>{t('另存包含分卷，已有文件不会覆盖。可从导入入口重新打开。', 'Save As includes volumes and never replaces an existing file. Reopen from Import.')}</p>
      <button className="btn-secondary" disabled={blocked || pending || !isStudioDraftPath(destination)}>{t('另存当前草稿', 'Save current draft as')}</button>
    </form>}
    {error && <p role="alert">{error}</p>}
    {receipt && <p role="status"><code>{receipt}</code></p>}
  </details>;
}

