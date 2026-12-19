// 文本坐标工具：与引擎契约一致，补丁偏移是 UTF-8 字节；前端展示与 mock 改写时换算为 UTF-16 下标。
const encoder = new TextEncoder();

/** UTF-16 下标 → UTF-8 字节偏移。 */
export function byteOffset(text: string, utf16Index: number): number {
  return encoder.encode(text.slice(0, utf16Index)).length;
}

/** 文本的 UTF-8 字节长度。 */
export function byteLength(text: string): number {
  return encoder.encode(text).length;
}

/** UTF-8 字节偏移 → UTF-16 下标（落在码点边界上；越界时钳制到文本末尾）。 */
export function charIndex(text: string, byteAt: number): number {
  let bytes = 0;
  let i = 0;
  for (const ch of text) {
    if (bytes >= byteAt) return i;
    const cp = ch.codePointAt(0) ?? 0;
    bytes += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
    i += ch.length;
  }
  return i;
}
