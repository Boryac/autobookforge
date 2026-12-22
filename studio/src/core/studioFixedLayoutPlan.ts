import { studioStaticPngPixels } from './studioChapterWatermarks';

export const FXL_MANIFEST_MAX = 24 * 1024;
export const FXL_PNG_MAX = 4 * 1024 * 1024;
export const FXL_TOTAL_PNG = 12 * 1024 * 1024;
export const FXL_TOTAL_PIXELS = 24_000_000;
const name = /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.png(?![\s\S])/i;
const language = /^[A-Za-z]{2,3}(?:-[A-Za-z]{4})?(?:-[A-Za-z]{2}|-[0-9]{3})?(?![\s\S])/;
const pin = /^[a-f0-9]{64}(?![\s\S])/;
const device = /^(?:con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])(?:\.|$)/i;

type Box = { x: number; y: number; width: number; height: number };
type Ruby = { start: number; base: string; reading: string };
type Zone = { box: Box; text: string; ruby: Ruby[]; capacity: number; measured: number };
export type StudioFxlPage = { label: string; width: number; height: number; image: Box; captionBox: Box;
  png: string; sha256: string; alt: string; caption: string; captionCapacity: number; child?: Zone; parent?: Zone };
export type StudioFxlPlan = { title: string; language: string; pages: StudioFxlPage[] };
export type StudioFxlPng = { name: string; sha256: string; bytes: number; pixels: number };

function exact(obj: unknown, keys: readonly string[], extra: readonly string[] = []): obj is Record<string, unknown> {
  return !!obj && typeof obj === 'object' && !Array.isArray(obj) &&
    keys.every(key => Object.prototype.hasOwnProperty.call(obj, key)) &&
    Object.keys(obj).every(key => keys.includes(key) || extra.includes(key));
}

function text(value: unknown, limit: number): value is string {
  return typeof value === 'string' && !!value.trim() && [...value].length <= limit &&
    !/[\u0000-\u001f\u0085\u2028\u2029\ud800-\udfff\ufffe\uffff]/u.test(value);
}

function integer(value: unknown, min: number, max = Number.MAX_SAFE_INTEGER): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= min && value <= max;
}

function uniqueJson(bytes: ArrayBuffer): unknown {
  const input = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes), payload: unknown = JSON.parse(input);
  const stack: (Set<string> | null)[] = [], integers = new Set(['width', 'height', 'x', 'y', 'start']);
  for (const token of input.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const set = stack[stack.length - 1], field: string = JSON.parse(token[1]);
      if (!set || set.has(field) || (integers.has(field) &&
          !/^\s*-?(?:0|[1-9]\d*)(?=[\s,}])/.test(input.slice(token.index! + token[0].length)))) throw new Error();
      set.add(field);
    }
    if (stack.length > 8) throw new Error();
  }
  return payload;
}

function box(raw: unknown, width: number, height: number): Box | null {
  if (!exact(raw, ['x','y','width','height']) || !integer(raw.x,0,width) || !integer(raw.y,0,height) ||
      !integer(raw.width,32,width) || !integer(raw.height,32,height) || raw.x + raw.width > width ||
      raw.y + raw.height > height) return null;
  return { x: raw.x, y: raw.y, width: raw.width, height: raw.height };
}

function rubyRows(value: unknown, points: string[]): Ruby[] | null {
  if (!Array.isArray(value) || value.length < 1 || value.length > 8) return null;
  const rows: Ruby[] = [];
  let end = 0;
  for (const row of value as unknown[]) {
    if (!exact(row,['start','base','reading']) || !integer(row.start,end,points.length) || !text(row.base,12) ||
        !text(row.reading,40) || row.base !== row.base.trim() || row.reading !== row.reading.trim() ||
        /[\p{Cc}\p{Cf}\p{Cs}\p{Zl}\p{Zp}<>]/u.test(row.base + row.reading) ||
        points.slice(row.start,row.start + [...row.base].length).join('') !== row.base) return null;
    end = row.start + [...row.base].length;
    rows.push({ start: row.start, base: row.base, reading: row.reading });
  }
  return rows;
}

function zone(raw: unknown, width: number, height: number, caption: Box, child: boolean): Zone | null {
  if (!exact(raw,['box','text'],child ? ['ruby'] : []) || !text(raw.text,512)) return null;
  const shape = box(raw.box,width,height), points = [...raw.text];
  if (!shape || shape.y < caption.y + caption.height || shape.width < 120 || shape.height < 72) return null;
  const ruby = 'ruby' in raw ? rubyRows(raw.ruby,points) : [];
  if (!ruby) return null;
  const measured = points.length + ruby.reduce((total,row) => total + Math.max(0,Math.ceil([...row.reading].length / 2) - [...row.base].length),0);
  const capacity = Math.min(300,Math.floor((shape.width - 18) / 24) * Math.floor((shape.height - 40) / (ruby.length ? 32 : 24)));
  return measured <= capacity ? { box: shape, text: raw.text, ruby, measured, capacity } : null;
}

export function readStudioFxlPlan(bytes: ArrayBuffer): StudioFxlPlan | null {
  if (!bytes.byteLength || bytes.byteLength > FXL_MANIFEST_MAX) return null;
  try {
    const root = uniqueJson(bytes);
    if (!exact(root,['title','language','pages']) || !text(root.title,160) || typeof root.language !== 'string' ||
        !language.test(root.language) || !Array.isArray(root.pages) || root.pages.length < 1 || root.pages.length > 4) return null;
    const pages: StudioFxlPage[] = [], labels = new Set<string>();
    const images = new Map<string, { name: string; pin: string }>();
    for (const row of root.pages as unknown[]) {
      if (!exact(row,['label','width','height','image_box','caption_box','png','sha256','alt','caption'],['reading_zones']) ||
          !text(row.label,100) || labels.has(row.label) || !integer(row.width,240,2048) || !integer(row.height,240,2048) ||
          typeof row.png !== 'string' || !name.test(row.png) || device.test(row.png) ||
          typeof row.sha256 !== 'string' || !pin.test(row.sha256) || !text(row.alt,512) || !text(row.caption,512)) return null;
      const image = box(row.image_box,row.width,row.height), captionBox = box(row.caption_box,row.width,row.height);
      if (!image || !captionBox || captionBox.y < image.y + image.height || captionBox.width < 96 || captionBox.height < 48) return null;
      const captionCapacity = Math.min(300,Math.floor((captionBox.width - 16) / 24) * Math.floor((captionBox.height - 16) / 24));
      if ([...row.caption].length > captionCapacity) return null;
      const previous = images.get(row.png.toLowerCase());
      if (previous && (previous.name !== row.png || previous.pin !== row.sha256)) return null;
      images.set(row.png.toLowerCase(), { name: row.png, pin: row.sha256 });
      let reading: { child: Zone; parent: Zone } | undefined;
      if ('reading_zones' in row) {
        if (!exact(row.reading_zones,['child','parent'])) return null;
        const child = zone(row.reading_zones.child,row.width,row.height,captionBox,true);
        const parent = zone(row.reading_zones.parent,row.width,row.height,captionBox,false);
        if (!child || !parent) return null;
        const a = child.box, b = parent.box;
        if (a.y > b.y || (a.y === b.y && a.x >= b.x) ||
            (a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height)) return null;
        reading = { child,parent };
      }
      labels.add(row.label);
      pages.push({ label: row.label, width: row.width, height: row.height, image, captionBox, captionCapacity,
        png: row.png, sha256: row.sha256, alt: row.alt, caption: row.caption, ...reading });
    }
    return { title: root.title, language: root.language, pages };
  } catch { return null; }
}

export async function studioFxlSha256(bytes: ArrayBuffer) {
  const raw = await crypto.subtle.digest('SHA-256',bytes);
  return [...new Uint8Array(raw)].map(n => n.toString(16).padStart(2,'0')).join('');
}

export async function checkStudioFxlPng(plan: StudioFxlPlan, name: string, bytes: ArrayBuffer): Promise<StudioFxlPng | null> {
  const page = plan.pages.find(page => page.png === name);
  if (!page) return null;
  const pixels = studioStaticPngPixels(bytes,8192,12_000_000);
  if (!pixels || bytes.byteLength > FXL_PNG_MAX) return null;
  try {
    const sha256 = await studioFxlSha256(bytes);
    return sha256 === page.sha256 ? { name, sha256, bytes: bytes.byteLength, pixels } : null;
  } catch { return null; }
}

export function studioFxlTotals(plan: StudioFxlPlan, verified: readonly StudioFxlPng[]) {
  let bytes = 0, pixels = 0;
  for (const page of plan.pages) {
    const checked = verified.find(row => row.name === page.png && row.sha256 === page.sha256);
    if (!checked) return null;
    bytes += checked.bytes; pixels += checked.pixels; // repeated source counts once per authored page like the CLI
  }
  return bytes <= FXL_TOTAL_PNG && pixels <= FXL_TOTAL_PIXELS ? { bytes,pixels } : null;
}

export function buildStudioFxlCommand(manifestName: string, plan: StudioFxlPlan, verified: readonly StudioFxlPng[]) {
  if (!studioFxlTotals(plan,verified) || !/^[\p{L}\p{M}\p{N} ._'()-]{1,190}\.[jJ][sS][oO][nN](?![\s\S])/u.test(manifestName) ||
      manifestName.trim() !== manifestName || device.test(manifestName)) return null;
  return "autobookforge fixed-layout-edition './" + manifestName.replace(/'/g,"''") + "' --output './fixed-sample.epub'";
}
