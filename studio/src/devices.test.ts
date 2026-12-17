import { describe, expect, it } from 'vitest';
import { DEVICES, DEFAULT_TOGGLES, bodyFontSize, frameClasses, frameStyle } from './devices';

describe('devices 多端预设', () => {
  it('三种设备预设齐全', () => {
    const ids = DEVICES.map((d) => d.id);
    expect(ids).toContain('kindle');
    expect(ids).toContain('ipad');
    expect(ids).toContain('phone');
  });

  it('Kindle 开启灰度 + 衬线', () => {
    const kindle = DEVICES.find((d) => d.id === 'kindle')!;
    const cls = frameClasses(kindle, DEFAULT_TOGGLES);
    expect(cls).toContain('is-grayscale');
    expect(cls).toContain('is-serif');
    expect(cls).not.toContain('is-two-col');
  });

  it('iPad 双栏', () => {
    const ipad = DEVICES.find((d) => d.id === 'ipad')!;
    expect(frameClasses(ipad, DEFAULT_TOGGLES)).toContain('is-two-col');
    expect(frameStyle(ipad).width).toBe('1024px');
  });

  it('暗黑 / 超大字号开关叠加', () => {
    const phone = DEVICES.find((d) => d.id === 'phone')!;
    const cls = frameClasses(phone, { dark: true, largeFont: true });
    expect(cls).toContain('is-dark');
    expect(cls).toContain('is-large-font');
    expect(bodyFontSize(16, { dark: false, largeFont: true })).toBe(26);
    expect(bodyFontSize(16, DEFAULT_TOGGLES)).toBe(16);
  });
});
