// 多端仿真预设：基于现代 WebView 的 CSS 仿真（非真机渲染）。
// 组合逻辑保持为纯函数，便于单元测试。

export interface DevicePreset {
  id: string;
  name: string;
  /** 逻辑宽度（px）。 */
  width: number;
  /** 单/双栏。 */
  columns: 1 | 2;
  /** 墨水屏灰度。 */
  grayscale: boolean;
  /** 强制衬线字体（电子墨水平板观感）。 */
  serif: boolean;
  /** 设备说明。 */
  note: string;
}

export const DEVICES: DevicePreset[] = [
  { id: 'kindle', name: 'Kindle 墨水屏', width: 600, columns: 1, grayscale: true, serif: true, note: '16 级灰度 / 衬线 / 两端对齐' },
  { id: 'ipad', name: 'iPad 双栏', width: 1024, columns: 2, grayscale: false, serif: false, note: '横向双栏 / 阅读器分栏' },
  { id: 'phone', name: '手机窄屏', width: 375, columns: 1, grayscale: false, serif: false, note: '单栏小屏 / 大行距' },
];

export interface ViewToggles {
  dark: boolean;
  largeFont: boolean;
}

export const DEFAULT_TOGGLES: ViewToggles = { dark: false, largeFont: false };

/** 生成预览容器的 className 与内联样式。 */
export function frameClasses(device: DevicePreset, toggles: ViewToggles): string {
  const cls = ['abf-frame', `abf-${device.id}`];
  if (device.grayscale) cls.push('is-grayscale');
  if (device.serif) cls.push('is-serif');
  if (device.columns === 2) cls.push('is-two-col');
  if (toggles.dark) cls.push('is-dark');
  if (toggles.largeFont) cls.push('is-large-font');
  return cls.join(' ');
}

export function frameStyle(device: DevicePreset): Record<string, string> {
  return { width: `${device.width}px`, maxWidth: '100%' };
}

/** 正文字号（px），「超大字号」提升 1.6 倍。 */
export function bodyFontSize(base: number, toggles: ViewToggles): number {
  return toggles.largeFont ? Math.round(base * 1.6) : base;
}
