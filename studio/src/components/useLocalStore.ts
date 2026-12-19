// 视图内共享状态：上下文栏与画布是兄弟组件，用极简外部 store 让二者读写同一份 UI 态。
import { useSyncExternalStore } from 'react';

export interface LocalStore<T extends object> {
  get: () => T;
  set: (patch: Partial<T>) => void;
  use: () => [T, (patch: Partial<T>) => void];
}

export function createLocalStore<T extends object>(initial: T): LocalStore<T> {
  let state = initial;
  const subs = new Set<() => void>();
  const listen = (fn: () => void) => {
    subs.add(fn);
    return () => {
      subs.delete(fn);
    };
  };
  const set = (patch: Partial<T>) => {
    state = { ...state, ...patch };
    subs.forEach((s) => s());
  };
  return {
    get: () => state,
    set,
    use: () => [useSyncExternalStore(listen, () => state, () => state), set],
  };
}
