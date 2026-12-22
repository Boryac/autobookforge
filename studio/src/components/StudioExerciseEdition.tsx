
import { useRef, useState } from 'react';
import { buildExerciseEditionPowerShell } from '../core/authoredPythonHandoff';
import { EXERCISE_EDITIONS, EXERCISE_TXT_MAX, prepareStudioExerciseEdition, readStudioExerciseRows,
  type ExerciseEdition } from '../core/studioExerciseEdition';

const titles: Record<ExerciseEdition, string> = { student: '学生练习册', answer: '答案分册', teacher: '教师用册' };

export function StudioExerciseEdition() {
  const [open, setOpen] = useState(false), [error, setError] = useState('');
  const [source, setSource] = useState<{ rows: string[]; name: string; sha: string } | null>(null);
  const [groups, setGroups] = useState<(2 | 3)[]>([]);
  const [edition, setEdition] = useState<ExerciseEdition | ''>('');
  const [teacherfolio, setTeacherfolio] = useState(false);
  const [confirmed, setConfirmed] = useState(false), [showPrivate, setShowPrivate] = useState(false);
  const generation = useRef(0);
  const next = groups.reduce<number>((sum, group) => sum + group, 0);
  const plan = source ? prepareStudioExerciseEdition(source.rows, groups) : null;
  const command = plan && source && edition ? buildExerciseEditionPowerShell(source.name, source.sha, edition, edition === 'teacher' && teacherfolio ? 'teacherfolio' : undefined) : null;

  function resetConsent() {
    setEdition(''); setTeacherfolio(false); setConfirmed(false); setShowPrivate(false);
  }

  async function load(file?: File) {
    const token = ++generation.current;
    setSource(null); setGroups([]); setError(''); resetConsent();
    if (!file) return;
    try {
      if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > EXERCISE_TXT_MAX) throw new Error();
      const bytes = await file.arrayBuffer();
      if (token !== generation.current) return;
      const rows = readStudioExerciseRows(bytes);
      if (!rows) throw new Error();
      const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
      if (token !== generation.current) return;
      setSource({ rows, name: file.name, sha: Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') });
    } catch {
      if (token === generation.current) setError('无法核对完整原稿。请选择 128 KiB 以内的 UTF-8 TXT，按顺序逐行填写题目、答案及可选教学说明。');
    }
  }

  function append(count: 2 | 3) {
    if (!source || next + count > source.rows.length || groups.length >= 24) return;
    setGroups([...groups, count]); resetConsent();
  }

  return <section aria-label="本地练习分册预览">
    <button className="abf-btn tiny" type="button" aria-expanded={open} onClick={() => {
      if (open) { generation.current++; setSource(null); setGroups([]); setError(''); resetConsent(); }
      setOpen(!open);
    }}>准备练习分册</button>
    {open && <>
      <p>选择独立的完整练习原稿 TXT，不是当前整本书。逐题确认已写好的题目、答案和可选教学说明；不会自动答题。</p>
      <label>本地练习原稿 <input name="exercise-source" type="file" accept=".txt,text/plain" onChange={event => {
        void load(event.currentTarget.files?.[0]); event.currentTarget.value = '';
      }} /></label>
      {error && <p role="status">{error}</p>}
      {source && <>
        <p>已分组 {groups.length} 题，已核对 {next}/{source.rows.length} 行。</p>
        {!plan && next < source.rows.length && <>
          <ol aria-label="待确认的原稿行" style={{ overflowWrap: 'anywhere' }}>
            {source.rows.slice(next, next + 3).map((row, index) => <li key={index}>{row}</li>)}
          </ol>
          <button type="button" disabled={groups.length >= 24 || next + 2 > source.rows.length}
            onClick={() => append(2)}>确认题目和答案（两行）</button>
          <button type="button" disabled={groups.length >= 24 || next + 3 > source.rows.length}
            onClick={() => append(3)}>确认题目、答案和教学说明（三行）</button>
        </>}
        {groups.length > 0 && <button type="button" onClick={() => {
          setGroups(groups.slice(0, -1)); resetConsent();
        }}>撤销上一题分组</button>}
        {!plan && (next === source.rows.length || groups.length === 24 || source.rows.length - next === 1) &&
          <p role="status">请检查分组：须覆盖全部原稿；同一文字不能跨角色使用；上限为 24 题和 64 KiB 清单。</p>}
        {plan && <>
          <label>仅预览一个分册 <select name="exercise-edition" value={edition} onChange={event => {
            const value = event.currentTarget.value;
            setEdition(EXERCISE_EDITIONS.find(item => item === value) ?? '');
            setTeacherfolio(false); setConfirmed(false); setShowPrivate(false);
          }}>
            <option value="">请选择</option>
            {EXERCISE_EDITIONS.map(item => <option key={item} value={item}>{titles[item]}</option>)}
          </select></label>
          {edition === 'teacher' && <label><input type="checkbox" name="teacherfolio-style" checked={teacherfolio} onChange={event => {
            setTeacherfolio(event.currentTarget.checked); setConfirmed(false); setShowPrivate(false);
          }} /> 使用教师席专用排版（teacherfolio）</label>}
          {edition && <section aria-label={titles[edition]} data-role-preview={edition}>
            <ol style={{ overflowWrap: 'anywhere' }}>
              {plan.items.map((item, index) => <li key={index}>
                {edition === 'student' ? item.question : edition === 'answer' ? item.answer :
                  <dl><dt>题目</dt><dd>{item.question}</dd><dt>答案</dt><dd>{item.answer}</dd>
                    {item.teacher && <><dt>教学说明</dt><dd>{item.teacher}</dd></>}</dl>}
              </li>)}
            </ol>
          </section>}
          {edition && !command && <p>当前原稿文件名不适用于预览命令。请选择便携文件名的同一份 TXT。</p>}
          {edition && command && <>
            <label><input type="checkbox" name="exercise-consent" checked={confirmed} onChange={event => {
              setConfirmed(event.currentTarget.checked); setShowPrivate(false);
            }} /> 我已核对{titles[edition]}，只生成此版本。</label>
            {confirmed && <>
              <p>完整原稿与 workbook.json 包含答案及可能的教学说明，只供本机处理，不能当作学生分册分享。</p>
              <button type="button" aria-expanded={showPrivate} onClick={() => setShowPrivate(!showPrivate)}>显示或隐藏私有清单</button>
              {showPrivate && <label>私有 workbook.json <textarea name="exercise-private" value={plan.json} readOnly rows={4}
                onFocus={event => event.currentTarget.select()} /></label>}
              <label>PowerShell 预览命令 <textarea name="exercise-command" value={command} readOnly rows={4}
                onFocus={event => event.currentTarget.select()} /></label>
              <p>将 UTF-8 清单 workbook.json 保存到原稿目录后手动运行。Studio 不生成文件、不上传、不发布。</p>
            </>}
          </>}
        </>}
      </>}
    </>}
  </section>;
}
