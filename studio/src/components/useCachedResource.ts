// 引擎只读资源的缓存读取：确定性引擎对同一入参永远给同一结果，故按 key 做模块级缓存，
// 供上下文栏与画布这对兄弟组件各自订阅而只触发一次 IPC。
import { useEffect, useState } from 'react';

const cache = new Map<string, unknown>();

export function useCachedResource<T>(key: string, load: () => Promise<T>): T | null {
  const [value, setValue] = useState<T | null>(() => (cache.has(key) ? (cache.get(key) as T) : null));

  useEffect(() => {
    let alive = true;
    load().then(
      (r) => {
        cache.set(key, r);
        if (alive) setValue(r);
      },
      () => {
        if (alive) setValue(null);
      },
    );
    return () => {
      alive = false;
    };
    // load 闭包随渲染变化，但结果只取决于 key。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  return value;
}
