import { useState } from 'react';
import { PUBLIC_SAMPLE_LANGUAGES, preparePublicEpubSample, type PublicSampleChapter, type PublicSampleMetadata } from '../core/studioPublicEpubSample';

const emptyChapter = (): PublicSampleChapter => ({ ordinal: '', title: '', paragraphs: '' });
const fields = [['title', '试读标题', 320], ['author', '公开署名', 320], ['notice', '试读说明', 800]] as const;
const chapterFields = [['ordinal', 'EPUB 阅读顺序编号', 3], ['title', '原 EPUB 章节标题', 320]] as const;

export function StudioPublicEpubSample() {
  const [digest, setDigest] = useState('');
  const [chapters, setChapters] = useState([emptyChapter()]);
  const [info, setInfo] = useState<PublicSampleMetadata>({ title: '', author: '', notice: '', language: '' });
  const [editorial, setEditorial] = useState(false), [editorialLabel, setEditorialLabel] = useState('');
  const [approved, setApproved] = useState(false);
  const plan = preparePublicEpubSample(digest, chapters, info, editorial ? editorialLabel : undefined);

  function update(index: number, partial: Partial<PublicSampleChapter>) {
    setApproved(false);
    setChapters(rows => rows.map((row, i) => i === index ? { ...row, ...partial } : row));
  }
  function meta(partial: Partial<PublicSampleMetadata>) {
    setApproved(false);
    setInfo(previous => ({ ...previous, ...partial }));
  }

  return <details onToggle={() => setApproved(false)}>
    <summary>准备公开试读 EPUB</summary>
    <p>只填写明确允许公开的字段，不粘贴整书或私稿。此处仅核对填写内容，不读取原 EPUB；实际匹配由 Python 预览在本地检查。</p>
    <label>源 EPUB SHA-256（64 位小写十六进制）
      <input name="sample-digest" value={digest} maxLength={64} onChange={event => {
        setApproved(false); setDigest(event.currentTarget.value);
      }} />
    </label>
    {fields.map(([key, label, limit]) => <label key={key}>{label}
      <input name={'sample-' + key} value={info[key]} maxLength={limit} onChange={event => meta({ [key]: event.currentTarget.value })} />
    </label>)}
    <label>试读语言 <select name="sample-language" value={info.language} onChange={event => meta({ language: event.currentTarget.value })}>
      <option value="">请选择</option>
      {PUBLIC_SAMPLE_LANGUAGES.map(language => <option key={language}>{language}</option>)}
    </select></label>
    <label><input type="checkbox" name="sample-editorial" checked={editorial} onChange={event => {
      setApproved(false); setEditorial(event.currentTarget.checked);
    }} /> 使用精排试读样式</label>
    {editorial && <label>公开试读标识（显示在说明和所选章节中）
      <input name="sample-editorial-label" maxLength={128} value={editorialLabel} onChange={event => {
        setApproved(false); setEditorialLabel(event.currentTarget.value);
      }} />
    </label>}
    <p>按原 EPUB 阅读顺序填写 1–3 章，每章 1–8 段。每行一段，原文逐字匹配。不选目录、图片、脚注或富文本段落。</p>
    {chapters.map((chapter, index) => <fieldset key={index}>
      <legend>选段 {index + 1}</legend>
      {chapterFields.map(([key, label, limit]) => <label key={key}>{label}
        <input name={key === 'ordinal' ? 'sample-ordinal' : 'sample-chapter'} value={chapter[key]} maxLength={limit}
          onChange={event => update(index, { [key]: event.currentTarget.value })} />
      </label>)}
      <label>获准公开的原段落 <textarea name="sample-paragraphs" rows={4} maxLength={65543} value={chapter.paragraphs}
        onChange={event => update(index, { paragraphs: event.currentTarget.value })} /></label>
      {chapters.length > 1 && <button type="button" onClick={() => {
        setApproved(false); setChapters(rows => rows.filter((_, i) => i !== index));
      }}>移除此章</button>}
    </fieldset>)}
    {chapters.length < 3 && <button type="button" onClick={() => {
      setApproved(false); setChapters(rows => [...rows, emptyChapter()]);
    }}>添加一章</button>}
    {!plan ? <p>请补齐公开信息，并检查摘要、章节顺序、段落唯一性、试读标识与大小限制。</p> : <>
      <p>请逐项核对以下内容，包括署名、章名和每段原文。</p>
      <pre aria-label="待核对的公开内容" style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{plan.selection}{'\n'}{plan.publicInfo}</pre>
      <label><input type="checkbox" name="sample-consent" checked={approved} onChange={event => setApproved(event.currentTarget.checked)} />
        我确认以上选段及字段均获准公开，并且摘要属于当前源 EPUB。</label>
      {approved && <>
        <p>在项目根目录手动保存两个 UTF-8 JSON，更新命令中的 book.epub 路径后运行预览。Studio 不运行命令、不生成 EPUB，也不上传或发布。</p>
        <label>public-selection.json <textarea readOnly rows={4} value={plan.selection} onFocus={event => event.currentTarget.select()} /></label>
        <label>sample-info.json <textarea readOnly rows={4} value={plan.publicInfo} onFocus={event => event.currentTarget.select()} /></label>
        <label>Python 预览命令 <textarea name="sample-command" readOnly rows={3} value={plan.command} onFocus={event => event.currentTarget.select()} /></label>
        <p>检查实际 Python 预览后，再另行决定是否根据工具文档创建试读 EPUB。</p>
      </>}
    </>}
  </details>;
}
