const VALID = new Set(['IHDR','PLTE','IDAT','IEND','tRNS','sRGB','gAMA','cHRM','pHYs','sBIT','bKGD','hIST']);
const SIGNATURE = [137,80,78,71,13,10,26,10];
export const MAX_INLINE_PNG_BYTES = 1024 * 1024;
export const MAX_INLINE_EDITION_BYTES = 2 * MAX_INLINE_PNG_BYTES;
export const MAX_INLINE_FIGURES = 4;
const reject = () => new Error('公开章内插图格式无效。');

export function inspectInlinePng(bytes, checkCrc) {
  if (bytes.length > MAX_INLINE_PNG_BYTES || !SIGNATURE.every((v,i)=>bytes[i]===v)) throw reject();
  const view = new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
  let width, height, count=0, data=false;
  for (let i=8;i<bytes.length;) {
    if (++count>4096 || i+12>bytes.length) throw reject();
    const size=view.getUint32(i), end=i+size+12;
    if (end>bytes.length) throw reject();
    const kind=String.fromCharCode(...bytes.subarray(i+4,i+8));
    if (!VALID.has(kind) || (checkCrc && checkCrc(bytes.subarray(i+4,end-4))!==view.getUint32(end-4))) throw reject();
    if (count===1) {
      if (kind!=='IHDR' || size!==13) throw reject();
      width=view.getUint32(i+8); height=view.getUint32(i+12);
      if (width<1 || height<1 || width>4096 || height>4096 || width*height>4_194_304) throw reject();
    } else if (kind==='IHDR') throw reject();
    if (kind==='IDAT' && size>0) data=true;
    if (kind==='IEND') {
      if (!data || size!==0 || end!==bytes.length) throw reject();
      return {width,height};
    }
    i=end;
  }
  throw reject();
}

export function validatedInlineFigure(raw, count) {
  if (raw===undefined) return {};
  if (!raw || typeof raw!=='object' || Array.isArray(raw) ||
      Object.keys(raw).length!==5 || !['paragraph','png','alt','caption','credit'].every(key=>Object.hasOwn(raw,key)) ||
      !Number.isSafeInteger(raw.paragraph) || raw.paragraph<1 || raw.paragraph>count ||
      typeof raw.png!=='string' || raw.png.length>Math.ceil(MAX_INLINE_PNG_BYTES/3)*4 ||
      raw.png.length%4!==0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(raw.png)) throw reject();
  const rawBytes=atob(raw.png);
  if (btoa(rawBytes)!==raw.png) throw reject();
  inspectInlinePng(Uint8Array.from(rawBytes,c=>c.charCodeAt(0)));
  for (const [name,max] of [['alt',300],['caption',600],['credit',300]]) {
    const value=raw[name];
    if (typeof value!=='string'||!value.trim()||value.length>max||
       /[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(value)) throw reject();
  }
  return {inline_figure:{paragraph:raw.paragraph,png:raw.png,alt:raw.alt.trim(),caption:raw.caption.trim(),credit:raw.credit.trim()}};
}

export const inlineFigureSource = figure => 'data:image/png;base64,'+figure.png;
