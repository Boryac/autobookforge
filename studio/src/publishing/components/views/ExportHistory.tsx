import { useEffect, useRef, useState } from 'react';
import { useStudio } from '../../state/store';
import { api, isTauri } from '../../ipc';
import { EditionLineagePanel } from './EditionLineagePanel';
import { archivedEpubFindings, recoveryReceiptMatches, reviewMatchesHistory } from '../../core/exportHistory';
import type { ExportHistoryEntry, RecoveryPreview, RecoveryResult, RetainedEpubAudit } from '../../core/exportHistory';

type HistoryProps = { outDir: string; busy: boolean };

export function ExportHistory(props: HistoryProps) {
  // Requests and approvals belong to one exact directory. Switching directories drops
  // the old selection immediately, even when its read or copy is still finishing.
  return <DirectoryExportHistory key={props.outDir} {...props} />;
}

function DirectoryExportHistory({ outDir, busy }: HistoryProps) {
  const { lang } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [entries, setEntries] = useState<ExportHistoryEntry[] | null>(null);
  const [chosen, setChosen] = useState<{ title: string; preview: RecoveryPreview } | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const [receipt, setReceipt] = useState<{ result: RecoveryResult; preview: RecoveryPreview } | null>(null);
  const [audit, setAudit] = useState<RetainedEpubAudit | null>(null);
  const findings = audit ? archivedEpubFindings(audit) : [];
  const desktop = isTauri();
  const [historyRevision, setHistoryRevision] = useState(0);
  const [indexedSnapshots, setIndexedSnapshots] = useState<ReadonlySet<string> | null>(null);
  const [editionSnapshot, setEditionSnapshot] = useState<string>();
  function replaceEditionIndex(index: ReadonlySet<string> | null) {
    setIndexedSnapshots(index);
    setEditionSnapshot(undefined);
  }
  const rowElements = useRef(new Map<number, HTMLLIElement>());
  const counts = new Map<string, number>();
  for (const row of entries ?? []) counts.set(row.snapshot, (counts.get(row.snapshot) ?? 0) + 1);
  const matchingSnapshots = new Set([...counts].filter(([, count]) => count === 1).map(([snapshot]) => snapshot));

  function showRecord(snapshot: string) {
    if (busy || lock.current || !matchingSnapshots.has(snapshot) || !entries) return;
    rowElements.current.get(entries.findIndex(row => row.snapshot === snapshot))?.focus();
  }
  const lock = useRef(false);
  const mounted = useRef(false);
  const activeId = useRef<number | null>(null);
  const cancel = (id: number) => { void api.cancelExportRecovery(id).catch(() => {}); };

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (activeId.current !== null) cancel(activeId.current);
      activeId.current = null;
    };
  }, []);

  function discard() {
    setChosen(null);
    setAudit(null);
    if (activeId.current !== null) cancel(activeId.current);
    activeId.current = null;
  }


  async function load() {
    if (lock.current || busy || !desktop) return;
    lock.current = true;
    setError('');
    setReceipt(null);
    replaceEditionIndex(null);
    discard();
    setPending(true);
    try {
      const current = await api.exportHistory(outDir);
      if (mounted.current) {
        setEntries(current);
        setHistoryRevision(revision => revision + 1);
      }
    } catch (error) {
      setEntries(null);
      setError(error instanceof Error ? error.message : String(error));
    } finally {
      lock.current = false;
      setPending(false);
    }
  }

  async function inspect(row: ExportHistoryEntry) {
    if (lock.current || busy || !desktop || !matchingSnapshots.has(row.snapshot)) return;
    lock.current = true;
    discard();
    setError('');
    setReceipt(null);
    setPending(true);
    try {
      const preview = await api.previewExportRecovery(outDir, row.snapshot);
      if (!mounted.current) {
        cancel(preview.review_id);
        return;
      }
      if (!reviewMatchesHistory(preview, row)) {
        cancel(preview.review_id);
        throw new Error(t('无法确认此快照，请刷新后再试。', 'Could not verify this snapshot. Refresh and try again.'));
      }
      activeId.current = preview.review_id;
      setChosen({ title: row.title, preview });
    } catch (error) {
      if (mounted.current) setError(error instanceof Error ? error.message : String(error));
    } finally {
      lock.current = false;
      if (mounted.current) setPending(false);
    }
  }

  async function auditEpub() {
    if (!chosen?.preview.can_audit_epub || lock.current || busy || !desktop || activeId.current !== chosen.preview.review_id) return;
    const id = chosen.preview.review_id;
    lock.current = true;
    setPending(true);
    setAudit(null);
    setError('');
    try {
      const result = await api.auditRecoveryEpub(id);
      if (mounted.current && activeId.current === id) setAudit(result);
    } catch (error) {
      if (mounted.current && activeId.current === id) setError(error instanceof Error ? error.message : String(error));
    } finally {
      lock.current = false;
      if (mounted.current) setPending(false);
    }
  }

  async function recover() {
    if (!chosen || lock.current || busy || !desktop || activeId.current !== chosen.preview.review_id) return;
    lock.current = true;
    const preview = chosen.preview;
    activeId.current = null;
    setChosen(null);
    setAudit(null);
    setPending(true);
    setError('');
    setReceipt(null);
    try {
      const completed = await api.recoverExportCopy(outDir, preview.snapshot, preview.review_id, preview.snapshot_blake3);
      if (!mounted.current) return;
      if (recoveryReceiptMatches(preview, completed)) setReceipt({ result: completed, preview });
      else setError(t('复制回执与确认的快照不一致。副本可能已创建；请先检查目标文件夹，不要直接重试。',
        'The copy receipt did not match the reviewed snapshot. The copy may already exist; check the destination before trying again.'));
    } catch (error) {
      if (mounted.current) setError(error instanceof Error ? error.message : String(error));
    } finally {
      lock.current = false;
      if (mounted.current) setPending(false);
    }
  }

  return (
    <section className="glass-card" style={{ marginTop: 16, padding: 14 }} aria-labelledby="export-history-title">
      <h2 id="export-history-title" style={{ marginTop: 0, fontSize: 14 }}>{t('导出历史', 'Export history')}</h2>
      {desktop ? (
        <button className="btn-secondary" disabled={pending || busy} onClick={() => void load()}>{entries === null ? t('查看历史', 'Load history') : t('刷新历史', 'Refresh history')}</button>
      ) : <p>{t('本地导出历史仅在桌面版可用。', 'Local export history is available in desktop Studio.')}</p>}
      {pending && <p role="status">{t('处理中…', 'Working…')}</p>}
      {error && <p role="alert">{error}</p>}
      {desktop && entries !== null && <EditionLineagePanel key={historyRevision} outDir={outDir} busy={pending || busy} language={lang}
        matchingSnapshots={matchingSnapshots} onShowRecord={showRecord}
        editionSnapshot={editionSnapshot} onIndexChange={replaceEditionIndex} onClearEditionSnapshot={() => setEditionSnapshot(undefined)} />}
      {entries?.length === 0 && <p>{t('当前输出目录没有导出记录。', 'There are no export records in the current output folder.')}</p>}
      {!!entries?.length && <ol style={{ maxHeight: 320, overflowY: 'auto', paddingInlineStart: 22 }}>
        {entries.map((row, i) => (
          <li key={`${row.snapshot}-${i}`} tabIndex={-1} ref={element => {
            if (element) rowElements.current.set(i, element);
            else rowElements.current.delete(i);
          }} style={{ paddingBlock: 8 }}>
            <strong>{row.title}</strong>
            <div>{new Date(row.timestamp * 1000).toLocaleString(lang === 'en' ? 'en' : 'zh-CN')} · {row.formats.join(' / ').toUpperCase() || '—'} · {t(`${row.chapters} 章`, `${row.chapters} chapters`)} · {row.snapshot.slice(0, 10)}</div>
            {row.files.length > 0 && <div style={{ overflowWrap: 'anywhere' }}>{row.files.join(' · ')}</div>}
            {matchingSnapshots.has(row.snapshot) && indexedSnapshots?.has(row.snapshot) && <button type="button" className="btn-secondary"
              disabled={pending || busy} onClick={() => setEditionSnapshot(row.snapshot)}>
              {t('查找登记版次', 'Find registered editions')}
            </button>}
            <button className="btn-secondary" disabled={pending || busy || !row.files.length || !matchingSnapshots.has(row.snapshot)} onClick={() => void inspect(row)}>{t('检查恢复副本…', 'Inspect recovery…')}</button>
          </li>
        ))}
      </ol>}
      {chosen && <section role="group" aria-label={t('确认恢复副本', 'Confirm copy recovery')} style={{ border: '1px solid currentColor', borderRadius: 8, padding: 10 }}>
        <p>{t(`从《${chosen.title}》复制已核对的 ${chosen.preview.artifacts.length} 个文件。现有导出不会被替换。`, `Copy ${chosen.preview.artifacts.length} checked files from “${chosen.title}”. Current exports are not replaced.`)}</p>
        <p>{t('将在导出目录旁新建：', 'New folder next to the export directory: ')} <code>{chosen.preview.folder_name}</code></p>
        <p>{t('请勿同时编辑这些本地目录。这个核对不证明历史来源，也不代表出版批准。', 'Do not edit these local folders during recovery. This check does not establish historical origin or approve publication.')}</p>
        <ul>{chosen.preview.artifacts.map(artifact => <li key={artifact.file}>
          <code>{artifact.file}</code> · {artifact.archived.bytes} B · {
            artifact.current_status === 'identical' ? t('与当前文件相同', 'Same as current')
              : artifact.current_status === 'different' ? t('与当前文件不同', 'Differs from current')
                : t('当前文件不存在', 'No current file')
          }
        </li>)}</ul>
        {chosen.preview.can_audit_epub && <button type="button" className="btn-secondary" disabled={pending || busy} onClick={() => void auditEpub()}>
          {t('检查存档 EPUB 的无障碍结构', 'Check retained EPUB accessibility')}
        </button>}
        {audit && <div role="status">
          <p>{t('仅自动检查存档 EPUB 的结构。阅读顺序、颜色对比和辅助技术仍需人工验收；不是合规认证。', 'Automated checks of this retained EPUB only. Reading order, contrast and assistive technology still need human review. This is not certification.')}</p>
          <ul>
            <li>{t('正文文档', 'Spine documents')}: {audit.spine_documents}</li>
            <li>{t('待复核项', 'Observations')}: {audit.findings_total}</li>
            <li>{t('无效链接目标', 'Broken navigation targets')}: {audit.broken_targets}</li>
            <li>{t('图片替代文字待复核', 'Images with missing or reviewable empty alt text')}: {audit.image_alt_missing + audit.image_alt_empty_needs_review}</li>
            <li>{t('标题层级跳跃', 'Heading level jumps')}: {audit.heading_level_jump_advisories}</li>
          </ul>
        </div>}
        {findings.length > 0 && <details>
          <summary>{t('查看归档待复核项', 'Review archived findings')}</summary>
          <p>{t('序号只对应此归档 EPUB 内的位置，不对应可编辑书稿。', 'Positions refer only to this retained EPUB, not the editable manuscript.')}</p>
          {audit && findings.length < audit.findings_total && <p>
            {t(`显示 ${audit.findings_total} 项中的前 ${findings.length} 项。`, `Showing ${findings.length} of ${audit.findings_total} observations.`)}
          </p>}
          <ol>{findings.map(({ labels, documentNumber, itemNumber }, index) => <li key={index}>
            {t(labels[0], labels[1])}
            {documentNumber !== null && ' · ' + t(`归档正文文档 ${documentNumber}`, `Archived spine document ${documentNumber}`)}
            {itemNumber !== null && ' · ' + t(`第 ${itemNumber} 个同类项目`, `Item ${itemNumber} of this kind`)}
          </li>)}</ol>
        </details>}
        <button className="btn-secondary" onClick={discard}>{t('取消', 'Cancel')}</button>{' '}
        <button className="btn-vermilion" disabled={pending || busy} onClick={() => void recover()}>{t('确认复制', 'Confirm copy')}</button>
      </section>}
      {receipt && <div style={{ overflowWrap: 'anywhere' }}>
        <p role="status">{t('已复制到：', 'Copied to: ')} <code>{receipt.result.folder}</code> ({receipt.result.files.length})</p>
        <details>
          <summary>{t('复制前已核对的存档摘要', 'Archive digest checked before copying')}</summary>
          <p>{t('快照', 'Snapshot')}: <code>{receipt.preview.snapshot}</code> / <code>{receipt.preview.snapshot_blake3}</code></p>
          <p>{t('以下是存档哈希，不是对新副本的独立校验。', 'These archive hashes do not independently verify the new copy.')}</p>
          <ul>{receipt.preview.artifacts.map(artifact => <li key={artifact.file}>
            <code>{artifact.file}</code> · {artifact.archived.bytes} B · <code>{artifact.archived.blake3}</code>
          </li>)}</ul>
        </details>
      </div>}
    </section>
  );
}
