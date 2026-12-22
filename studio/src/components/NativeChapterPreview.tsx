import { useLayoutEffect, useRef, useState } from 'react';
import { api, isTauri } from '../ipc';
import { useStudio } from '../state/store';
import type { ChapterDto } from '../types';

const HEAD = /^<!doctype html>\s*<html lang="zh-CN">\s*<head>/i;
const CSP = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">`;

export function NativeChapterPreview({ chapter }: { chapter?: ChapterDto }) {
  const { ast, options, captureStudioBuild } = useStudio();
  const revision = useRef(0);
  const [pending, setPending] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState(false);

  useLayoutEffect(() => {
    setResult(null);
    setError(false);
    setPending(false);
    return () => { revision.current++; };
  }, [ast, options, chapter]);

  if (!isTauri() || !ast || !chapter || !chapter.id.trim()) return null;

  async function renderChapter() {
    if (!ast || !chapter || pending) return;
    const token = ++revision.current;
    const current = captureStudioBuild();
    if (ast.chapters.filter(candidate => candidate.id === chapter.id).length !== 1 ||
        !ast.chapters.includes(chapter) || !chapter.blocks.length || chapter.blocks.length > 1000 ||
        chapter.blocks.reduce((size, block) => size + block.text.length, ast.title.length +
          (ast.author?.length ?? 0) + chapter.id.length + chapter.title.length) > 100_000) {
      setError(true);
      return;
    }
    setPending(true);
    setResult(null);
    setError(false);
    try {
      const html = await api.renderPreviewHtml({
        title: ast.title, author: ast.author, source_kind: ast.source_kind,
        chapters: [chapter], total_blocks: chapter.blocks.length, word_count: chapter.word_count,
      }, options);
      if (token !== revision.current || !current()) return;
      if (typeof html !== 'string' || html.length > 1_000_000 || !HEAD.test(html)) {
        setError(true);
        return;
      }
      setResult(html.replace(HEAD, matched => matched + CSP));
    } catch {
      if (token === revision.current && current()) setError(true);
    } finally {
      if (token === revision.current && current()) setPending(false);
    }
  }

  return <section aria-label="桌面排版预览">
    <button type="button" className="abf-btn tiny" onClick={renderChapter} disabled={pending}>
      {pending ? '正在生成排版预览…' : '生成本章排版预览'}
    </button>
    <p className="abf-hint">根据当前排版设置生成本章 HTML，仅供参考，不是导出的 EPUB 或印样。</p>
    {error && <p role="status">无法预览本章。请确认章节唯一，且不超过 1,000 个内容块或 100,000 个字符。</p>}
    {result && <iframe title="本章排版 HTML" sandbox="" referrerPolicy="no-referrer" srcDoc={result}
      style={{ display: 'block', width: '100%', minHeight: 320, border: 0 }} />}
  </section>;
}
