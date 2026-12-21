// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { inspectCanonicalNoteLinks, MAX_CANONICAL_HTML } from './canonicalNoteLinks';
import type { BookAst } from '../types';

const html = `<!DOCTYPE html><html><body>
<a id="ref-a" role="doc-noteref" href="#note-1">1</a>
<a id="ref-b" role="doc-noteref" href="#note-1">1</a>
<a id="ref-c" role="doc-noteref" href="#note-1">1</a>
<a id="ref-d" role="doc-noteref" href="#missing">2</a>
<a id="ref-e" role="doc-noteref" href="#duplicate">3</a>
<a id="ref-f" role="doc-noteref" href="other.xhtml#note-1">4</a>
<a id="ref-g" role="doc-noteref" href="#normal-section">5</a>
<a id="ref-h" role="doc-noteref" href="#note-1">1</a>
<section id="normal-section">Not a note</section>
<aside id="duplicate" role="doc-footnote">Duplicate</aside><aside id="duplicate" role="doc-footnote">Duplicate again</aside>
<aside id="note-1" role="doc-footnote">Private synthetic note text
<a role="doc-backlink" href="#ref-a">Return A</a>
<a role="doc-backlink" href="#ref-b">Return B</a>
<a role="doc-backlink" href="#ref-h">Return H</a>
<a role="doc-backlink" href="#ref-h">Return H again</a>
</aside>
<aside id="another-note" role="doc-footnote"><a role="doc-backlink" href="#ref-c">Wrong enclosing note</a></aside>
</body></html>`;

it('inspects exact reciprocal topology from the actual Layout HTML channel without modifying the iframe', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const book: BookAst = { title: 'Canonical note fixture', chapters: [], source_kind: 'txt', total_blocks: 0, word_count: 0 };
  const render = vi.spyOn(api, 'renderPreviewHtml').mockResolvedValue(html);
  function Harness() {
    const { loadAst, setLang, setLayout } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); setLayout({ device: 'html' }); }, [loadAst, setLang, setLayout]);
    return <LayoutCanvas />;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 250)); });
    const pane = host.querySelector<HTMLDetailsElement>('[aria-label="Note-link inspection"]')!;
    expect(pane.querySelector('[role="status"]')).toBeNull();
    const iframe = host.querySelector('iframe')!;
    expect(iframe.getAttribute('sandbox')).toBe('');
    expect(iframe.getAttribute('srcdoc')).toBe(html);
    await act(() => {
      pane.open = true;
      pane.dispatchEvent(new Event('toggle'));
    });
    expect(pane.querySelector('[role="status"]')?.textContent).toBe('8 note references; 2 round-trip links.');
    expect([...pane.querySelectorAll('li')].map(li => li.textContent)).toEqual([
      'Invalid or non-local reference: 1', 'Missing target: 1', 'Duplicate ID: 1',
      'Target is not a note: 1', 'Missing return link: 1', 'Duplicate return link: 1',
    ]);
    expect(pane.textContent).not.toContain('Private synthetic note text');
    expect(iframe.getAttribute('srcdoc')).toBe(html);
    expect(iframe.getAttribute('sandbox')).toBe('');
    expect(render).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount());
    host.remove();
    render.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('holds oversized HTML and anchor inventories without partial certification', () => {
  expect(inspectCanonicalNoteLinks(' '.repeat(MAX_CANONICAL_HTML + 1))).toEqual({ status: 'limit' });
  expect(inspectCanonicalNoteLinks('<i id="same"></i>'.repeat(20_001))).toEqual({ status: 'limit' });
  expect(inspectCanonicalNoteLinks('<base href="other.xhtml">' + html)).toMatchObject({
    status: 'checked', references: 8, reciprocal: 0, reasons: { invalid_reference: 8 },
  });
  expect(inspectCanonicalNoteLinks('<p>Literal note text is not a semantic reference.</p>')).toMatchObject({ status: 'checked', references: 0, reciprocal: 0 });
});
