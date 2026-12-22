import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

test('picture print transcript is independent of the disclosure and shares its authored panel order', () => {
  const app = readFileSync(new URL('./app.mjs', import.meta.url), 'utf8');
  const css = readFileSync(new URL('./reader.css', import.meta.url), 'utf8');
  const node = (tag, text, attrs) => ({
    tag, text, attrs, children: [],
    append(...children) { this.children.push(...children); },
    setAttribute() {},
    addEventListener() {},
    cloneNode() { return node(tag, text, attrs); },
  });
  const start = app.indexOf('function picturePreview(');
  const render = runInNewContext('(' + app.slice(start, app.indexOf('function picturePages(', start)).trim() + ')', { node });
  const panels = [{text:'Child <look>'}, {text:'Parent & observe'}];
  for (const entry of [null, {headingId:'page-1', ordinal:1, button:{}}]) {
    const view = render({title:'Location', language:'en-GB', illustration:{alt:'Exact alt'}, panels}, entry);
    const disclosure = view.children.find(n => n.attrs?.class === 'picture-transcript');
    const print = view.children.find(n => n.attrs?.class === 'picture-print-transcript');
    assert.equal(disclosure.tag, 'details');
    assert.ok(!Object.hasOwn(disclosure.attrs, 'open'));
    assert.ok(print, 'print must have a transcript outside the closed details');
    for (const transcript of [disclosure, print]) {
      const authored=transcript.children.filter(n => n.tag === 'p' && n.attrs?.lang === 'en-GB');
      assert.deepEqual(authored.map(n => n.text), panels.map(p => p.text));
      assert.ok(authored.every(n=>n.attrs.dir==='auto'));
      assert.ok(transcript.children.some(n=>n.attrs?.['data-picture-transcript-illustration']===''));
    }
  }
  assert.match(css, /\.picture-print-transcript\s*\{\s*display\s*:\s*none/);
  assert.match(css, /@media\s+print\s*\{[^{}]*\.picture-transcript[^{}]*\{\s*display\s*:\s*none/);
  assert.match(css, /\.picture-print-transcript\s*\{\s*display\s*:\s*block/);
});
