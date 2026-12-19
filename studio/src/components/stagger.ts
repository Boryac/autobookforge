import type { CSSProperties } from 'react';

/** 交错入场序号：`.view-pane.active .stagger-item` 按 `--i` 依次延迟 55ms。 */
export function stagger(index: number, style?: CSSProperties): CSSProperties {
  return { ['--i' as string]: index, ...style } as CSSProperties;
}
