import { useRef, useState } from 'react';
import { buildAuthoredPowerShell, PYTHON_PREVIEW_STYLES, type PythonPreviewMode, type PythonPreviewStyle } from '../core/authoredPythonHandoff';

const styles: Record<PythonPreviewStyle, string> = {
  literary: '文艺', minimal: '简素', marginal: '侧题', stepmanual: '工序', registryfolio: '表册', versefolio: '诗笺',
};

export function StudioPythonPreviewHandoff({ sourceName, mode, children }: {
  sourceName: string; mode: PythonPreviewMode; children?: readonly string[];
}) {
  const [style, setStyle] = useState<PythonPreviewStyle>('literary');
  const [status, setStatus] = useState('');
  const output = useRef<HTMLTextAreaElement>(null);
  const command = buildAuthoredPowerShell(sourceName, mode, style, children);
  if (!command) return <p className="abf-hint">文件名不能安全地放入自动生成的 PowerShell 命令，请使用项目说明中的手动命令。</p>;

  async function copy() {
    try {
      await navigator.clipboard.writeText(command!);
      setStatus('已复制命令，未运行。');
    } catch {
      output.current?.focus(); output.current?.select();
      setStatus('已选中命令，请按 Ctrl+C 复制。');
    }
  }

  return <section aria-label="本地 Python 预览命令">
    <p>把已核对的 TXT 与清单放在同一文件夹，在该文件夹打开 PowerShell，使用已安装 AutoBookForge 的 Python 环境。Studio 只提供命令。原有 abf-preview 文件夹不会被使用；若已存在，请在命令中换一个未使用的名称。</p>
    <label>Python 预览版式 <select value={style} onChange={event => {
      const next = event.currentTarget.value as PythonPreviewStyle;
      if (PYTHON_PREVIEW_STYLES.includes(next)) { setStyle(next); setStatus(''); }
    }}>
      {PYTHON_PREVIEW_STYLES.map(key => <option key={key} value={key}>{styles[key]} · {key}</option>)}
    </select></label>
    <label>PowerShell 预览命令 <textarea ref={output} readOnly rows={8} value={command} spellCheck={false} /></label>
    <button type="button" className="abf-btn tiny" onClick={() => void copy()}>复制 PowerShell 命令</button>
    {status && <p role="status">{status}</p>}
  </section>;
}
