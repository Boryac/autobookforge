import { useId, useState } from 'react';
import {
  fixtureReviewGroups, independentRecord, parseQualityBundle, sameReviewSubject, withSelectedFixtureGroups,
  type ManualCriterion, type QualityCriterionResult, type QualityDossier, type QualityReviewInput,
} from '../../core/qualityDossier';

interface Props {
  evaluate: (input: QualityReviewInput) => Promise<QualityDossier>;
  locale?: 'zh' | 'en';
  initialInput?: QualityReviewInput;
}

const COPY = {
  zh: {
    title: '内部质量证据', scope: '仅评估内部送审准备情况。不颁发认证、徽章或合规结论，也不提交或保存数据。',
    format: '本地证据 JSON', help: '粘贴当前候选项和样张版本的原始证据。此面板不保存文本，也不修改证据记录。',
    load: '加载证据', loaded: '已加载证据', invalid: '证据 JSON 不完整或格式不正确。请核对候选项、版本和记录字段。',
    candidate: '候选项', fixture: '样张版本', submitter: '提交人', targets: '目标版本',
    none: '未提供', reviews: '选择人工样张记录', records: '同一项目的同组记录会一起送检，不能只选择有利结果。',
    noManual: '本证据包没有符合当前版本的人工记录。仍可检查缺项。',
    unrelated: '已排除的其他候选项或版本记录：',
    notIndependent: '缺少署名、记录编号或观察说明，或者审阅者与提交人为同一人。',
    duplicate: '有多条同项记录；会一并送检以保留分歧。',
    evaluate: '评估内部送审准备', checking: '正在评估…', unsupported: '本地评估结果格式或版本不符。',
    unavailable: '本地评估器不可用。未生成结果。',
    details: '证据明细', noResults: '评估器未返回检查项。',
    record: '记录', origin: '来源', byte: 'UTF-8 字节',
    readiness: {
      ready_for_internal_review: '可进入内部评审',
      pending_evidence: '证据待补或待复核',
      needs_remediation: '有未通过项',
    },
    statuses: { pass: '证据已满足', missing: '缺少证据', needs_review: '待复核', failed: '未通过' },
    outcomes: { pass: '通过', warn: '待复核', fail: '未通过', unknown: '未测' },
    criteria: {
      reading_order: '阅读顺序', image_alternatives: '图像替代说明', template_layout: '模板排版',
      skill_safety_and_output: '技能边界与输出', asset_provenance_and_display: '素材来源与显示',
    },
  },
  en: {
    title: 'Internal quality evidence', scope: 'Internal review readiness only. No certification, badge, or compliance finding is issued. Nothing is submitted or saved.',
    format: 'Local evidence JSON', help: 'Paste original evidence for this candidate and sample revision. This panel does not save text or modify records.',
    load: 'Load evidence', loaded: 'Evidence loaded', invalid: 'Evidence JSON is incomplete or invalid. Check candidate, revisions and record fields.',
    candidate: 'Candidate', fixture: 'Sample revision', submitter: 'Submitter', targets: 'Reader targets',
    none: 'Not provided', reviews: 'Select named manual fixture records', records: 'Records for the same criterion are evaluated together so conflicting observations cannot be omitted.',
    noManual: 'This bundle has no manual records for these revisions. You can still check for evidence gaps.',
    unrelated: 'Excluded records for other candidates or revisions:',
    notIndependent: 'Missing reviewer, record ID or observations, or the named reviewer is the submitter.',
    duplicate: 'Multiple observations are included together to retain disagreements.',
    evaluate: 'Evaluate internal review readiness', checking: 'Evaluating…', unsupported: 'The evaluator returned an unexpected schema or subject.',
    unavailable: 'The local evaluator is unavailable. No result was produced.',
    details: 'Evidence results', noResults: 'The evaluator returned no criteria.',
    record: 'Record', origin: 'Source', byte: 'UTF-8 bytes',
    readiness: {
      ready_for_internal_review: 'Ready for internal review',
      pending_evidence: 'Evidence missing or requires review',
      needs_remediation: 'Remediation needed',
    },
    statuses: { pass: 'Evidence met', missing: 'Missing evidence', needs_review: 'Needs review', failed: 'Failed' },
    outcomes: { pass: 'Pass', warn: 'Needs review', fail: 'Fail', unknown: 'Not run' },
    criteria: {
      reading_order: 'Reading order', image_alternatives: 'Image alternatives', template_layout: 'Template layout',
      skill_safety_and_output: 'Skill boundaries and output', asset_provenance_and_display: 'Asset provenance and display',
    },
  },
};

const stack = { display: 'grid', gap: 10, minWidth: 0 };
const small = { fontSize: 12, overflowWrap: 'anywhere' as const };
const card = { ...stack, padding: 12 };
const rank = { failed: 0, missing: 1, needs_review: 2, pass: 3 };

export function QualityDossierPanel({ evaluate, locale = 'zh', initialInput }: Props) {
  const t = COPY[locale];
  const id = useId();
  const [raw, setRaw] = useState(() => initialInput ? JSON.stringify(initialInput, null, 2) : '');
  const [input, setInput] = useState<QualityReviewInput | null>(initialInput ?? null);
  const [selected, setSelected] = useState<ReadonlySet<ManualCriterion>>(() => new Set());
  const [dossier, setDossier] = useState<QualityDossier | null>(null);
  const [alert, setAlert] = useState('');
  const [notice, setNotice] = useState('');
  const [running, setRunning] = useState(false);
  const groups = input ? fixtureReviewGroups(input) : [];
  const excluded = (input?.manual_reviews ?? []).length - groups.reduce((count, g) => count + g.rows.length, 0);

  function loadBundle() {
    if (running) return;
    setDossier(null);
    setSelected(new Set());
    setAlert('');
    setNotice('');
    try {
      setInput(parseQualityBundle(raw));
      setNotice(t.loaded);
    } catch {
      setInput(null);
      setAlert(t.invalid);
    }
  }

  async function runAssessment() {
    if (!input || running) return;
    const request = withSelectedFixtureGroups(input, selected);
    setRunning(true);
    setDossier(null);
    setAlert('');
    setNotice('');
    try {
      const response = await evaluate(request);
      if (response.schema_version !== 1 || !sameReviewSubject(response.subject, request.subject)) {
        setAlert(t.unsupported);
        return;
      }
      setDossier(response);
    } catch (error) {
      const explanation = typeof error === 'string' ? error : error instanceof Error ? error.message : '';
      setAlert(explanation ? t.unavailable + ' ' + explanation : t.unavailable);
    } finally {
      setRunning(false);
    }
  }

  function showCriterion(row: QualityCriterionResult, index: number) {
    const target = row.target;
    const location = row.location;
    return (
      <li key={index} className="glass-card" style={card}>
        <div><strong>{t.statuses[row.status]}</strong> · <code>{row.code}</code></div>
        <div style={small}>{row.detail}</div>
        {target && <div style={small}>
          {[target.reader_id, target.version, target.platform, target.workflow].filter(Boolean).join(' · ')}
        </div>}
        {row.record_id && <div style={small}>{t.record}: <code>{row.record_id}</code></div>}
        {location && <div style={small}>
          {t.origin}: <code>{location.doc}{location.node ? ' · ' + location.node : ''}</code>
          {location.span ? ' · [' + location.span.start + ', ' + location.span.end + ') ' + t.byte : ''}
        </div>}
      </li>
    );
  }

  return (
    <section aria-labelledby={id} style={stack}>
      <div>
        <h2 className="panel-title" id={id}>{t.title}</h2>
        <p className="panel-subtitle">{t.scope}</p>
      </div>
      <fieldset className="glass-card" disabled={running} style={card}>
        <label className="field-group">
          <span className="field-label">{t.format}</span>
          <textarea className="field-input mono" rows={6} style={{ width: '100%', resize: 'vertical' }}
            aria-describedby={id + '-help'} value={raw} onChange={(event) => {
              setRaw(event.target.value); setInput(null); setDossier(null);
              setSelected(new Set()); setAlert(''); setNotice('');
            }} />
        </label>
        <p id={id + '-help'} style={small}>{t.help}</p>
        <button className="btn-secondary" type="button" disabled={!raw.trim()} onClick={loadBundle}>{t.load}</button>
      </fieldset>
      {input && (
        <fieldset className="glass-card" disabled={running} style={card}>
          <legend>{t.reviews}</legend>
          <div style={small}>
            <strong>{t.candidate}:</strong> {input.subject.item_id} · {input.subject.item_revision}<br />
            <strong>{t.fixture}:</strong> {input.subject.sample_id} · {input.subject.sample_revision}<br />
            <strong>{t.submitter}:</strong> {input.submitted_by}<br />
            <strong>{t.targets}:</strong> {input.reader_targets?.length ?? 0}
          </div>
          <p style={small}>{t.records}</p>
          {!groups.length && <p style={small}>{t.noManual}</p>}
          {excluded > 0 && <p style={small}>{t.unrelated} {excluded}</p>}
          {groups.map((group) => (
            <div key={group.criterion} style={stack}>
              <label>
                <input type="checkbox" checked={selected.has(group.criterion)} disabled={!group.selectable}
                  onChange={(event) => {
                    const next = new Set(selected);
                    if (event.target.checked) next.add(group.criterion);
                    else next.delete(group.criterion);
                    setSelected(next); setDossier(null); setAlert(''); setNotice('');
                  }} />
                {' '}{t.criteria[group.criterion]}
              </label>
              {group.rows.length > 1 && <div style={small}>{t.duplicate}</div>}
              <ul style={{ marginTop: 0 }}>
                {group.rows.map((record, index) => (
                  <li key={index} style={small}>
                    <strong>{record.reviewer || t.none}</strong> · <code>{record.record_id || t.none}</code>
                    {' · '}{t.outcomes[record.outcome]}
                    {!independentRecord(record, input.submitted_by) && <div>{t.notIndependent}</div>}
                    {record.notes && <p>{record.notes}</p>}
                  </li>
                ))}
              </ul>
            </div>
          ))}
          <button className="btn-obsidian" type="button" disabled={running} onClick={() => void runAssessment()}>
            {running ? t.checking : t.evaluate}
          </button>
        </fieldset>
      )}
      {notice && <div role="status">{notice}</div>}
      {alert && <p role="alert">{alert}</p>}
      {dossier && (
        <section aria-label={t.details} style={stack}>
          <h3 role="status">{t.readiness[dossier.readiness]}</h3>
          {!dossier.criteria.length && <p>{t.noResults}</p>}
          <ul style={{ ...stack, listStyle: 'none', padding: 0, margin: 0 }}>
            {[...dossier.criteria].sort((left, right) => rank[left.status] - rank[right.status]).map(showCriterion)}
          </ul>
        </section>
      )}
    </section>
  );
}
