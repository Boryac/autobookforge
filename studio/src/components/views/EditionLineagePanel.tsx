import { useEffect, useRef, useState } from 'react';
import { api } from '../../ipc';
import type { RegisteredEditionLineage } from '../../core/exportHistory';

type Props = {
  outDir: string; busy: boolean; language: string;
  matchingSnapshots?: ReadonlySet<string>;
  onShowRecord?: (snapshot: string) => void;
  editionSnapshot?: string;
  onIndexChange?: (index: ReadonlySet<string> | null) => void;
  onClearEditionSnapshot?: () => void;
};

function traceAncestry(nodes: RegisteredEditionLineage['nodes'], id: string) {
  const byId = new Map(nodes.map(node => [node.id, node]));
  if (nodes.length > 64 || byId.size !== nodes.length) return null;
  const path: RegisteredEditionLineage['nodes'] = [];
  const visited = new Set<string>();
  let node = byId.get(id);
  while (node) {
    if (visited.has(node.id)) return null;
    visited.add(node.id);
    path.push(node);
    if (node.parent === null) return node.depth === 0 ? path.reverse() : null;
    const parent = byId.get(node.parent);
    if (!parent || node.depth !== parent.depth + 1) return null;
    node = parent;
  }
  return null;
}

export function EditionLineagePanel(props: Props) {
  return <DirectoryLineage key={props.outDir} {...props} />;
}

function DirectoryLineage({ outDir, busy, language, matchingSnapshots, onShowRecord, editionSnapshot, onIndexChange, onClearEditionSnapshot }: Props) {
  const t = (zh: string, en: string) => language === 'en' ? en : zh;
  const [result, setResult] = useState<RegisteredEditionLineage | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const [selectedEdition, setSelectedEdition] = useState('');
  const mounted = useRef(false);
  const locked = useRef(false);
  const reverseHeading = useRef<HTMLParagraphElement>(null);
  useEffect(() => { if (editionSnapshot) reverseHeading.current?.focus(); }, [editionSnapshot]);
  useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  async function inspect() {
    if (locked.current || busy) return;
    locked.current = true;
    setPending(true);
    setError('');
    setResult(null);
    onIndexChange?.(null);
    setSelectedEdition('');
    try {
      const result = await api.exportEditionLineage(outDir);
      if (mounted.current) {
        setResult(result);
        onIndexChange?.(new Set(result.nodes.flatMap(node =>
          node.history_record === 'listed' && node.history_snapshot ? [node.history_snapshot] : [])));
      }
    } catch (error) {
      if (mounted.current) setError(error instanceof Error ? error.message : String(error));
    } finally {
      locked.current = false;
      if (mounted.current) setPending(false);
    }
  }

  const trace = selectedEdition && result ? traceAncestry(result.nodes, selectedEdition) : null;
  const matchingEditions = editionSnapshot && matchingSnapshots?.has(editionSnapshot)
    ? result?.nodes.filter(node => node.history_record === 'listed' && node.history_snapshot === editionSnapshot) ?? []
    : null;
  const visibleNodes = matchingEditions ?? (selectedEdition ? trace ?? [] : result?.nodes ?? []);
  const kinds = {
    first: t('初版', 'First'), new_edition: t('新版', 'New edition'),
    revised: t('修订版', 'Revised'), expanded: t('增订版', 'Expanded'),
  };
  const history = {
    listed: t('历史中有一条登记记录', 'One matching history record'),
    not_listed: t('当前历史中没有对应记录', 'No matching history record'),
    ambiguous: t('历史中有重复的对应记录', 'Duplicate matching history records'),
  };
  return <section aria-label={t('已登记版次谱系', 'Registered edition lineage')}>
    <button type="button" className="btn-secondary" disabled={pending || busy} onClick={() => void inspect()}>
      {result ? t('刷新版次谱系', 'Refresh edition lineage') : t('查看已登记版次', 'View registered editions')}
    </button>
    {pending && <p role="status">{t('正在读取登记记录…', 'Reading registration records…')}</p>}
    {error && <p role="alert">{error}</p>}
    {result && <>
      <p>{t('仅显示本地版次登记及其历史关联。未检查归档文件，也不代表已出版。', 'Shows local edition registrations and history associations only. Archives were not checked; this does not indicate publication.')}</p>
      {matchingEditions && <p ref={reverseHeading} tabIndex={-1} role="status">
        {t(`此导出记录关联 ${matchingEditions.length} 个登记版次。`, `${matchingEditions.length} registered editions match this export record.`)}{' '}
        <button type="button" className="btn-secondary" onClick={() => { setSelectedEdition(''); onClearEditionSnapshot?.(); }}>
          {t('显示全部版次', 'Show all editions')}
        </button>
      </p>}
      {result.nodes.length > 0 && <label>
        {t('版次来源', 'Edition ancestry')}{' '}
        <select value={matchingEditions ? '' : selectedEdition} onChange={event => { setSelectedEdition(event.target.value); onClearEditionSnapshot?.(); }}>
          <option value="">{t('全部版次', 'All editions')}</option>
          {result.nodes.map((node, i) => <option key={i} value={node.id}>{node.id}</option>)}
        </select>
      </label>}
      {!matchingEditions && selectedEdition && !trace && <p role="alert">{t('无法确认此版次的来源。', 'Could not verify this ancestry from the loaded records.')}</p>}
      {visibleNodes.length > 0 && <ol style={{ maxHeight: 300, overflowY: 'auto' }}>
        {visibleNodes.map(node => <li key={node.id} style={{ marginInlineStart: Math.min(node.depth, 4) * 12 }}>
          <strong>{node.id}</strong> · {kinds[node.kind]} · {node.parent ? t('上版：', 'Parent: ') + node.parent : t('根版次', 'Root edition')}
          <div>{history[node.history_record]} · {node.manifest_bound ? t('已记录配置摘要', 'Manifest digest recorded') : t('未记录配置摘要', 'No manifest digest recorded')}</div>
          {node.history_record === 'listed' && node.history_snapshot && matchingSnapshots?.has(node.history_snapshot) && onShowRecord &&
            <button type="button" className="btn-secondary" disabled={pending || busy} onClick={() => onShowRecord(node.history_snapshot!)}>
              {t('\u5b9a\u4f4d\u5bf9\u5e94\u5bfc\u51fa\u8bb0\u5f55', 'Show matching export record')} <span>({node.id})</span>
            </button>}
        </li>)}
      </ol>}
      {!result.nodes.length && <p role="status">{t('此导出目录尚未登记版次。', 'No editions have been registered in this output folder.')}</p>}
    </>}
  </section>;
}
