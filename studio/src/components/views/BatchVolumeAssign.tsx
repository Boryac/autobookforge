import { useEffect, useId, useMemo, useState } from 'react';
import { assignVolumeSelection } from '../../core/volumes';
import type { BookAst } from '../../types';

export function BatchVolumeAssign({ ast, selected, lang, busy, apply }: {
  ast: BookAst; selected: ReadonlySet<string>; lang: 'zh' | 'en'; busy: boolean;
  apply: (source: BookAst, selection: ReadonlySet<string>, target: string) => void;
}) {
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const id = useId();
  const [targetChoice, setTargetChoice] = useState<{ source: BookAst; selection: ReadonlySet<string>; target: string } | null>(null);
  const current = targetChoice?.source === ast && targetChoice.selection === selected ? targetChoice : null;
  useEffect(() => { setTargetChoice(null); }, [ast, selected]);
  const preview = useMemo(() => current ? assignVolumeSelection(ast, selected, current.target) : null, [ast, selected, current]);
  if (selected.size < 2 || !ast.studio_volumes?.length) return null;
  return <div style={{ marginBlock: 8 }}>
    <label htmlFor={id}>{t('将所选章节分配到', 'Assign selected chapters to')}</label>{' '}
    <select id={id} value={current ? 'volume:' + current.target : ''} disabled={busy}
      onChange={e => setTargetChoice(e.target.value.startsWith('volume:')
        ? { source: ast, selection: selected, target: e.target.value.slice(7) } : null)}>
      <option value="">{t('选择目标', 'Choose destination')}</option>
      <option value="volume:">{t('未分卷', 'Unassigned')}</option>
      {ast.studio_volumes.map((volume, index) => <option key={index} value={'volume:' + volume.id}>{volume.name}</option>)}
    </select>{' '}
    <button type="button" className="btn-secondary" disabled={busy || !current || preview?.status !== 'ready'}
      onClick={() => { if (!busy && current && preview?.status === 'ready') apply(current.source, current.selection, current.target); }}>
      {t('应用分卷', 'Apply volume assignment')}
    </button>
    {preview?.status === 'ready' && <p role="status">{t(
      `${preview.changed} 章将改变分卷；顺序和正文不变。`,
      `${preview.changed} chapters will change volume membership. Chapter order and text stay the same.`,
    )}</p>}
    {preview?.status === 'unchanged' && <p role="status">{t('所选章节已在目标分卷。', 'Selected chapters already match this destination.')}</p>}
    {preview?.status === 'invalid' && <p role="alert">{t('选择无效或归属不明确，无法应用。',
      'Assignment unavailable: check the selection and volume membership.')}</p>}
  </div>;
}
