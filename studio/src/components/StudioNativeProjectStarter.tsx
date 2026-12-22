import { useState, type FormEvent } from 'react';
import { prepareNativeProjectStarter, type ProjectStarterFields } from '../core/studioNativeProjectStarter';

const empty: ProjectStarterFields = { directory: '', title: '', source: '', category: '' };
export function StudioNativeProjectStarter() {
  const [open, setOpen] = useState(false), [fields, setFields] = useState(empty);
  const [preview, setPreview] = useState<ReturnType<typeof prepareNativeProjectStarter>>(null);
  const [consent, setConsent] = useState(false), [status, setStatus] = useState('');

  function reset() { setPreview(null); setConsent(false); setStatus(''); }
  function change(key: keyof ProjectStarterFields, value: string) {
    setFields(old => ({ ...old, [key]: value })); reset();
  }
  function prepare(event: FormEvent<HTMLFormElement>) {
    event.preventDefault(); reset();
    const plan = prepareNativeProjectStarter(fields);
    if (plan) setPreview(plan);
    else setStatus('请指定 Windows 本地盘符的绝对目录、已存在的项目内相对稿件路径、品类和书名。不要使用网络路径、上级目录或双引号。');
  }

  return <section aria-label="本地 Bookfile 项目初始化" style={{ overflowWrap: 'anywhere' }}>
    <button type="button" className="abf-btn tiny" aria-expanded={open} onClick={() => {
      reset(); setFields(empty); setOpen(!open);
    }}>从现有稿件准备 Bookfile</button>
    {open && <form onSubmit={prepare} aria-label="本地 Bookfile 手动预览">
      <p>这不同于上方的空白草稿。需要可在本机调用的 <code>abf-project-init</code>；Studio 不读取项目目录、不创建文件，也不替换当前草稿。</p>
      <label>已有项目绝对目录 <input name="bookfile-directory" value={fields.directory} maxLength={1024}
        onChange={event => change('directory', event.currentTarget.value)} /></label>
      <label>目录内已有稿件的相对路径（TXT 或 Markdown，用 / 分隔） <input name="bookfile-source" value={fields.source}
        maxLength={1024} onChange={event => change('source', event.currentTarget.value)} /></label>
      <label>书名 <input name="bookfile-title" value={fields.title} maxLength={320}
        onChange={event => change('title', event.currentTarget.value)} /></label>
      <label>项目品类 <select name="bookfile-category" value={fields.category}
        onChange={event => change('category', event.currentTarget.value)}>
        <option value="">请选择品类</option><option value="novel">小说</option><option value="reference">参考书</option>
        <option value="classics">古籍</option>
      </select></label>
      <button type="submit">准备只读预览命令</button>
      {preview && <>
        <dl><dt>书名</dt><dd>{preview.title}</dd><dt>引用的原稿</dt><dd>{preview.source}</dd>
          <dt>原生排版预设</dt><dd>{preview.preset}</dd><dt>拟创建的文件</dt><dd>{preview.destination}</dd></dl>
        <p>先在 PowerShell 手动运行只读命令。原生工具检查目录与原稿并打印 Bookfile.toml，不写入；Studio 没有验证本地路径是否存在。</p>
        <label>只读预览命令 <textarea readOnly name="bookfile-preview-command" rows={3} value={preview.command}
          onFocus={event => event.currentTarget.select()} /></label>
        <label><input type="checkbox" name="bookfile-write-consent" checked={consent}
          onChange={event => setConsent(event.currentTarget.checked)} /> 已运行并核对只读结果，确认准备仅新建 Bookfile.toml 的命令</label>
        {consent && <>
          <p>下方命令才会尝试新建文件。它会重新验证原稿，目标存在时拒绝覆盖，不会改动稿件。Studio 没有执行它。</p>
          <label>新建命令 <textarea readOnly name="bookfile-write-command" rows={3} value={preview.command + ' --write'}
            onFocus={event => event.currentTarget.select()} /></label>
        </>}
      </>}
      {status && <p role="status">{status}</p>}
    </form>}
  </section>;
}
