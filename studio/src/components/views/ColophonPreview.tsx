import { useEffect, useState } from 'react';
import { api, isTauri } from '../../ipc';
import type { BookAst, BuildOptions } from '../../types';
import { useStudio } from '../../state/store';

export function ColophonPreview({ ast, options }: { ast: BookAst | null; options: BuildOptions }) {
  const { lang } = useStudio();
  const label = (zh: string, en: string) => lang === 'en' ? en : zh;
  const desktop = isTauri();
  const [result, setResult] = useState<{ ast: BookAst; opts: BuildOptions; html: string | null; error: boolean } | null>(null);
  useEffect(() => {
    if (!desktop || !ast) return;
    let active = true;
    const id = window.setTimeout(() => {
      // The exact renderer only needs metadata; avoid serializing manuscript chapters per edit.
      api.renderColophon({ ...ast, chapters: [] }, options).then(
        html => { if (active) setResult({ ast, opts: options, html, error: false }); },
        () => { if (active) setResult({ ast, opts: options, html: null, error: true }); },
      );
    }, 110);
    return () => { active = false; window.clearTimeout(id); };
  }, [desktop, ast, options]);

  const ready = result?.ast === ast && result?.opts === options ? result : null;
  const noContent = label('填写出版社、ISBN、出版日期、丛书或版权声明后即可预览。', 'Add a publisher, ISBN, publication date, series, or rights statement to preview.');
  const fields: [string, string | undefined][] = ast ? [
    [label('出版社', 'Publisher'), ast.publisher],
    ['ISBN', ast.isbn],
    [label('出版日期', 'Publication date'), ast.publish_date],
    [label('丛书', 'Series'), ast.series_name ? (ast.series_index ? `${ast.series_name} · ${ast.series_index}` : ast.series_name) : undefined],
  ] : [];
  return <section className="glass-card" style={{ margin: '12px 0', padding: 12 }} aria-label={label('版权页预览', 'Copyright page preview')}>
    <h2 style={{ marginTop: 0, fontSize: 14 }}>{label('版权页预览', 'Copyright page preview')}</h2>
    {!options.colophon && <p>{label('当前未开启 EPUB 版权页导出；预览可用。', 'EPUB copyright-page export is off; you can still preview it.')}</p>}
    {!ast ? <p>{label('先载入书稿。', 'Open a manuscript first.')}</p> : desktop ? (
      ready?.error ? <p role="alert">{label('无法渲染版权页。', 'The copyright page could not render.')}</p> :
      ready?.html ? <iframe title={label('版权页', 'Copyright page')} sandbox="" srcDoc={ready.html} style={{ width: '100%', height: 380, border: 0 }} /> :
      <p role="status">{ready ? noContent : label('正在更新…', 'Updating…')}</p>
    ) : (!fields.some(([, value]) => value) && !ast.rights ? <p>{noContent}</p> : (
      <div style={{ padding: 12, background: '#fff', color: '#172036', borderRadius: 8, textAlign: 'center', overflowWrap: 'anywhere' }}>
        <small>{label('浏览器字段预览（排版请以桌面版为准）', 'Browser field preview; use desktop for final styling.')}</small>
        <h3>{ast.title}</h3>
        {ast.subtitle && <p>{ast.subtitle}</p>}
        {ast.author && <p>{ast.author}</p>}
        {fields.map(([name, value]) => value && <p key={name}>{name} · {value}</p>)}
        {ast.rights && <p style={{ whiteSpace: 'pre-wrap' }}>{ast.rights}</p>}
      </div>
    ))}
  </section>;
}
