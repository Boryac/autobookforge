import { useEffect, useRef, useState } from 'react';
import { api } from '../../ipc';
import type { BookAst } from '../../types';
import type { StarterCategory, StarterForm, StarterPreview, StarterReceipt } from '../../core/workspaceStarter';

const categories: [StarterCategory, string, string][] = [
  ['novel', '小说', 'Novel'], ['textbook', '教材', 'Textbook'], ['academic', '学术', 'Academic'],
  ['children', '童书', 'Children’s book'], ['poetry', '诗集', 'Poetry'], ['script', '剧本', 'Script'],
];

type Props = { path: string; busy: boolean; language: string; activeDraft: BookAst | null; dirtyDraft: boolean; loadDraft: (draft: BookAst) => void };
type DraftConsent = { draft: BookAst | null; dirty: boolean };

export function WorkspaceStarter(props: Props) {
  return <StarterFormView key={props.path} {...props} />;
}

function StarterFormView({ path, busy, language, activeDraft, dirtyDraft, loadDraft }: Props) {
  const t = (zh: string, en: string) => language === 'en' ? en : zh;
  const [form, setForm] = useState<StarterForm>({ category: 'novel', title: '', slug: '' });
  const [preview, setPreview] = useState<{ plan: StarterPreview; requested: StarterForm } | null>(null);
  const [receipt, setReceipt] = useState<StarterReceipt | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const [opened, setOpened] = useState(false);
  const [consent, setConsent] = useState<DraftConsent | null>(null);
  const openGrant = useRef<number | null>(null);
  const draftScope = useRef({ draft: activeDraft, dirty: dirtyDraft, busy });
  draftScope.current = { draft: activeDraft, dirty: dirtyDraft, busy };

  const active = useRef<number | null>(null);
  const epoch = useRef(0);
  const locked = useRef(false);
  const mounted = useRef(false);
  const cancelNative = (id: number) => { void api.workspaceStarterCancel(id).catch(() => {}); };
  const cancelOpen = (id: number) => { void api.workspaceStarterCancelOpen(id).catch(() => {}); };


  useEffect(() => {
    mounted.current = true;
    return () => {
      epoch.current++;
      mounted.current = false;
      if (active.current !== null) cancelNative(active.current);
      active.current = null;
      if (openGrant.current !== null) cancelOpen(openGrant.current);
      openGrant.current = null;

    };
  }, []);

  function clearPreview() {
    epoch.current++;
    if (active.current !== null) cancelNative(active.current);
    active.current = null;
    setPreview(null);
  }

  function clearOpening() {
    if (openGrant.current !== null) cancelOpen(openGrant.current);
    openGrant.current = null;
    setConsent(null);
    setOpened(false);
  }

  function update(patch: Partial<StarterForm>) {
    clearPreview();
    clearOpening();
    setForm({ ...form, ...patch });
    setError('');
    setReceipt(null);
  }

  async function review() {
    if (locked.current || busy || !form.title.trim() || !form.slug) return;
    clearPreview();
    const generation = epoch.current;
    locked.current = true;
    setPending(true);
    setError('');
    setReceipt(null);
    clearOpening();
    try {
      const requested = {
        ...form, title: form.title.trim(), author: form.author?.trim() || undefined, language: form.language?.trim() || undefined,
      };
      const plan = await api.workspaceStarterPreview(path, requested);
      if (!mounted.current || epoch.current !== generation || plan.folder !== form.slug || plan.category !== form.category || plan.title !== requested.title) {
        cancelNative(plan.confirmation_id);
        if (mounted.current && epoch.current === generation) {
          setError(t('检查到的项目与当前表单不符，请重试。', 'The reviewed project did not match this form. Try again.'));
        }
        return;
      }
      active.current = plan.confirmation_id;
      setPreview({ plan, requested });
    } catch (error) {
      if (mounted.current && epoch.current === generation) setError(error instanceof Error ? error.message : String(error));
    } finally {
      locked.current = false;
      if (mounted.current) setPending(false);
    }
  }

  async function create() {
    if (!preview || active.current !== preview.plan.confirmation_id || locked.current || busy) return;
    const confirmation = preview.plan.confirmation_id;
    active.current = null;
    locked.current = true;
    setError('');
    setPending(true);
    setPreview(null);
    try {
      const created = await api.workspaceStarterCreate(path, confirmation);
      if (!mounted.current) {
        cancelOpen(created.open_confirmation_id);
        return;
      }
      openGrant.current = created.open_confirmation_id;
      setReceipt(created);
    } catch (error) {
      if (mounted.current) setError(error instanceof Error ? error.message : String(error));
    } finally {
      locked.current = false;
      if (mounted.current) setPending(false);
    }
  }

  async function openCreated() {
    if (!consent || !receipt || locked.current || busy || openGrant.current !== receipt.open_confirmation_id) return;
    const selected = consent;
    if (draftScope.current.draft !== selected.draft || draftScope.current.dirty !== selected.dirty) {
      setConsent(null);
      setError(t('当前草稿已变化，请重新确认。', 'The active draft changed. Review your confirmation again.'));
      return;
    }
    const id = receipt.open_confirmation_id;
    openGrant.current = null;
    setConsent(null);
    locked.current = true;
    setPending(true);
    setError('');
    try {
      const draft = await api.workspaceStarterOpen(path, id);
      if (!mounted.current) return;
      if (draftScope.current.draft !== selected.draft || draftScope.current.dirty !== selected.dirty || draftScope.current.busy) {
        throw new Error(t('当前草稿已变化，未打开新项目。', 'The active draft changed. The new project was not opened.'));
      }
      loadDraft(draft);
      setOpened(true);
    } catch (error) {
      if (mounted.current) setError(error instanceof Error ? error.message : String(error));
    } finally {
      locked.current = false;
      if (mounted.current) setPending(false);
    }
  }

  return <details aria-label={t('新建品类项目', 'New category project')}>
    <summary>{t('新建品类项目', 'New category project')}</summary>
    <p>{t('只在已加载目录中创建新文件夹，不自动加入书架，也不打开或替换当前草稿。创建时请勿用其他程序编辑该目录。', 'Create one new folder in the loaded workspace. The project is not added to the shelf or opened, and your active draft is not replaced. Do not edit the workspace simultaneously in another program.')}</p>
    <form onSubmit={event => { event.preventDefault(); void review(); }}>
      <label>{t('品类', 'Category')} <select value={form.category} disabled={pending || busy} onChange={event => update({ category: event.target.value as StarterCategory })}>
        {categories.map(([id, zh, en]) => <option key={id} value={id}>{t(zh, en)}</option>)}
      </select></label>{' '}
      <label>{t('书名', 'Book title')} <input value={form.title} maxLength={256} disabled={pending || busy} onChange={event => update({ title: event.target.value })} /></label>{' '}
      <label>{t('新文件夹名', 'New folder name')} <input value={form.slug} maxLength={48} disabled={pending || busy} pattern="[a-z0-9]+(?:-[a-z0-9]+)*" onChange={event => update({ slug: event.target.value })} /></label>{' '}
      <label>{t('作者（可选）', 'Author (optional)')} <input value={form.author ?? ''} maxLength={128} disabled={pending || busy} onChange={event => update({ author: event.target.value })} /></label>{' '}
      <label>{t('语言（可选）', 'Language (optional)')} <input value={form.language ?? ''} placeholder="zh-CN" maxLength={35} disabled={pending || busy} onChange={event => update({ language: event.target.value })} /></label>{' '}
      <button type="submit" className="btn-secondary" disabled={pending || busy || !form.slug || !form.title.trim()}>{t('检查新项目…', 'Review new project…')}</button>
    </form>
    {preview && <section aria-label={t('确认新项目', 'Confirm new project')}>
      <dl>
        <dt>{t('书名', 'Book title')}</dt><dd>{preview.plan.title}</dd>
        <dt>{t('品类', 'Category')}</dt><dd>{categories.find(([id]) => id === preview.plan.category)?.[language === 'en' ? 2 : 1]}</dd>
        <dt>{t('作者', 'Author')}</dt><dd>{preview.requested.author ?? t('未填写', 'Not provided')}</dd>
        <dt>{t('语言标签', 'Language tag')}</dt><dd>{preview.requested.language ?? t('未填写', 'Not provided')}</dd>
        <dt>{t('新文件夹', 'New folder')}</dt><dd><code>{preview.plan.folder}</code></dd>
        <dt>{t('所用模板', 'Selected template')}</dt><dd><code>{preview.plan.template}</code></dd>
      </dl>
      <ul aria-label={t('预计创建的结构', 'Planned project structure')}>
        <li><code>Bookfile.toml</code></li>
        <li><code>manuscript/</code> — {t('两个 Markdown 起始章节', 'Two starter Markdown chapters')}</li>
        <li><code>assets/</code> — {t('空素材目录', 'Empty assets folder')}</li>
      </ul>
      <p>{t('不会覆盖已有文件。', 'Existing files will not be overwritten.')}</p>
      <button type="button" className="btn-secondary" onClick={clearPreview}>{t('取消新建', 'Cancel creation')}</button>{' '}
      <button type="button" className="btn-vermilion" disabled={pending || busy} onClick={() => void create()}>{t('确认创建项目', 'Confirm project creation')}</button>
    </section>}
    {pending && <p role="status">{t('处理中…', 'Working…')}</p>}
    {error && <p role="alert">{error}</p>}
    {receipt && <p role="status">{t('已创建，尚未加入书架：', 'Created, not added to the shelf: ')} <code>{receipt.bookfile}</code> · {receipt.chapters.join(' · ')}</p>}
    {receipt && openGrant.current === receipt.open_confirmation_id && !consent && <button type="button" className="btn-secondary"
      disabled={pending || busy} onClick={() => { setError(''); setConsent({ draft: activeDraft, dirty: dirtyDraft }); }}>
      {t('打开为 Studio 草稿…', 'Open as Studio draft…')}
    </button>}
    {consent && <section aria-label={t('确认打开起始稿', 'Confirm opening the starter')}>
      <p>{consent.dirty
        ? t('将替换当前未保存的 Studio 草稿，不写入已有文件。', 'This replaces the current unsaved Studio draft. No existing files are written.')
        : t('按原始起始文件打开，只读，不套用出版预设。', 'Open the original starter files read-only, without applying publishing settings.')}</p>
      <button type="button" className="btn-secondary" onClick={() => setConsent(null)}>{t('取消打开', 'Cancel opening')}</button>{' '}
      <button type="button" className="btn-vermilion" disabled={pending || busy} onClick={() => void openCreated()}>{t('确认打开起始稿', 'Confirm starter open')}</button>
    </section>}
    {opened && <p role="status">{t('已打开起始草稿，磁盘文件未修改。', 'Starter draft opened. Disk files were not changed.')}</p>}

  </details>;
}
