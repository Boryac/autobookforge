
import { useRef, useState } from 'react';
import { StudioCommunityProfilePreview } from './StudioCommunityProfilePreview';
import type { CleanerOriginal } from '../core/studioProductionCleaner';
import { buildCommunityFetchCommand, buildCommunityPreflightCommand, COMMUNITY_LIMITS, inspectCommunityLiteral,
  readCommunityFile, RULE_STATES, verifyCommunityInventory, verifyCommunityVersion,
  type CommunityFile, type CommunityFormat, type CommunityInventory, type CommunitySlot } from '../core/studioCommunityCleaning';

const states = { quarantined: '已隔离', 'upstream-disabled': '上游停用', 'held-for-provenance': '等待来源和许可', 'manual-review-only': '仅人工审阅' };
const slots: [CommunitySlot, string][] = [['rules', '原样规则包'], ['provenance', '来源及许可声明（若有）'],
  ['inventory', '禁用盘点报告'], ['version', '本地版本决定回执（可选）']];
const reasons: Record<string, string> = {
  'java-regex-not-supported': '不执行 Java 正则', 'unreviewed-python-regex-not-supported': '不执行未审查 Python 正则',
  'regex-template-not-supported': '不执行替换模板', 'script-not-supported': '不执行脚本', 'duplicate-rule-id': '规则 ID 重复',
  'url-or-resource-not-supported': '不访问规则中的资源', 'scoped-rule-not-supported': '不使用来源范围规则',
  'unknown-rule-fields': '包含未知规则字段', 'outside-literal-envelope': '超出纯字面规则范围',
};
export function StudioCommunityCleaningReview({ original }: { original?: CleanerOriginal }) {
  const [open, setOpen] = useState(false), [format, setFormat] = useState<CommunityFormat | ''>('');
  const [files, setFiles] = useState<Partial<Record<CommunitySlot, CommunityFile>>>({});
  const [inventory, setInventory] = useState<CommunityInventory | null>(null);
  const [version, setVersion] = useState<ReturnType<typeof verifyCommunityVersion>>(null);
  const [provider, setProvider] = useState(''), [remoteVersion, setRemoteVersion] = useState(''), [remoteSha, setRemoteSha] = useState('');
  const [status, setStatus] = useState(''), [filter, setFilter] = useState('all');
  const [rule, setRule] = useState(''), [line, setLine] = useState('');
  const generation = useRef(0), reads = useRef({ rules: 0, provenance: 0, inventory: 0, version: 0 });
  const preflight = format && files.rules ? buildCommunityPreflightCommand(format, files.rules, files.provenance) : null;
  const fetch = buildCommunityFetchCommand(provider, remoteVersion, remoteSha);
  const comparison = inventory && original && /^[1-9][0-9]{0,4}$/.test(line) ?
    inspectCommunityLiteral(original, inventory, rule, Number(line), version ?? undefined) : null;
  const shown = inventory?.rows.filter(row => filter === 'all' || row.state === filter) ?? [];

  function invalidate() {
    generation.current++; setInventory(null); setVersion(null); setRule(''); setLine(''); setStatus('');
  }
  async function read(type: CommunitySlot, file?: File) {
    invalidate();
    const token = ++reads.current[type];
    setFiles(previous => ({ ...previous, [type]: undefined }));
    if (!file) return;
    try {
      if (!file.size || file.size > COMMUNITY_LIMITS[type]) throw new Error();
      const result = await readCommunityFile(file.name, await file.arrayBuffer(), type);
      if (token !== reads.current[type]) return;
      if (!result) throw new Error();
      setFiles(previous => ({ ...previous, [type]: result }));
    } catch { if (token === reads.current[type]) setStatus('无法读取该 JSON，或文件超过工具限制。'); }
  }
  async function check() {
    invalidate();
    const token = generation.current;
    if (!format || !files.rules || !files.inventory) return;
    const result = await verifyCommunityInventory(format, files.rules, files.inventory, files.provenance);
    if (token !== generation.current) return;
    if (!result) { setStatus('盘点与原样规则包、格式、来源许可声明或禁用状态不一致。'); return; }
    const choice = files.version ? verifyCommunityVersion(files.version, result) : null;
    setInventory(result); setVersion(choice);
    setStatus(files.version && !choice ? '盘点匹配，但版本回执未通过核对；冲突规则保持待审。' :
      '已核对本地字节摘要及关闭状态。没有安装或启用规则。');
  }
  return <section aria-label="社区清洗规则只读盘点">
    <button type="button" aria-expanded={open} onClick={() => {
      if (open) {
        invalidate(); setFiles({});
        for (const [type] of slots) reads.current[type]++;
      }
      setOpen(!open);
    }}>社区规则：本地盘点与版本核对</button>
    {open && <>
      <p>这里只核对明确选择的本地文件。规则不会安装、下载、启用或执行，也不会访问规则中提到的链接。声明来源与许可不等于核实授权。</p>
      <details><summary>准备手动获取命令（可选）</summary>
        <p>填入你独立核对的版本和 SHA-256。若手动运行命令，将连接相应公开来源，只保存禁用候选；Studio 不发起网络请求。</p>
        <label>公开来源 <select name="community-provider" value={provider} onChange={event => setProvider(event.currentTarget.value)}>
          <option value="">请选择</option><option value="tickmao">tickmao</option><option value="aoaostar">aoaostar</option>
        </select></label>
        <label>完整提交或 live <input name="community-remote-version" maxLength={64} value={remoteVersion}
          onChange={event => setRemoteVersion(event.currentTarget.value)} /></label>
        <label>独立确认的 SHA-256 <input name="community-remote-sha" maxLength={128} value={remoteSha}
          onChange={event => setRemoteSha(event.currentTarget.value)} /></label>
        {fetch && <label>手动获取命令 <textarea name="community-fetch-command" readOnly rows={3} value={fetch}
          onFocus={event => event.currentTarget.select()} /></label>}
      </details>
      <label>明确指定格式 <select name="community-format" value={format} onChange={event => {
        const value = event.currentTarget.value;
        setFormat(value === 'legado' || value === 'python-rules' ? value : ''); invalidate();
      }}>
        <option value="">请选择</option><option value="legado">Legado ReplaceRule</option><option value="python-rules">AutoBookForge JSON</option>
      </select></label>
      {slots.map(([type, label]) => <div key={type}>
        <label>{label} <input name={'community-' + type} type="file" accept=".json,application/json"
          onChange={event => { void read(type, event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
        {files[type] && <p style={{ overflowWrap: 'anywhere' }}>{files[type]?.name}，SHA-256：{files[type]?.sha}</p>}
      </div>)}
      {preflight && <label>生成禁用盘点的命令 <textarea name="community-preflight-command" readOnly rows={4} value={preflight}
        onFocus={event => event.currentTarget.select()} /></label>}
      <button type="button" onClick={() => void check()} disabled={!format || !files.rules || !files.inventory}>核对本地盘点</button>
      {inventory && <>
        <p>已启用：0。{RULE_STATES.map(item => states[item] + ' ' + inventory.counts[item]).join('；')}。</p>
        {inventory.declaration ?
          <p style={{ overflowWrap: 'anywhere' }}>声明来源：{inventory.declaration.source}；声明许可：{inventory.declaration.license}，未经独立核验。</p> :
          <p>许可证及来源待补齐，规则保持关闭。</p>}
        {version && <p>{version.target === 'baseline' ? '基线' : '候选'}版本：{version.state === 'rollback-recorded' ? '已记录回退' : '仅为审阅选择'}。
          明确选择 {version.selected.size} 组冲突，排除 {version.excluded.size} 条规则。未变更配置。</p>}
        {inventory.conflicts.size > 0 && <details><summary>字面效果冲突（{inventory.conflicts.size} 组）</summary>
          <ol>{[...inventory.conflicts].slice(0, 60).map(([key, members]) => <li key={key}>
            {members.join('、')}：{version?.selected.get(key) ?? '未见匹配的人工决定，保持待审'}
          </li>)}</ol>
        </details>}
        <label>筛选状态 <select name="community-filter" value={filter} onChange={event => setFilter(event.currentTarget.value)}>
          <option value="all">全部</option>{RULE_STATES.map(item => <option value={item} key={item}>{states[item]}</option>)}
        </select></label>
        {shown.length > 60 && <p>这里只展示该筛选的前 60 条记录；完整盘点在本地 JSON 中。</p>}
        <ul aria-label="规则盘点记录">{shown.slice(0, 60).map(row => <li key={row.ordinal}>
          第 {row.ordinal} 条，{row.id ?? '无可靠 ID'}，{row.name ?? '无名称'}：{states[row.state]}
          {row.enabled === false ? '（上游停用）' : ''}。{row.reasons.map(item => reasons[item] ?? item).join('；')}
        </li>)}</ul>
        {original && inventory.effects && inventory.effects.size > 0 && <>
          <p>仅显示原稿整行与规则字面的匹配。未检查代码块、标题等原稿保护条件；不代表可替换，也不会执行规则。</p>
          <label>选一个待审规则 <select name="community-literal-rule" value={rule} onChange={event => setRule(event.currentTarget.value)}>
            <option value="">请选择</option>{[...inventory.effects.keys()].map(id => <option key={id}>{id}</option>)}
          </select></label>
          <label>原稿物理行号 <input name="community-literal-line" maxLength={6} value={line} onChange={event => setLine(event.currentTarget.value)} /></label>
          {comparison ? <>
            <p>原稿 SHA-256：<code style={{ overflowWrap: 'anywhere' }}>{original.sha}</code>。第 {line} 行与规则字面完全一致。</p>
            <p>{comparison.held ? '存在冲突；此规则未被当前版本决定选中，保持待审。' :
              '未发现未决的同字面冲突。仍须在外部工具复核整行保护条件。'}</p>
            <dl style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}><dt>原文</dt><dd>{comparison.before}</dd>
              <dt>规则字面替换</dt><dd>{comparison.after || '（空）'}</dd></dl>
          </> : rule && line && <p>所选行不是准确可比较的原文。不会模糊匹配或跳过首个正文行。</p>}
        </>}
        {original && inventory.effects && inventory.effects.size > 0 && version &&
          files.rules && files.inventory && files.provenance && files.version &&
          <StudioCommunityProfilePreview key={inventory.inventorySha+':'+version.sha} original={original} inventory={inventory}
            version={version} files={{rules:files.rules,inventory:files.inventory,provenance:files.provenance,version:files.version}} />}
        {inventory.effects === null && <p>部分规则无法可靠映射到原样记录（例如超大整数 ID），仅展示禁用盘点，不提供字面比较。</p>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
