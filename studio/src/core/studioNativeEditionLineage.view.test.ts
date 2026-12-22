// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioNativeEditionLineage } from '../components/StudioNativeEditionLineage';
import { prepareNativeEditionLineage, readNativeEditionLineageReceipt } from './studioNativeEditionLineage';

const directory = "D:\\作者's 本; &资料", manifestBlake3 = 'ab'.repeat(32), editionId = 'Final_2';
const fields = { directory, manifestBlake3, editionId };
const firstPin = 'c'.repeat(64), finalPin = 'd'.repeat(64);
const first = { id: 'Original', source_blake3: firstPin, source_bytes: 42, parent_id: null, parent_source_blake3: null };
const last = { id: editionId, source_blake3: finalPin, source_bytes: 50, parent_id: first.id, parent_source_blake3: firstPin };
const native = { review_scope: 'declared_selected_ancestry_only', work_id: 'novel', manifest_blake3: manifestBlake3,
  selected_edition: editionId, declared_edition_count: 3, unverified_branch_edition_count: 1, root_to_selected: [first,last],
  publication_approved: false };

it('creates only safe literal native metadata inspection command with exact version', () => {
  expect(prepareNativeEditionLineage(fields)?.command).toBe("& abf-edition-lineage 'D:/作者''s 本; &资料' '" + manifestBlake3 + "' 'Final_2'");
  for (const other of [{ directory: '\\\\host\\folder' }, { directory: 'D:\\books\\..\\escape' }, { editionId: '--write' },
    { editionId: 'Final_2\n' }, { manifestBlake3: manifestBlake3.toUpperCase() }]) {
    expect(prepareNativeEditionLineage({ ...fields,...other })).toBeNull();
  }
});
it('accepts only the exact selected native receipt shape and rejects stale, forged-authority or out-of-order edges', () => {
  const read = (value: unknown) => readNativeEditionLineageReceipt(JSON.stringify(value),manifestBlake3,editionId);
  expect(read(native)).toEqual({ work:'novel',unchecked:1,chain: [{ id:'Original',sourceBytes:42 },{ id:editionId,sourceBytes:50 }] });
  for (const wrong of [{ ...native, manifest_blake3: 'e'.repeat(64) },{ ...native, selected_edition:'final_2' },
    { ...native,publication_approved:true }, { ...native,unverified_branch_edition_count:0 }, { ...native, root_to_selected:[last,first] },
    { ...native, root_to_selected:[first,{ ...last,parent_source_blake3:finalPin }] },
    { ...native, root_to_selected:[first,{ ...last,id:'Else',source:'hidden.md' }] },
    { ...native, root_to_selected:[first,{ ...last,source_bytes:8*1024*1024+1 }] }]) expect(read(wrong)).toBeNull();
  const duplicate = JSON.stringify(native).replace('"work_id":','"work_id":"ignored","work_id":');
  expect(readNativeEditionLineageReceipt(duplicate,manifestBlake3,editionId)).toBeNull();
});
it('withholds result until explicit review and clears the exact command/receipt when scope changes', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const node = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=lineage-' + name + ']')!;
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent === label)!;
  async function edit(name: string,value: string) {
    const input = node<HTMLInputElement|HTMLTextAreaElement>(name), setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input),'value')!.set!;
    await act(() => { setter.call(input,value); input.dispatchEvent(new Event('input',{ bubbles:true })); });
  }
  try {
    await act(() => root.render(h(StudioNativeEditionLineage)));
    await act(() => button('核对版本谱系').click());
    await edit('root',directory); await edit('blake3',manifestBlake3); await edit('edition',editionId);
    expect(node('command')).toBeNull();
    await act(() => button('准备只读谱系命令').click());
    expect(node<HTMLTextAreaElement>('command').value).toBe(prepareNativeEditionLineage(fields)!.command);
    await edit('receipt',JSON.stringify(native));
    expect(host.querySelector('ol')).toBeNull();
    await act(() => button('核对本地回执范围').click());
    expect([...host.querySelectorAll('ol li')].map(row => row.textContent)).toEqual(['Original · 原稿字节数 42','Final_2 · 原稿字节数 50']);
    expect(host.querySelector('ol')?.textContent).not.toContain(firstPin);
    await edit('edition','Other');
    expect(node('command')).toBeNull(); expect(node('receipt')).toBeNull(); expect(host.querySelector('ol')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});
