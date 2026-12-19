// 指标数字滚动（原型 animateNumber 的 React 版）；系统开启「减少动态效果」时直接落定。
import { useEffect, useRef, useState } from 'react';

const DURATION_MS = 700;

function reducedMotion(): boolean {
  return typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

export function CountUp({ value, format }: { value: number; format?: (n: number) => string }) {
  const [shown, setShown] = useState(value);
  const current = useRef(value);

  useEffect(() => {
    const from = current.current;
    const to = value;
    if (from === to) return;
    if (reducedMotion()) {
      current.current = to;
      setShown(to);
      return;
    }
    let raf = 0;
    const start = performance.now();
    const step = (now: number) => {
      const p = Math.min(1, (now - start) / DURATION_MS);
      const eased = 1 - Math.pow(1 - p, 3);
      const v = from + (to - from) * eased;
      current.current = v;
      setShown(v);
      if (p < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }, [value]);

  return <>{(format ?? ((n) => Math.round(n).toLocaleString()))(shown)}</>;
}
