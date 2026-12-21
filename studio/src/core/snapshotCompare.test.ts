// @vitest-environment jsdom
import { expect, it } from 'vitest';
import { clampRatio, compareInputs, isolateSnapshotHtml, wipeClip } from './snapshotCompare';
import type { SnapshotInput } from './snapshotCompare';

const input=(sourceId:string,label:string)=>({sourceId,label,ast:{title:label,chapters:[],source_kind:'txt',total_blocks:0,word_count:0},options:{} as SnapshotInput['options']});
it('requires explicitly identified matching sources, and keeps different revision titles',()=>{
  expect(compareInputs(null,input('a','编辑'))).toBe('empty');
  expect(compareInputs(input('','导入'),input('','编辑'))).toBe('unidentified');
  expect(compareInputs(input('a','导入'),input('b','编辑'))).toBe('mismatch');
  expect(compareInputs(input('a','导入'),input('a','改标题'))).toBe('ready');
});
it('clamps wipe position, with keyboard-native integer stops',()=>{
  expect(clampRatio(34.8)).toBe(35);
  expect(clampRatio(Number.NaN)).toBe(50);
  expect(wipeClip(-8)).toBe('inset(0 100% 0 0)');
  expect(wipeClip(45)).toBe('inset(0 55% 0 0)');
  expect(wipeClip(199)).toBe('inset(0 0% 0 0)');
});
it('keeps generated typography while discarding navigation, active elements and remote image attributes',()=>{
  const result=isolateSnapshotHtml('<!doctype html><html><head><base href="https://example.org"><style>p{line-height:1.8}@import url(https://example.org/x.css)</style><meta http-equiv="refresh" content="0;url=https://example.org"></head><body><main title="文学"><p class="copy" onclick="alert(1)">中文 &amp; 字面</p><script>alert(1)</script><a href="https://example.org">链接说明</a><iframe src="https://example.org"></iframe><img src="/private.png" srcset="https://example.org/img" alt="封面"><p>&lt;script&gt;</p></main></body></html>');
  const d=new DOMParser().parseFromString(result,'text/html');
  expect(d.querySelector('head meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content')).toContain("default-src 'none'");
  expect(d.querySelector('style')?.textContent).toContain('line-height:1.8');
  expect(d.querySelector('p.copy')?.textContent).toBe('中文 & 字面');
  expect(d.querySelector('p.copy')?.hasAttribute('onclick')).toBe(false);
  expect(d.querySelectorAll('base,script,iframe,meta[http-equiv="refresh"],[href],[srcset]')).toHaveLength(0);
  expect(d.querySelector('img')?.hasAttribute('src')).toBe(false);
  expect(d.body.textContent).toContain('链接说明<script>');
});
it('refuses blank and oversized render output before creating an iframe document',()=>{
  expect(()=>isolateSnapshotHtml('  ')).toThrow();
  expect(()=>isolateSnapshotHtml('x'.repeat(4*1024*1024))).toThrow();
});
