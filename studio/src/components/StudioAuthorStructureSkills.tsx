import { useLayoutEffect, useRef, useState } from 'react';
import { useStudio } from '../state/store';
import { StudioStructureSkillComparison } from './StudioStructureSkillComparison';
import {
  buildStudioStructureReviewCommand, readStudioAuthorStructureChoice, verifyStudioStructureManifest,
  STRUCTURE_SKILL_CHOICE_MAX, STRUCTURE_SKILL_MANIFEST_LIMITS, STRUCTURE_SKILL_POLICY_MAX, STRUCTURE_SKILL_SOURCE_MAX,
  type StudioAuthorStructureChoice,
} from '../core/studioAuthorStructureSkills';

type Verified = { choice: StudioAuthorStructureChoice; current: () => boolean; sourceName: string; policyName: string; modelName: string };

export function StudioAuthorStructureSkills() {
  const { busy, captureStudioBuild } = useStudio();
  const [open, setOpen] = useState(false);
  const [source, setSource] = useState<File | null>(null);
  const [policy, setPolicy] = useState<File | null>(null);
  const [model, setModel] = useState<File | null>(null);
  const [verified, setVerified] = useState<Verified | null>(null);
  const [manifestChecked, setManifestChecked] = useState(false);
  const [preview, setPreview] = useState(false);
  const [status, setStatus] = useState('');
  const generation = useRef(0), manifestGeneration = useRef(0), commandRef = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => () => { generation.current++; manifestGeneration.current++; }, []);
  const active = verified?.current() ? verified : null;
  const candidate = active?.choice.candidate;

  function clear() {
    generation.current++; manifestGeneration.current++;
    setVerified(null); setManifestChecked(false); setPreview(false); setStatus('');
  }

  async function verify() {
    if (busy || !source || !policy || !model) return;
    clear();
    const token = generation.current, snapshot = captureStudioBuild();
    const current = () => generation.current === token && snapshot();
    if (!source.name.toLowerCase().endsWith('.txt') || !policy.name.toLowerCase().endsWith('.json') ||
        !model.name.toLowerCase().endsWith('.json') || source.size > STRUCTURE_SKILL_SOURCE_MAX ||
        policy.size > STRUCTURE_SKILL_POLICY_MAX || model.size > STRUCTURE_SKILL_CHOICE_MAX) {
      setStatus('请选原始 TXT（512 KiB 内）、策略 JSON（16 KiB 内）和选择 JSON（1 KiB 内）。'); return;
    }
    try {
      const raw = await source.arrayBuffer();
      if (!current() || raw.byteLength > STRUCTURE_SKILL_SOURCE_MAX) return;
      const policyBytes = await policy.arrayBuffer();
      if (!current() || policyBytes.byteLength > STRUCTURE_SKILL_POLICY_MAX) return;
      const choiceBytes = await model.arrayBuffer();
      if (!current()) return;
      const choice = await readStudioAuthorStructureChoice(raw, policyBytes, choiceBytes);
      if (!current()) return;
      if (!choice) { setStatus('原稿摘要、策略字段或建议 ID 不符合当前作者限定规则。没有提出新候选。'); return; }
      setVerified({ current, choice, sourceName: source.name, policyName: policy.name, modelName: model.name });
    } catch { if (current()) setStatus('无法读取或核对所选本地文件。'); }
  }

  async function checkManifest(file?: File) {
    const token = ++manifestGeneration.current;
    setManifestChecked(false); setPreview(false); setStatus('');
    if (!file || !active?.current() || !candidate || busy) return;
    const current = () => token === manifestGeneration.current && active.current();
    if (file.name !== candidate.manifest.file || file.size > STRUCTURE_SKILL_MANIFEST_LIMITS[active.choice.skill]) {
      setStatus('相邻清单文件名或大小与作者限定的清单不一致。'); return;
    }
    try {
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      const result = await verifyStudioStructureManifest(active.choice, file.name, bytes);
      if (!current()) return;
      setManifestChecked(result);
      setStatus(result ? '已核对选中清单的原始字节；未运行 Python 预检。' : '选中清单摘要不符，不能生成命令。');
    } catch { if (current()) setStatus('无法读取所选清单。'); }
  }

  const command = preview && active ? buildStudioStructureReviewCommand(active.sourceName, active.policyName, active.modelName,
    active.choice, manifestChecked) : null;

  async function copy() {
    if (!command || !active?.current() || busy) return;
    try {
      await navigator.clipboard.writeText(command);
      if (active.current()) setStatus('已复制命令，未执行。');
    } catch {
      if (active.current()) {
        commandRef.current?.focus(); commandRef.current?.select();
        setStatus('已选中命令，请按 Ctrl+C 复制。');
      }
    }
  }

  return <section aria-label="Skills Playground · 出版结构" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      clear(); setSource(null); setPolicy(null); setModel(null); setOpen(!open);
    }}>Skills Playground · 核对本地出版结构建议</button>
    {open && <>
      <p>只检查已存在的原稿、作者策略和建议文件，不调用模型或 Rust 内置技能，不应用结果。策略限定候选，Python 再核验真正的原稿布局。</p>
      <label>原始书稿 TXT <input type="file" accept=".txt,text/plain" disabled={busy}
        onChange={event => { clear(); setSource(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <label>作者限定策略 JSON <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { clear(); setPolicy(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <label>现有候选建议 JSON <input type="file" accept=".json,application/json" disabled={busy}
        onChange={event => { clear(); setModel(event.currentTarget.files?.[0] ?? null); event.currentTarget.value = ''; }} /></label>
      <button type="button" disabled={busy || !source || !policy || !model} onClick={() => void verify()}>核对原稿与候选建议</button>
      {active && <section aria-label="作者策略核对结果">
        <dl><dt>Python 技能</dt><dd>{active.choice.skill}</dd>
          <dt>已重新计算的原稿 SHA-256</dt><dd><code>{active.choice.sourceSha}</code></dd>
          <dt>建议</dt><dd><code>{candidate?.id ?? 'keep-baseline'}</code></dd>
          {candidate && <><dt>作者限定样式</dt><dd>{candidate.style}</dd><dt>选中清单（尚未校验原生放置）</dt>
            <dd><code>{candidate.manifest.file}</code> · <code>{candidate.manifest.sha256}</code></dd></>}
        </dl>
        {candidate ? <label>选择同名清单核对原始字节 <input type="file" accept=".json,application/json" disabled={busy}
          onChange={event => { void checkManifest(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label> :
          <p>保持原基线：不选择清单，Python 仅记录该决定，不执行版式预检。</p>}
        <button type="button" disabled={busy || (!!candidate && !manifestChecked)} onClick={() => {
          if (active.current()) { setPreview(true); setStatus(''); }
        }}>预览本地技能验证命令</button>
        {preview && !command && <p>文件名不能安全用于自动命令或存在重名，请参照工具说明手动运行。</p>}
        {command && <section aria-label="本地技能验证命令">
          <p>将所选文件放在项目根目录（候选清单与策略必须相邻），在该目录手动运行。只生成新的回执 JSON，不生成 EPUB，不修改稿件。</p>
          <label>PowerShell 命令 <textarea ref={commandRef} value={command} readOnly rows={3} spellCheck={false} /></label>
          <button type="button" disabled={busy} onClick={() => void copy()}>复制技能验证命令</button>
        </section>}
      </section>}
      {status && <p role="status">{status}</p>}
      <StudioStructureSkillComparison source={source} busy={busy} />
    </>}
  </section>;
}
