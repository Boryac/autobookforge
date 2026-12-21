// @vitest-environment jsdom
/// <reference types="vite/client" />
import { afterEach, expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

const warning = '处理完成（EPUB 结构自检未通过；请查看检查详情）';

async function finish(job: Record<string, unknown>, formats: string[] = [], toggleAfterSubmit?: string) {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  vi.stubGlobal('fetch', vi.fn(async (url: string) => ({
    ok: true,
    json: async () => url === '/api/upload' ? { job_id: 'local' }
      : url === '/api/jobs/local' ? { ...job, id: 'local' } : {},
  })));
  new Function('document', script + '\nbind();')(document);
  const input = document.querySelector<HTMLInputElement>('#fileInput')!;
  Object.defineProperty(input, 'files', { value: [new File(['fixture'], 'book.txt')] });
  input.dispatchEvent(new Event('change'));
  for (const fmt of formats) {
    document.querySelector<HTMLInputElement>(`#chkFormats input[value="${fmt}"]`)!.checked = true;
  }
  document.querySelector<HTMLButtonElement>('#btnStart')!.click();
  if (toggleAfterSubmit) document.querySelector<HTMLInputElement>(`#chkFormats input[value="${toggleAfterSubmit}"]`)!.checked = false;
  await vi.advanceTimersByTimeAsync(0);
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
});

it('shows a failed structural self-check without blocking the completed job download', async () => {
  await finish({ status: 'done', result: {
    message: warning, output_files: { epub: 'fixture/book.epub' },
    epub_check: { ok: false, missing: ['EPUB/nav.xhtml', 'EPUB/cover.png', 'EPUB/cover.jpg', '<em>literal</em>'] },
  } });
  const notice = document.querySelector<HTMLElement>('#epubCheckNotice');
  expect(notice?.hidden).toBe(false);
  expect(notice?.textContent).toContain(warning);
  expect(notice?.textContent).toContain('EPUB/nav.xhtml');
  expect(notice?.textContent).toContain('EPUB/cover.png');
  expect(notice?.textContent).toContain('EPUB/cover.jpg');
  expect(notice?.textContent).not.toContain('<em>literal</em>');
  expect(notice?.querySelector('em')).toBeNull();
  expect(notice?.textContent).toContain('不是 EPUBCheck');
  expect(document.querySelector('#fileList a')?.getAttribute('href')).toBe('/api/jobs/local/download?fmt=epub');
  document.querySelector<HTMLButtonElement>('#btnReset')!.click();
  expect(notice?.hidden).toBe(true);
  expect(notice?.textContent).toBe('');
});

it.each([true, undefined, 'false'])('does not show a warning when check.ok is %s', async (ok) => {
  await finish({ status: 'done', result: { message: warning, output_files: { epub: 'book.epub' }, epub_check: { ok } } });
  expect(document.querySelector<HTMLElement>('#epubCheckNotice')?.hidden).toBe(true);
  expect(document.querySelector('#fileList a')).not.toBeNull();
});

it('does not copy private converter or checker diagnostics into the result', async () => {
  await finish({ status: 'done', result: {
    message: 'private converter path' + warning,
    epub_check: { ok: false, error: 'private checker path', missing: ['C:/Users/private.txt', ...Array(40).fill('z'.repeat(9000))] },
  } });
  const message = document.querySelector('#epubCheckNotice')?.textContent ?? '';
  expect(message).toContain(warning);
  expect(message).not.toContain('private');
  expect(message.length).toBeLessThan(256);
});

it('uses fixed distinct labels for MIME storage, declaration and TOC findings without showing raw details', async () => {
  await finish({ status: 'done', result: {
    output_files: { epub: 'book.epub' },
    epub_check: { ok: false, error: 'private-error', missing: [
      'mimetype-compression', 'mimetype-order', 'META-INF/container.xml#rootfile',
      'OEBPS/private-package.opf#nav', 'EPUB/private-nav.xhtml#toc',
      'EPUB/private-nav.xhtml#toc:private-target#private-fragment',
      'EPUB/private-nav.xhtml#toc:another-target',
      'OEBPS/private-package.opf#spine:private-id',
      'C:/private-neutral.txt#toc:unrecognized', null, 8,
    ] },
  } });
  const notice = document.querySelector<HTMLElement>('#epubCheckNotice')!;
  expect(notice.textContent).toContain('MIME 条目不应压缩');
  expect(notice.textContent).toContain('MIME 条目不是 ZIP 中的首项');
  expect(notice.textContent).toContain('容器缺少出版包声明');
  expect(notice.textContent).toContain('出版包的导航文件声明无效');
  expect(notice.textContent).toContain('导航文件缺少有效目录');
  expect(notice.textContent?.match(/目录链接未指向有效正文/g)).toHaveLength(1);
  expect(notice.textContent).toContain('出版包的阅读顺序声明无效');
  expect(notice.textContent).not.toMatch(/private|another-target|unrecognized/);
  expect(notice.textContent).toContain('不是 EPUBCheck');
  expect(document.querySelector('#fileList a')?.getAttribute('href')).toBe('/api/jobs/local/download?fmt=epub');
});

it('does not show a deliverable or self-check warning when the job fails', async () => {
  await finish({ status: 'error', error: 'fixture error', result: { message: warning, epub_check: { ok: false } } });
  expect(document.querySelector<HTMLElement>('#epubCheckNotice')?.hidden).toBe(true);
  expect(document.querySelector('#viewResult')?.classList.contains('hidden')).toBe(true);
  expect(document.body.textContent).toContain('处理失败');
});

it('reports missing submitted formats, not live settings or private converter text', async () => {
  await finish({ status: 'done', result: {
    message: 'private converter exception C:/private/book',
    output_files: { epub: 'book.epub', mobi: 'book.mobi' },
    epub_check: { ok: false, missing: ['EPUB/nav.xhtml'] },
  } }, ['mobi', 'azw3'], 'azw3');
  const notice = document.querySelector<HTMLElement>('#outputFormatsNotice')!;
  expect(notice.hidden).toBe(false);
  expect(notice.textContent).toContain('AZW3');
  expect(notice.textContent).not.toMatch(/MOBI|private/);
  expect(document.querySelector<HTMLElement>('#epubCheckNotice')?.hidden).toBe(false);
  expect(Array.from(document.querySelectorAll('#fileList a'), a => a.getAttribute('href'))).toEqual([
    '/api/jobs/local/download?fmt=epub', '/api/jobs/local/download?fmt=mobi',
  ]);
  document.querySelector<HTMLButtonElement>('#btnReset')!.click();
  expect(notice.hidden).toBe(true);
  expect(notice.textContent).toBe('');
});

it('leaves the format warning hidden when every requested format was returned', async () => {
  await finish({ status: 'done', result: {
    output_files: { epub: 'book.epub', azw3: 'book.azw3' },
  } }, ['azw3']);
  expect(document.querySelector<HTMLElement>('#outputFormatsNotice')?.hidden).toBe(true);
});
