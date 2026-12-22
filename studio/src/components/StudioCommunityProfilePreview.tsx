import { useEffect,useMemo,useRef,useState } from 'react';
import type { CleanerOriginal } from '../core/studioProductionCleaner';
import { inspectCommunityLiteral,type CommunityInventory,type verifyCommunityVersion } from '../core/studioCommunityCleaning';
import { buildCommunityBookProfileCommands, COMMUNITY_PROFILE_FILES, COMMUNITY_PROFILE_RECEIPT_MAX, prepareCommunityBookProfile,
  sealCommunityBookProfile, verifyCommunityProfileReport, verifyPreparedCommunitySelection,
  type CommunityProfileChoice,type CommunityProfileFiles,type SealedCommunityBookProfile } from '../core/studioCommunityProfilePreview';

export function StudioCommunityProfilePreview({original,inventory,version,files}:{
  original:CleanerOriginal;inventory:CommunityInventory;version:NonNullable<ReturnType<typeof verifyCommunityVersion>>;files:CommunityProfileFiles;
}){
  const [open,setOpen]=useState(false),[book,setBook]=useState(''),[words,setWords]=useState(''),[lines,setLines]=useState('');
  const [rule,setRule]=useState(''),[line,setLine]=useState(''),[choices,setChoices]=useState<CommunityProfileChoice[]>([]);
  const [sealed,setSealed]=useState<SealedCommunityBookProfile|null>(null);
  const [selection,setSelection]=useState<Awaited<ReturnType<typeof verifyPreparedCommunitySelection>>>(null);
  const [report,setReport]=useState<Awaited<ReturnType<typeof verifyCommunityProfileReport>>>(null);
  const [status,setStatus]=useState('');
  const revision=useRef(0);
  useEffect(()=>()=>{revision.current++;},[]);
  function reset(){revision.current++;setSealed(null);setSelection(null);setReport(null);setStatus('');}
  const plan=useMemo(()=>prepareCommunityBookProfile(original,inventory,version,book,choices,lines,words),
    [original,inventory,version,book,choices,lines,words]);
  const current=rule&&/^[1-9][0-9]{0,4}$/.test(line)?inspectCommunityLiteral(original,inventory,rule,Number(line),version):null;
  const matches=!!current&&!current.held&&choices.length<8&&!choices.some(item=>item.line===Number(line));
  const commands=sealed?buildCommunityBookProfileCommands(original,files,sealed,selection??undefined):null;

  async function approve(checked:boolean){
    reset();
    const token=revision.current;
    if(!checked||!plan||rule||line)return;
    try{
      const value=await sealCommunityBookProfile(plan);
      if(token!==revision.current)return;
      if(!buildCommunityBookProfileCommands(original,files,value))throw new Error();
      setSealed(value);
    }catch{if(token===revision.current)setStatus('无法核验文件名、同名冲突或摘要，未生成命令。');}
  }
  function download(key:'profile'|'choices'){
    if(!sealed||!commands)return;
    const data=key==='profile'?sealed.profile:sealed.selected;
    const url=URL.createObjectURL(new Blob([data],{type:'application/json'}));
    const link=document.createElement('a');link.href=url;link.download=COMMUNITY_PROFILE_FILES[key];document.body.append(link);
    try{link.click();}finally{link.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);}
  }
  async function load(kind:'selection'|'report',file?:File){
    const token=++revision.current;
    setStatus('');setReport(null);
    if(kind==='selection')setSelection(null);
    if(!file||!sealed)return;
    try{
      if(!file.size||file.size>COMMUNITY_PROFILE_RECEIPT_MAX||!file.name.toLowerCase().endsWith('.json'))throw new Error();
      const raw=await file.arrayBuffer();
      if(token!==revision.current)return;
      if(raw.byteLength!==file.size)throw new Error();
      if(kind==='selection'){
        const actual=await verifyPreparedCommunitySelection(file.name,raw,sealed);
        if(token!==revision.current)return;
        if(!actual)throw new Error();
        setSelection(actual);
      }else if(selection){
        const actual=await verifyCommunityProfileReport(raw,sealed,selection);
        if(token!==revision.current)return;
        if(!actual)throw new Error();
        setReport(actual);
      }
    }catch{if(token===revision.current)setStatus('文件与当前版本、保护范围或原文选择不一致，未提供后续命令。');}
  }
  return <section aria-label="社区字面规则单书测试" style={{overflowWrap:'anywhere'}}>
    <button type="button" aria-expanded={open} onClick={()=>{
      reset();setBook('');setWords('');setLines('');setRule('');setLine('');setChoices([]);setOpen(!open);
    }}>单书白名单与社区规则测试</button>
    {open&&<>
      <p>沿用刚核对的禁用规则包与本地版本回执。只测试整行字面效果，不运行正则、安装规则或改配置。在此手动保护原文词和物理行；另外的标题、版权、代码和资源保护由 Python 重新检查。</p>
      <label>书稿标识 <input name="community-profile-book" value={book} maxLength={256}
        onChange={event=>{reset();setBook(event.currentTarget.value);}} /></label>
      <label>保留的原文词（每行一个） <textarea name="community-profile-words" value={words} rows={3} maxLength={4160}
        onChange={event=>{reset();setWords(event.currentTarget.value);}} /></label>
      <label>额外保护的物理行号（空格或逗号隔开） <input name="community-profile-protected-lines" value={lines} maxLength={1600}
        onChange={event=>{reset();setLines(event.currentTarget.value);}} /></label>
      <fieldset><legend>按作者选定顺序添加 1–8 条整行测试</legend>
        <label>待复核字面规则 <select name="community-profile-rule" value={rule} onChange={event=>{reset();setRule(event.currentTarget.value);}}>
          <option value="">请选择</option>{[...inventory.effects?.keys()??[]].map(id=>
            <option key={id} value={id} disabled={version.excluded.has(id)}>{id}{version.excluded.has(id)?'（当前冲突排除）':''}</option>)}
        </select></label>
        <label>原稿物理行号 <input name="community-profile-line" value={line} maxLength={5} inputMode="numeric"
          onChange={event=>{reset();setLine(event.currentTarget.value);}} /></label>
        {current&&<p>待测：{current.before} → {current.after||'（空）'}{current.held?' · 当前冲突暂缓':''}</p>}
        <button type="button" disabled={!matches} onClick={()=>{
          if(!matches)return;reset();setChoices([...choices,{rule_id:rule,line:Number(line)}]);setRule('');setLine('');
        }}>加入这条测试</button>
      </fieldset>
      {!!choices.length&&<ol aria-label="作者选择的测试顺序">{choices.map(item=>
        <li key={item.line}>第 {item.line} 行 · {item.rule_id}
          <button type="button" onClick={()=>{reset();setChoices(choices.filter(value=>value.line!==item.line));}}>移除此测试</button></li>)}</ol>}
      {!!choices.length&&!plan&&<p role="status">书稿标识、白名单或测试选择未通过核对；保护词或保护行命中时，不允许测试该替换。</p>}
      {!!plan&&<p>合计保护 {plan.protectedLines.length} 行；优先级从作者添加顺序记录，不用于自动决定冲突，不激活任何规则。</p>}
      {plan&&!rule&&!line&&<label><input type="checkbox" name="community-profile-consent" checked={!!sealed}
        onChange={event=>{void approve(event.currentTarget.checked);}} /> 我已核对本书测试顺序、原文位置和白名单</label>}
      {commands&&<>
        <p>先保存这两个 JSON，并在项目目录手动运行准备命令。它只生成新的选择清单并复核规则，不改原稿。</p>
        <button type="button" onClick={()=>download('profile')}>下载单书规则配置 JSON</button>
        <button type="button" onClick={()=>download('choices')}>下载测试选择 JSON</button>
        <label>PowerShell 准备命令 <textarea name="community-profile-prepare" readOnly value={commands.prepare} rows={4}
          onFocus={event=>event.currentTarget.select()} /></label>
        <label>选择 Python 实际生成的选择 JSON <input type="file" name="community-profile-selection" accept=".json,application/json"
          onChange={event=>{void load('selection',event.currentTarget.files?.[0]);event.currentTarget.value='';}} /></label>
      </>}
      {commands?.preview&&<>
        <p>下面只生成预览报告，不产生已应用候选，也不提供应用命令。</p>
        <label>PowerShell 只读预览命令 <textarea name="community-profile-preview" readOnly value={commands.preview} rows={4}
          onFocus={event=>event.currentTarget.select()} /></label>
        <label>选择实际预览报告 <input type="file" name="community-profile-report" accept=".json,application/json"
          onChange={event=>{void load('report',event.currentTarget.files?.[0]);event.currentTarget.value='';}} /></label>
      </>}
      {report&&<section aria-label="已核对字面规则报告">
        <p>报告 SHA-256：<code>{report.sha}</code>；报告中的预期候选摘要：<code>{report.outputSha}</code>。这里只核对报告与所选原文，不是已生成或已应用的文件。</p>
        <ol>{report.changes.map(change=><li key={change.line}>第 {change.line} 行 · {change.rule_id}
          <dl><dt>原文</dt><dd>{change.before}</dd><dt>预览替换</dt><dd>{change.after||'（空）'}</dd></dl></li>)}</ol>
      </section>}
      {status&&<p role="status">{status}</p>}
    </>}
  </section>;
}
