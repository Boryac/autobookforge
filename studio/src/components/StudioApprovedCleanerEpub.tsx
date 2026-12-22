import { useEffect,useMemo,useRef,useState } from 'react';
import { codeExampleDigest } from '../core/authoredCodeExampleManifest';
import { APPROVAL_JSON_LIMIT, APPROVED_EPUB_CANDIDATE_MAX, APPROVED_EPUB_LANGUAGES, APPROVED_EPUB_SCOPE_NAME, APPROVED_EPUB_STYLES,
  buildApprovedCleanerEpub, matchesCleanerApprovalReceipt, prepareApprovedCleanerScope, readApprovedCleanerCandidate, readApprovedCleanerDecision,
  type ApprovedCleanerPins } from '../core/studioApprovedCleanerEpub';

type Candidate=Awaited<ReturnType<typeof readApprovedCleanerCandidate>>;
type Decision=Awaited<ReturnType<typeof readApprovedCleanerDecision>>;
const styles:Record<typeof APPROVED_EPUB_STYLES[number],string>={literary:'文艺',classic:'古籍',guoxue:'国学',minimal:'简约',
  business:'商务',largeprint:'大字',doublecolumn:'双栏'};
const initial={ title:'',author:'',style:'literary',language:'zh-Hans' };
const rowsPerPage=12;
export function StudioApprovedCleanerEpub({ pins }: { pins:ApprovedCleanerPins }) {
  const [open,setOpen]=useState(false),[candidate,setCandidate]=useState<Candidate>(null),[decision,setDecision]=useState<Decision>(null);
  const [receipt,setReceipt]=useState(''),[headings,setHeadings]=useState(''),[metadata,setMetadata]=useState(initial);
  const [page,setPage]=useState(0),[jump,setJump]=useState('');
  const [accepted,setAccepted]=useState(false),[command,setCommand]=useState(''),[status,setStatus]=useState('');
  const inputs=useRef({candidate:0,decision:0}), generation=useRef(0);
  useEffect(()=>()=>{inputs.current.candidate++;inputs.current.decision++;generation.current++;},[]);
  const approved=!!(candidate&&decision&&matchesCleanerApprovalReceipt(receipt,pins,decision,candidate));
  const scope=useMemo(()=>approved&&candidate?prepareApprovedCleanerScope(candidate,headings):null,[approved,candidate,headings]);
  const pages=candidate?Math.max(1,Math.ceil(candidate.rows.length/rowsPerPage)):1;
  const pageStart=page*rowsPerPage;
  const picked=headings&&/^[1-9]\d{0,4}(?:[ ,，]+[1-9]\d{0,4})*(?![\s\S])/.test(headings)?
    headings.split(/[ ,，]+/).map(Number):[];
  const pickerReady=!headings||(picked.length>0&&new Set(picked).size===picked.length&&
    picked.every((line,i)=>line<=(candidate?.rows.length??0)&&(i===0||line>picked[i-1])));
  function chooseHeading(line:number,checked:boolean){
    if(!pickerReady||(!picked.includes(line)&&picked.length>=128))return;
    const next=checked?[...picked,line].sort((a,b)=>a-b):picked.filter(value=>value!==line);
    clearOutput();setHeadings(next.join(', '));
  }
  function clearOutput(){setAccepted(false);setCommand('');setStatus('');return ++generation.current;}
  function clear(){inputs.current.candidate++;inputs.current.decision++;setCandidate(null);setDecision(null);setReceipt('');
    setHeadings('');setPage(0);setJump('');setMetadata(initial);clearOutput();}

  async function select(kind:'candidate'|'decision',file?:File){
    clearOutput();setReceipt('');setHeadings('');setPage(0);setJump('');
    const token=++inputs.current[kind];
    if(kind==='candidate')setCandidate(null);else setDecision(null);
    if(!file)return;
    try{
      const limit=kind==='candidate'?APPROVED_EPUB_CANDIDATE_MAX:APPROVAL_JSON_LIMIT;
      if(!file.size||file.size>limit)throw new Error();
      const raw=await file.arrayBuffer();
      if(token!==inputs.current[kind])return;
      if(raw.byteLength!==file.size)throw new Error();
      if(kind==='candidate'){
        const loaded=await readApprovedCleanerCandidate(file.name,raw,pins);
        if(token!==inputs.current[kind])return;
        if(!loaded)throw new Error();
        setCandidate(loaded);
      }else{
        const loaded=await readApprovedCleanerDecision(file.name,raw,pins);
        if(token!==inputs.current[kind])return;
        if(!loaded)throw new Error();
        setDecision(loaded);
      }
    }catch{if(token===inputs.current[kind])setStatus('所选文件未匹配已核对的原稿、报告和候选摘要，或超出本地检查范围。');}
  }

  async function authorize(value:boolean){
    const token=clearOutput();
    if(!value||!scope||!approved||!candidate||!decision)return;
    setAccepted(true);
    try{
      const scopeSha=await codeExampleDigest(new TextEncoder().encode(scope.json));
      const result=buildApprovedCleanerEpub(pins,decision,candidate,scopeSha,metadata);
      if(token!==generation.current)return;
      if(result)setCommand(result);else throw new Error();
    }catch{
      if(token===generation.current){setAccepted(false);setStatus('检查书名、作者、文件名冲突或无法核对的摘要。含双引号或智能引号的文字请用手动 CLI 流程。');}
    }
  }
  function save(){
    if(!accepted||!command||!scope)return;
    const url=URL.createObjectURL(new Blob([scope.json],{type:'application/json'}));
    const anchor=document.createElement('a');anchor.href=url;anchor.download=APPROVED_EPUB_SCOPE_NAME;document.body.append(anchor);
    try{anchor.click();}finally{anchor.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);}
  }

  return <section aria-label="已批准副本直接复排" style={{overflowWrap:'anywhere'}}>
    <button type="button" aria-expanded={open} onClick={()=>{clear();setOpen(!open);}}>将已批准的 TXT 副本复排为 EPUB</button>
    {open&&<>
      <p>先手动运行上方批准命令，再选择其实际写出的新 TXT 和当时的决定 JSON。这里不适用于分章部分批准、HTML 或自定义规则等其他复核流程。</p>
      <label>实际写出的批准 TXT 副本 <input name="approved-epub-candidate" type="file" accept=".txt,text/plain" onChange={event=>{
        void select('candidate',event.currentTarget.files?.[0]);event.currentTarget.value='';
      }} /></label>
      <label>实际使用的接受决定 JSON <input name="approved-epub-decision" type="file" accept=".json,application/json" onChange={event=>{
        void select('decision',event.currentTarget.files?.[0]);event.currentTarget.value='';
      }} /></label>
      {candidate&&decision&&<>
        <label>粘贴批准命令打印的 JSON 回执 <textarea name="approved-epub-receipt" value={receipt} maxLength={APPROVAL_JSON_LIMIT}
          rows={3} onChange={event=>{clearOutput();setReceipt(event.currentTarget.value);setHeadings('');setPage(0);setJump('');}} /></label>
        {receipt&&!approved&&<p role="status">批准回执与所选的文件和原报告不符。</p>}
      </>}
      {approved&&<>
        <p>批准副本与决定摘要一致，回执未声明发布获批。可以按物理行浏览这份副本，勾选每个章标题，也可以直接填写行号。Studio 不会猜测章界。</p>
        <fieldset aria-label="浏览批准副本并选择章界">
          <legend>批准副本原文（每页最多 12 行，包括空行）</legend>
          <button type="button" name="approved-epub-previous-page" disabled={page===0}
            onClick={()=>setPage(value=>Math.max(0,value-1))}>上一页原文</button>
          <button type="button" name="approved-epub-next-page" disabled={page+1>=pages}
            onClick={()=>setPage(value=>Math.min(pages-1,value+1))}>下一页原文</button>
          <span aria-live="polite">第 {page+1}/{pages} 页</span>
          {pages>2&&<>
            <label>跳到页 <input name="approved-epub-goto-page" inputMode="numeric" value={jump} maxLength={4}
              onChange={event=>setJump(event.currentTarget.value)} /></label>
            <button type="button" disabled={!/^[1-9]\d{0,3}$/.test(jump)||Number(jump)>pages}
              onClick={()=>setPage(Number(jump)-1)}>跳转</button>
          </>}
          {candidate&&<ol start={pageStart+1}>{candidate.rows.slice(pageStart,pageStart+rowsPerPage).map((row,index)=>{
            const line=pageStart+index+1,excerpt=Array.from(row.slice(0,260)).slice(0,120).join('');
            const blank=!row.trim(), selected=picked.includes(line);
            return <li key={line}><label><input type="checkbox" name={'approved-epub-heading-'+line} checked={selected}
              disabled={!pickerReady||blank||(!selected&&picked.length>=128)}
              onChange={event=>chooseHeading(line,event.currentTarget.checked)} />
              第 {line} 行：{blank?'（空行）':excerpt+(excerpt.length<row.length?'…':'')}</label></li>;
          })}</ol>}
          {!pickerReady&&<p>请先更正手填行号，再从原文中添加或取消章标题。</p>}
        </fieldset>
        <label>已确认的章标题物理行号（2–128 章，以空格或逗号分隔） <input name="approved-epub-headings" value={headings}
          maxLength={1024} onChange={event=>{clearOutput();setHeadings(event.currentTarget.value);}} /></label>
        {headings&&!scope&&<p>请检查章标题是否按顺序、是否重复或在代码围栏内、正文是否为空。此路不接收章前其他正文。</p>}
        {scope&&<>
          <ol aria-label="复排章节范围">{scope.chapters.map(chapter=><li key={chapter.line}>第 {chapter.line} 行：{chapter.heading}</li>)}</ol>
          <label>书名 <input name="approved-epub-title" value={metadata.title} maxLength={320} onChange={event=>{
            clearOutput();setMetadata({...metadata,title:event.currentTarget.value});
          }} /></label>
          <label>作者 <input name="approved-epub-author" value={metadata.author} maxLength={200} onChange={event=>{
            clearOutput();setMetadata({...metadata,author:event.currentTarget.value});
          }} /></label>
          <label>样式 <select name="approved-epub-style" value={metadata.style} onChange={event=>{
            clearOutput();setMetadata({...metadata,style:event.currentTarget.value});
          }}>{APPROVED_EPUB_STYLES.map(item=><option key={item} value={item}>{styles[item]}</option>)}</select></label>
          <label>语言 <select name="approved-epub-language" value={metadata.language} onChange={event=>{
            clearOutput();setMetadata({...metadata,language:event.currentTarget.value});
          }}>{APPROVED_EPUB_LANGUAGES.map(item=><option key={item} value={item}>{item}</option>)}</select></label>
          <label><input type="checkbox" name="approved-epub-consent" checked={accepted}
            onChange={event=>{void authorize(event.currentTarget.checked);}} /> 我已核对章界和书籍信息，确认准备新 EPUB 预览</label>
          {command&&<>
            <p>将下载的章界清单与原稿、报告、决定和批准副本放在项目当前目录。Python 会复核批准证据及所有章界，用这个副本排版，不再清洗它，也不替换原稿或已有 EPUB。</p>
            <button type="button" onClick={save}>下载复排章界 JSON</button>
            <label>PowerShell 复排命令 <textarea name="approved-epub-command" readOnly rows={6} value={command}
              onFocus={event=>event.currentTarget.select()} /></label>
          </>}
        </>}
      </>}
      {status&&<p role="status">{status}</p>}
    </>}
  </section>;
}
