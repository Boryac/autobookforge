import { useLayoutEffect,useMemo,useRef,useState } from 'react';
import { useStudio } from '../state/store';
import type { BookAst } from '../types';
import { compositionDraftRows, MAX_COMPOSITION_TXT_BYTES, verifyCompositionOriginal } from '../core/authoredCompositionManifest';
import { codeExampleDigest } from '../core/authoredCodeExampleManifest';
import { buildCastfolioPowerShell } from '../core/authoredPythonHandoff';
import { CASTFOLIO_STYLES, prepareCastfolioManifest, type CastfolioStyle } from '../core/authoredCastfolioManifest';

type Source = { name: string; sha: string; firstRows: string[]; physical: string[]; current: () => boolean };
export function StudioAuthoredCastfolio({ ast }: { ast: BookAst }) {
  const { busy,dirty,importOrigin,captureStudioBuild } = useStudio();
  const allowed = !dirty && importOrigin === 'desktop-local' && ast.source_kind === 'txt' && ast.chapters.length > 0 &&
    ast.chapters.every(chapter => chapter.blocks[0]?.kind === 'heading' && chapter.blocks[0].text === chapter.title);
  const [open,setOpen] = useState(false), [source,setSource] = useState<Source|null>(null);
  const [groups,setGroups] = useState<string[]>([]), [style,setStyle] = useState<CastfolioStyle>('literary');
  const [checked,setChecked] = useState(false), [command,setCommand] = useState(''), [status,setStatus] = useState('');
  const generation = useRef(0), review = useRef(0);
  function reset() { setChecked(false); setCommand(''); setStatus(''); return ++review.current; }
  function clear() { setSource(null); setGroups([]); setStyle('literary'); reset(); }
  useLayoutEffect(() => { clear(); return () => { generation.current++; review.current++; }; }, [ast,allowed]);
  const active = source?.current() ? source : null;
  const first = ast.chapters[0]?.title;
  const chosen = useMemo(() => active && first && groups.length && groups.every(Boolean) ?
    prepareCastfolioManifest(first,active.firstRows,active.physical,groups.map(Number)) : null,[active,first,groups]);

  async function read(file?: File) {
    const token = ++generation.current, capture = captureStudioBuild();
    const current = () => token === generation.current && capture();
    clear();
    if (!file || !allowed || busy || !open) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > MAX_COMPOSITION_TXT_BYTES) throw new Error();
      const rows = compositionDraftRows(ast), raw = await file.arrayBuffer();
      if (!current()) return;
      if (!rows || raw.byteLength !== file.size || !verifyCompositionOriginal(ast,rows,raw)) throw new Error();
      const physical = new TextDecoder('utf-8',{ fatal:true }).decode(raw).split(/\r\n|\r|\n/);
      const sha = await codeExampleDigest(raw);
      if (current()) setSource({ name:file.name, sha, firstRows:rows[0], physical,current });
    } catch {
      if (current()) setStatus('请选择与当前完整书稿逐章逐行一致的 UTF-8 原始 TXT。');
    }
  }
  async function approve(value: boolean) {
    const token = reset();
    if (!value || !chosen || !active?.current() || busy) return;
    setChecked(true);
    try {
      const manifestSha = await codeExampleDigest(new TextEncoder().encode(chosen.json));
      const result = buildCastfolioPowerShell(active.name,active.sha,manifestSha,style);
      if (!active.current() || token !== review.current) return;
      if (result) setCommand(result);
      else throw new Error();
    } catch {
      if (active.current() && token === review.current) { setChecked(false); setStatus('文件名或摘要无法核对，未生成命令。'); }
    }
  }
  function save() {
    if (!chosen || !command || !checked || !active?.current() || busy) return;
    const url = URL.createObjectURL(new Blob([chosen.json],{ type:'application/json' }));
    const link = document.createElement('a'); link.href = url; link.download = 'cast.json'; document.body.append(link);
    try { link.click(); } finally { link.remove(); setTimeout(() => URL.revokeObjectURL(url),1000); }
  }

  if (!allowed) return null;
  return <section aria-label="演员表清单" style={{ overflowWrap:'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} disabled={busy} onClick={() => {
      generation.current++; clear(); setOpen(!open);
    }}>准备演员表清单</button>
    {open && <>
      <p>演员表必须紧随第一幕标题。原文第一行是演员表标题，其后各组先写组名，再逐人分行写姓名和角色说明。你决定每组人数，不从对话推断演员或角色。</p>
      <label>核对完整原始 TXT <input name="castfolio-source" type="file" accept=".txt,text/plain" disabled={busy}
        onChange={event => { void read(event.currentTarget.files?.[0]); event.currentTarget.value = ''; }} /></label>
      {active && <>
        <p>当前第一幕：{first}</p>
        <label>原文分组数 <select name="castfolio-group-count" value={groups.length || ''} disabled={busy} onChange={event => {
          const length = Number(event.currentTarget.value);
          reset(); setGroups(length >= 2 && length <= 5 ? Array<string>(length).fill('') : []);
        }}><option value="">请选择组数</option>{[2,3,4,5].map(count => <option key={count} value={count}>{count} 组</option>)}</select></label>
        {groups.map((value,index) => <label key={index}>第 {index+1} 组原文人数 <select name={'castfolio-members-' + index}
          value={value} disabled={busy} onChange={event => {
            const next = event.currentTarget.value;
            reset(); setGroups(items => items.map((item,i) => i === index ? next : item));
          }}>
          <option value="">请选择人数</option>{[1,2,3,4,5,6,7,8].map(count => <option key={count} value={count}>{count} 人</option>)}
        </select></label>)}
        {!!groups.length && groups.every(Boolean) && !chosen && <p role="status">未确认连续且唯一的演员表。请检查首幕标题、组和姓名、角色行、空行与代码围栏，演员表之后须有第一幕正文。</p>}
        {chosen && <section aria-label="演员表原文预览">
          <p>原始 TXT 第 {chosen.start}–{chosen.end} 行</p>
          <h4>{chosen.manifest.heading}</h4>
          {chosen.manifest.groups.map(group => <section key={group.heading}>
            <h5>{group.heading}</h5><dl>{group.members.flatMap(member =>
              [<dt key={member.name+'-name'}>{member.name}</dt>,<dd key={member.name+'-role'}>{member.role}</dd>])}</dl>
          </section>)}
          <p>演员表之后保留的正文开头：{chosen.nextProse.slice(0,160)}{chosen.nextProse.length > 160 ? '…' : ''}</p>
          <label>演员表预览样式 <select name="castfolio-style" disabled={busy} value={style} onChange={event => {
            const next=CASTFOLIO_STYLES.find(item => item === event.currentTarget.value);
            if (next) { reset(); setStyle(next); }
          }}><option value="literary">文艺（对照）</option><option value="castfolio">演员表（候选）</option></select></label>
          <label><input type="checkbox" name="castfolio-consent" disabled={busy} checked={checked}
            onChange={event => { void approve(event.currentTarget.checked); }} /> 核对了角色、分组、保留的第一幕正文及预览样式</label>
          {command && !busy && <>
            <p>将下载的 cast.json 与原始 TXT 放在同一文件夹。命令手动运行且核对两个文件摘要，仅在新目录生成 EPUB 预览。</p>
            <button type="button" onClick={save}>下载演员表 JSON</button>
            <label>PowerShell 预览命令 <textarea name="castfolio-command" readOnly rows={6} value={command}
              onFocus={event => event.currentTarget.select()} /></label>
          </>}
        </section>}
      </>}
      {status && <p role="status">{status}</p>}
    </>}
  </section>;
}
