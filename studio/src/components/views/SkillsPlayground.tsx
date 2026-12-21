import { useId, useRef, useState, type FormEvent } from 'react';
import {
  clipPlaygroundValue, makePlaygroundRequest, MAX_CONTEXT, playgroundPointerValue,
  type PlaygroundPointerValue,
  type PlaygroundForm, type PlaygroundReport, type PlaygroundRequest, type PlaygroundTrial,
} from '../../core/skillsPlayground';

const BUILTINS: ReadonlyArray<[string, string]> = [
  ['dialogue-classifier', '对话识别'], ['semantic-chapter', '语义分章'], ['system-panel', '系统面板'],
  ['poetry-detector', '诗歌识别'], ['historical-annotator', '历史线索'], ['glossary-extractor', '术语提取'],
  ['anti-piracy-cleaner', '推广噪声标记'], ['art-direction', '美术指导'],
  ['alt-text-writer', '替代文本'], ['de-censorship', '删节标记'], ['format-normalizer', '格式统一'],
];

const copy = {
  zh: {
    path: '变更路径', pickPath: '选择要查看的变更', aValue: 'A 值', bValue: 'B 值',
    missing: '不存在', unavailablePath: '无法在已验证的响应中确认该路径。',
    clippedValue: '值较长，仅显示开头。', refreshValues: '请重新验证当前输入后查看差异值。',
    intro: '用本地引擎预览单步提示词，验证两份 JSON 输出。不会调用模型，也不会改动书稿。',
    skill: '出版技能', details: '可选：结构化输入',
    detailsHint: '替代文本可提供 images 数组，每项包含 id 和可选的 description。',
    pull: '使用当前书稿', manuscript: '书稿片段', start: '起点', length: '长度',
    offsets: '按 Unicode 字符计数，从 0 开始。', first: 'A 版响应', second: 'B 版响应',
    action: '预览并验证', running: '验证中…', old: '输入已修改，以下是上次结果。',
    result: '验证结果', context: '上下文切片', prompt: '提示词', changed: 'A/B 差异',
    compareNote: '两份响应均通过后才能比较。', same: '两份输出一致。',
    truncated: '差异过多，仅列出前 500 项。', none: '未提供响应。', valid: '校验通过',
    root: '整个输出', json: 'JSON 解析', schema: '结构校验', firewall: '输出防火墙',
    badSkill: '请选择一个技能。', badPositions: '起点须在书稿范围内；长度须为 0 至 50000 的整数。',
    badStructured: '结构化输入须是 JSON 对象。', failed: '无法运行本地 Playground。',
  },
  en: {
    path: 'Changed path', pickPath: 'Choose a change to inspect', aValue: 'A value', bValue: 'B value',
    missing: 'Not present', unavailablePath: 'This path could not be verified in the validated responses.',
    clippedValue: 'This value is long; only its beginning is shown.', refreshValues: 'Validate the current inputs again to inspect changed values.',
    intro: 'Inspect a single prompt and validate two JSON responses locally. No model calls or manuscript changes.',
    skill: 'Publishing skill', details: 'Optional structured input',
    detailsHint: 'Alt text accepts an images array with an id and optional description for each item.',
    pull: 'Use active manuscript', manuscript: 'Manuscript excerpt', start: 'Start', length: 'Length',
    offsets: 'Zero-based Unicode character offsets.', first: 'Response A', second: 'Response B',
    action: 'Preview and validate', running: 'Validating…', old: 'Inputs changed; these are the previous results.',
    result: 'Validation results', context: 'Context slice', prompt: 'Prompt', changed: 'A/B differences',
    compareNote: 'Both responses must pass validation for comparison.', same: 'Outputs match.',
    truncated: 'Showing the first 500 differences.', none: 'No response provided.', valid: 'Validation passed',
    root: 'Entire output', json: 'JSON parsing', schema: 'Schema validation', firewall: 'Output firewall',
    badSkill: 'Select a publishing skill.', badPositions: 'Start must be within the source; length must be an integer between 0 and 50,000.',
    badStructured: 'Structured input must be a JSON object.', failed: 'Unable to run the local Playground.',
  },
};

interface Props {
  initialManuscript?: string;
  locale?: 'zh' | 'en';
  runPlayground: (request: PlaygroundRequest) => Promise<PlaygroundReport>;
}

const stack = { display: 'grid', gap: 12, minWidth: 0 };
const split = { display: 'grid', gridTemplateColumns: 'repeat(auto-fit,minmax(min(100%,230px),1fr))', gap: 12 };
const box = { padding: 14, minWidth: 0 };
const textStyle = { whiteSpace: 'pre-wrap' as const, overflowWrap: 'anywhere' as const, maxHeight: 260, overflow: 'auto' };

export function SkillsPlayground({ initialManuscript, locale = 'zh', runPlayground }: Props) {
  const t = copy[locale];
  const id = useId();
  const [form, setForm] = useState<PlaygroundForm>(() => ({
    skill: 'dialogue-classifier', manuscript: initialManuscript ?? '', start: '0', length: '1500',
    structured: '', a: '', b: '',
  }));
  const [report, setReport] = useState<PlaygroundReport | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [chosen, setChosen] = useState('');
  const running = useRef(false);
  const a = report?.response_a;
  const b = report?.response_b;
  const paths = a?.output && !a.diagnostic && b?.output && !b.diagnostic ? report?.changed_paths ?? null : null;
  const path = paths && !dirty && !busy && chosen !== '' ? paths[Number(chosen)] : undefined;
  const comparison = path === undefined ? null : {
    left: playgroundPointerValue(a?.output?.output, path),
    right: playgroundPointerValue(b?.output?.output, path),
  };

  function update(key: keyof PlaygroundForm, value: string) {
    setForm((prev) => ({ ...prev, [key]: value }));
    setDirty(true);
    setChosen('');
    setError('');
  }

  async function validate(event: FormEvent) {
    event.preventDefault();
    if (running.current) return;
    running.current = true;
    setChosen('');
    setError('');
    try {
      const request = makePlaygroundRequest(form, {
        skill: t.badSkill, positions: t.badPositions, structured: t.badStructured,
      });
      setBusy(true);
      setReport(await runPlayground(request));
      setDirty(false);
    } catch (error) {
      setError(typeof error === 'string' ? error : error instanceof Error ? error.message : t.failed);
    } finally {
      running.current = false;
      setBusy(false);
    }
  }

  function textField(key: keyof PlaygroundForm, label: string, rows: number) {
    return (
      <label className="field-group" style={{ display: 'block', minWidth: 0 }}>
        <span className="field-label">{label}</span>
        <textarea className="field-input mono" style={{ width: '100%', resize: 'vertical' }} rows={rows}
          value={form[key]} onChange={(event) => update(key, event.target.value)} />
      </label>
    );
  }

  function value(title: string, item: PlaygroundPointerValue) {
    const raw = item.kind === 'value' ? JSON.stringify(item.value, null, 2) : undefined;
    const shown = raw === undefined ? undefined : clipPlaygroundValue(raw);
    return <section className="glass-card" style={box} aria-label={title}>
      <h4>{title}</h4>
      {!shown ? <p>{item.kind === 'missing' ? t.missing : t.unavailablePath}</p>
        : <><pre tabIndex={0} style={textStyle}>{shown.text}</pre>{shown.clipped && <p>{t.clippedValue}</p>}</>}
    </section>;
  }

  function trial(title: string, item: PlaygroundTrial | null) {
    return (
      <section className="glass-card" style={box} aria-label={title}>
        <h3>{title}</h3>
        {!item && <p>{t.none}</p>}
        {item?.diagnostic && (
          <p><strong>{t[item.diagnostic.stage]}：</strong>{item.diagnostic.message}</p>
        )}
        {item?.output && <>
          <p>{t.valid} · <code>{item.output.output_schema}</code></p>
          <pre tabIndex={0} aria-label={title} style={textStyle}>{JSON.stringify(item.output.output, null, 2)}</pre>
        </>}
      </section>
    );
  }

  return (
    <section aria-labelledby={id + '-title'} style={stack}>
      <div>
        <h2 className="panel-title" id={id + '-title'}>Skills Playground</h2>
        <p className="panel-subtitle">{t.intro}</p>
      </div>
      <form onSubmit={validate} aria-busy={busy} style={stack}>
        <fieldset className="glass-card" disabled={busy} style={{ ...box, ...stack }}>
          <label className="field-group">
            <span className="field-label">{t.skill}</span>
            <select className="field-input" value={form.skill} onChange={(event) => update('skill', event.target.value)}>
              {BUILTINS.map(([skill, label]) => <option value={skill} key={skill}>{locale === 'zh' ? label + ' · ' : ''}{skill}</option>)}
            </select>
          </label>
          {initialManuscript && (
            <button className="btn-secondary" type="button" onClick={() => update('manuscript', initialManuscript)}>{t.pull}</button>
          )}
          {textField('manuscript', t.manuscript, 5)}
          <div style={split}>
            {([['start', t.start], ['length', t.length]] as const).map(([key, label]) => (
              <label key={key} className="field-group">
                <span className="field-label">{label}</span>
                <input className="field-input" type="number" min={0} max={key === 'length' ? MAX_CONTEXT : undefined}
                  step={1} inputMode="numeric" required aria-describedby={id + '-offsets'}
                  value={form[key]} onChange={(event) => update(key, event.target.value)} />
              </label>
            ))}
          </div>
          <p id={id + '-offsets'}>{t.offsets}</p>
          <details><summary>{t.details}</summary><p>{t.detailsHint}</p>{textField('structured', 'JSON', 4)}</details>
        </fieldset>
        <fieldset className="glass-card" disabled={busy} style={{ ...box, ...split }}>
          {textField('a', t.first, 5)}
          {textField('b', t.second, 5)}
        </fieldset>
        <button className="btn-obsidian" type="submit" disabled={busy}>{busy ? t.running : t.action}</button>
      </form>
      {error && <p role="alert">{error}</p>}
      {report && (
        <section aria-label={t.result} style={stack}>
          <h3 role="status">{t.result}{dirty ? ' · ' + t.old : ''}</h3>
          <div style={split}>
            <details className="glass-card" style={box} open>
              <summary>{t.context} [{report.context_start}, {report.context_end})</summary>
              <pre tabIndex={0} aria-label={t.context} style={textStyle}>{report.context}</pre>
            </details>
            <details className="glass-card" style={box} open>
              <summary>{t.prompt}</summary>
              <pre tabIndex={0} aria-label={t.prompt} style={textStyle}>{report.prompt}</pre>
            </details>
          </div>
          <div style={split}>{trial(t.first, report.response_a)}{trial(t.second, report.response_b)}</div>
          <section className="glass-card" style={box} aria-label={t.changed}>
            <h3>{t.changed}</h3>
            {paths === null ? <p>{t.compareNote}</p>
              : paths.length === 0 ? <p>{t.same}</p>
              : dirty || busy ? <p>{t.refreshValues}</p>
              : <><label className="field-group">{t.path}{' '}
                <select aria-label={t.path} value={chosen} onChange={event => setChosen(event.target.value)}>
                  <option value="">{t.pickPath}</option>
                  {paths.map((entry, i) => {
                    const label = clipPlaygroundValue(entry, 512);
                    return <option key={i} value={i}>{label.text || t.root}{label.clipped ? '\u2026' : ''}</option>;
                  })}
                </select>
              </label>
              {comparison && (comparison.left.kind === 'invalid' || comparison.right.kind === 'invalid' ||
                (comparison.left.kind === 'missing' && comparison.right.kind === 'missing')
                ? <p role="status">{t.unavailablePath}</p>
                : <div style={split}>{value(t.aValue, comparison.left)}{value(t.bValue, comparison.right)}</div>)}</>}
            {report.differences_truncated && <p>{t.truncated}</p>}
          </section>
        </section>
      )}
    </section>
  );
}
