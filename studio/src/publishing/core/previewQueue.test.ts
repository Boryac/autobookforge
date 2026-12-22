import { expect,it } from 'vitest';
import { createPreviewQueue } from './previewQueue';

it('starts one renderer at a time, retaining only the newest pending job per owner',async()=>{
  const queue=createPreviewQueue(),html=Symbol(),diff=Symbol();
  let open!:(value:string)=>void;
  const gate=new Promise<string>(resolve=>{open=resolve;});
  const calls:string[]=[];
  const first=queue.enqueue(html,()=>{calls.push('old');return gate;});
  await Promise.resolve();
  const superseded=queue.enqueue(html,async()=>{calls.push('superseded');return 'never';});
  const latest=queue.enqueue(html,async()=>{calls.push('latest');return 'latest';});
  const capture=queue.enqueue(diff,async()=>{calls.push('capture');return 'capture';});
  expect(calls).toEqual(['old']);
  expect(await superseded).toBeUndefined();
  open('discarded');
  expect(await first).toBeUndefined();
  expect(await latest).toBe('latest');
  expect(await capture).toBe('capture');
  expect(calls).toEqual(['old','latest','capture']);
});
it('skips jobs canceled before IPC starts and drains after error',async()=>{
  const queue=createPreviewQueue(),owner=Symbol();
  let calls=0;
  const skipped=queue.enqueue(owner,async()=>{calls++;return 'no';});
  queue.cancel(owner);
  expect(await skipped).toBeUndefined();
  expect(calls).toBe(0);
  await expect(queue.enqueue(owner,async()=>{throw Error('expected');})).rejects.toThrow('expected');
  expect(await queue.enqueue(owner,async()=>++calls)).toBe(1);
});
