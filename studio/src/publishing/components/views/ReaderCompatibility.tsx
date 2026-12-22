import { useEffect, useRef, useState } from 'react';
import { useStudio } from '../../state/store';
import { api, isTauri } from '../../ipc';
import { exactCompatibilityLocation, MAX_READER_FIXTURE_BYTES, visibleStatus, type CompatibilityLocation, type CompatibilityMatrix } from '../../core/readerCompatibility';
import type { BookAst, BuildOptions } from '../../types';
import { clipSemanticEvidence } from '../../core/semanticDiff';

interface Snapshot {
  ast: BookAst; options: BuildOptions; input: string | null;
  matrix?: CompatibilityMatrix; error?: string;
}

export function ReaderCompatibility() {
  const { ast, options, lang, setView, setLayout } = useStudio();
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  const [useFixture, setUseFixture] = useState(false);
  const [text, setText] = useState('');
  const [inputNotice, setInputNotice] = useState('');
  const [reading, setReading] = useState(false);
  const [inspected, setInspected] = useState<{ report: Snapshot; location: CompatibilityLocation } | null>(null);
  const [pending, setPending] = useState<Snapshot | null>(null);
  const [result, setResult] = useState<Snapshot | null>(null);
  const sequence = useRef(0);
  const inputSequence = useRef(0);
  useEffect(() => () => { sequence.current++; inputSequence.current++; }, []);
  const input = useFixture ? text : null;
  const same = (snapshot: Snapshot | null) => snapshot?.ast === ast && snapshot?.options === options && snapshot?.input === input;
  const report = same(result) ? result : null;
  const loading = same(pending);
  const desktop = isTauri();
  const workflow = { unspecified: t('未指定工作流', 'Workflow unspecified'), native_epub: t('原生 EPUB', 'Native EPUB'), converted_epub: t('转换 EPUB', 'Converted EPUB') };
  const methods = {
    reported_hardware: t('用户报告：硬件', 'Reported hardware'),
    reported_emulator: t('用户报告：模拟器', 'Reported emulator'),
    reported_reader_app: t('用户报告：阅读器应用', 'Reported reader app'),
  };
  const labels = {
    pass: t('样张通过', 'Fixture pass'), warn: t('有风险', 'Warning'),
    fail: t('样张失败', 'Fixture fail'), unknown: t('未验证', 'Unverified'),
  };

  function retireFixtureEvidence() {
    ++sequence.current;
    setPending(null);
    setResult(null);
    setInspected(null);
  }

  async function readLocal(file: File | undefined) {
    if (!file) return;
    const id = ++inputSequence.current;
    retireFixtureEvidence();
    setText('');
    setInputNotice('');
    setReading(false);
    if (file.size > MAX_READER_FIXTURE_BYTES) {
      setInputNotice(t('文件超过 512 KiB。', 'The file exceeds 512 KiB.'));
      return;
    }
    setReading(true);
    try {
      const bytes = await file.arrayBuffer();
      if (id !== inputSequence.current) return;
      if (bytes.byteLength > MAX_READER_FIXTURE_BYTES) {
        setInputNotice(t('文件超过 512 KiB。', 'The file exceeds 512 KiB.'));
        return;
      }
      try {
        setText(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
      } catch {
        setInputNotice(t('所选文件不是有效的 UTF-8。', 'The selected file is not valid UTF-8.'));
      }
    } catch {
      if (id === inputSequence.current) setInputNotice(t('无法读取所选文件。', 'Could not read the selected file.'));
    } finally {
      if (id === inputSequence.current) setReading(false);
    }
  }

  async function analyze() {
    if (!ast || loading || reading || !desktop || (useFixture && !input?.trim())) return;
    if (input && (input.length > MAX_READER_FIXTURE_BYTES || new TextEncoder().encode(input).length > MAX_READER_FIXTURE_BYTES)) {
      setInputNotice(t('样张 JSON 超过 512 KiB。', 'Fixture JSON exceeds 512 KiB.'));
      return;
    }
    setInputNotice('');
    const id = ++sequence.current;
    const snapshot = { ast, options, input };
    setPending(snapshot);
    setResult(null);
    setInspected(null);
    try {
      const matrix = await api.readerCompatibility(ast, options, input);
      if (id === sequence.current) setResult({ ...snapshot, matrix });
    } catch (error) {
      if (id === sequence.current) setResult({ ...snapshot, error: error instanceof Error ? error.message : String(error) });
    } finally {
      if (id === sequence.current) setPending(null);
    }
  }

  const matrix = report?.matrix;
  const totals = { pass: 0, warn: 0, fail: 0, unknown: 0 };
  matrix?.rows.forEach(row => matrix.readers.forEach((_, index) => { totals[visibleStatus(row.cells[index])]++; }));
  return <section className="glass-card" aria-label={t('阅读器兼容矩阵', 'Reader compatibility matrix')} style={{ padding: 14, marginTop: 16 }}>
    <h2 style={{ fontSize: 15, marginTop: 0 }}>{t('阅读器兼容矩阵', 'Reader compatibility matrix')}</h2>
    <p>{t('按当前书稿和模板筛查。样张为提交者报告；静态估计和未知均未通过实机核验。本工具不会操作阅读器，也不替本书签发认证。', 'Screening uses the current manuscript and template. Fixture observations come from the submitter. Estimates and unknowns are not device-verified. This tool does not run a reader or certify this book.')}</p>
    {!desktop && <p>{t('桌面版才能运行本地兼容检查。', 'Local analysis is available in desktop Studio.')}</p>}
    {desktop && ast && <>
      <label>
        <input type="checkbox" checked={useFixture} onChange={e => {
          ++inputSequence.current;
          retireFixtureEvidence();
          setReading(false);
          setInputNotice('');
          setUseFixture(e.target.checked);
        }} />
        {t('使用本地样张报告', 'Use a local fixture report')}
      </label>
      {useFixture && <div style={{ marginBlock: 8 }}>
        <label>{t('选择 JSON 文件', 'Choose a JSON file')} <input type="file" accept=".json,application/json" onChange={e => void readLocal(e.currentTarget.files?.[0])} /></label>
        <label style={{ display: 'block', marginTop: 6 }}>{t('样张 JSON', 'Fixture JSON')}
          <textarea className="field-input" rows={6} style={{ height: 'auto' }} maxLength={MAX_READER_FIXTURE_BYTES} value={text} onChange={e => {
            inputSequence.current++;
            retireFixtureEvidence();
            setReading(false);
            setText(e.target.value);
            setInputNotice('');
          }} spellCheck={false} />
        </label>
        <small>{t('本机读取，不上传；targets 填具体版本、平台和工作流，observations 填对应样张记录。', 'Read locally, not uploaded. Use exact version, platform, and workflow in targets and matching fixture records in observations.')}</small>
      </div>}
      {reading && <p role="status">{t('正在读取所选样张。', 'Reading selected fixture.')}</p>}
      <button className="btn-secondary" style={{ marginLeft: 8 }} disabled={loading || reading || (useFixture && !input?.trim())} onClick={() => void analyze()}>
        {loading ? t('正在分析…', 'Analyzing…') : t('分析兼容性', 'Analyze compatibility')}
      </button>
    </>}
    {inputNotice && <p role="alert">{inputNotice}</p>}
    {report?.error && <p role="alert">{report.error}</p>}
    {matrix && <>
      <p role="status">{t(`样张通过 ${totals.pass} · 风险 ${totals.warn} · 样张失败 ${totals.fail} · 未验证 ${totals.unknown}`, `Fixture pass ${totals.pass} · warnings ${totals.warn} · fixture fail ${totals.fail} · unverified ${totals.unknown}`)}</p>
      <div style={{ maxWidth: '100%', overflow: 'auto' }} tabIndex={0} role="region" aria-label={t('兼容性矩阵数据', 'Compatibility matrix data')}>
        <table style={{ borderCollapse: 'separate', borderSpacing: 8, width: '100%' }}>
          <thead><tr><th scope="col" style={{ textAlign: 'left', minWidth: 150 }}>{t('特性与位置', 'Feature and locations')}</th>
            {matrix.readers.map((reader, index) => <th scope="col" key={index} style={{ textAlign: 'left', minWidth: 148 }}>
              {lang === 'en' ? reader.name_en : reader.name_zh}
              <div><small>{reader.target?.version || t('版本未指定', 'Version unspecified')}</small></div>
              <div><small>{reader.target?.platform || t('平台未指定', 'Platform unspecified')}</small></div>
              <div><small>{workflow[reader.target?.workflow ?? 'unspecified']}</small></div>
            </th>)}</tr></thead>
          <tbody>
          {matrix.rows.map(row => <tr key={row.feature}>
            <th scope="row" style={{ textAlign: 'left', verticalAlign: 'top' }}>{lang === 'en' ? row.label_en : row.label_zh}
              {!!row.locations?.length && <details>
                <summary>{t(`${row.occurrences} 处原文`, `${row.occurrences} source locations`)}</summary>
                <ul style={{ paddingInlineStart: 14 }}>
                  {row.locations.map((location, ordinal) => {
                    const anchored = exactCompatibilityLocation(ast, location);
                    const open = inspected?.report === report && inspected?.location === location;
                    return <li key={ordinal} style={{ fontWeight: 400 }}>
                      {anchored && report ? <>
                        <button className="btn-secondary" onClick={event => {
                          setLayout({ chapterIdx: anchored.chapterIndex });
                          setView('layout', event.currentTarget);
                        }}>{t('打开章节', 'Open chapter')} · {location.chapter_title}</button>{' '}
                        <button type="button" className="btn-secondary" aria-expanded={open}
                          onClick={() => setInspected(open ? null : { report, location })}>
                          {open ? t('收起原文', 'Hide source block') : t('核对原文块', 'Review source block')}
                        </button>
                        {open && <div role="group" aria-label={t('已核对的原文摘录', 'Verified source excerpt')}>
                          <p>{clipSemanticEvidence(location.section_title, 120)}</p>
                          <p style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{clipSemanticEvidence(anchored.block.text)}</p>
                        </div>}
                      </> : <small>{t('原文位置无法核实', 'Location could not be verified')}</small>}
                      <small> {t('内容块', 'Block')} {location.block_index + 1}</small>
                    </li>;
                  })}
                </ul>
              </details>}
            </th>
            {matrix.readers.map((_, index) => {
              const cell = row.cells[index];
              const status = visibleStatus(cell);
              const evidence = cell?.evidence;
              return <td key={index} data-status={status} style={{ verticalAlign: 'top', border: '1px solid var(--border)', padding: 8 }}>
                <strong>{labels[status]}</strong>
                <div><small>{evidence?.kind === 'reported_fixture' ? methods[evidence.method] : evidence?.kind === 'static_estimate' ? t('静态估计', 'Static estimate') : t('没有匹配证据', 'No matching evidence')}</small></div>
                {evidence?.kind === 'reported_fixture' && <div style={{ overflowWrap: 'anywhere' }}><small>{evidence.fixture_id} · {evidence.observation_id}</small></div>}
                {cell?.note && <details><summary>{t('说明', 'Note')}</summary><p>{cell.note}</p></details>}
              </td>;
            })}
          </tr>)}
          </tbody>
        </table>
      </div>
    </>}
  </section>;
}
