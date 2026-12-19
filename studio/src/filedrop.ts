// 文件拖放导入：Tauri 运行时走 `tauri://drag-drop`（拿到真实路径），浏览器走 HTML5 拖放。
import { useEffect, useRef } from 'react';
import { isTauri } from './ipc';

interface DragDropEvent {
  paths: string[];
}

export function useFileDrop(onPath: (path: string) => void, onOver: (dragging: boolean) => void) {
  const pathCb = useRef(onPath);
  const overCb = useRef(onOver);
  pathCb.current = onPath;
  overCb.current = onOver;

  useEffect(() => {
    if (isTauri()) {
      let disposed = false;
      const unlisten: Array<() => void> = [];
      import('@tauri-apps/api/event')
        .then(({ listen }) => {
          if (disposed) return;
          const keep = (p: Promise<() => void>) => p.then((u) => (disposed ? u() : unlisten.push(u)));
          keep(
            listen<DragDropEvent>('tauri://drag-drop', (e) => {
              overCb.current(false);
              const p = e.payload?.paths?.[0];
              if (p) pathCb.current(p);
            }),
          );
          keep(listen('tauri://drag-enter', () => overCb.current(true)));
          keep(listen('tauri://drag-leave', () => overCb.current(false)));
        })
        .catch(() => undefined);
      return () => {
        disposed = true;
        unlisten.forEach((u) => u());
      };
    }

    const onDrop = (e: DragEvent) => {
      e.preventDefault();
      overCb.current(false);
      const f = e.dataTransfer?.files?.[0];
      // 浏览器拿不到绝对路径：交给 mock 服务（按文件名返回样例 AST）。
      if (f) pathCb.current(f.name);
    };
    const onOver = (e: DragEvent) => {
      // 仅对含文件的拖拽亮起拖放区。
      if (e.dataTransfer?.types?.includes('Files')) {
        e.preventDefault();
        overCb.current(true);
      }
    };
    const onLeave = (e: DragEvent) => {
      if (e.relatedTarget === null) overCb.current(false);
    };
    window.addEventListener('dragover', onOver);
    window.addEventListener('drop', onDrop);
    window.addEventListener('dragleave', onLeave);
    return () => {
      window.removeEventListener('dragover', onOver);
      window.removeEventListener('drop', onDrop);
      window.removeEventListener('dragleave', onLeave);
    };
  }, []);
}
