import type { BookAst, BuildOptions } from '../types';

export interface SnapshotInput {
  /** Stable identifier of the shared original source; never compare by title alone. */
  sourceId: string;
  label: string;
  ast: BookAst;
  /** Exact options to use for this side, including any historical template choices. */
  options: BuildOptions;
}
export type SnapshotRenderer = (ast: BookAst, options: BuildOptions) => Promise<string>;
export type PairState = 'empty' | 'unidentified' | 'mismatch' | 'ready';

export function compareInputs(before: SnapshotInput | null, after: SnapshotInput | null): PairState {
  if (!before || !after) return 'empty';
  if (!before.sourceId.trim() || !after.sourceId.trim()) return 'unidentified';
  return before.sourceId === after.sourceId ? 'ready' : 'mismatch';
}
export function clampRatio(ratio: number): number {
  return Number.isFinite(ratio) ? Math.round(Math.min(100, Math.max(0, ratio))) : 50;
}
export function wipeClip(ratio: number): string {
  return 'inset(0 ' + (100 - clampRatio(ratio)) + '% 0 0)';
}

const MAX_HTML = 3 * 1024 * 1024;
const MAX_NODES = 100_000;
const CSP = "default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'; script-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";
const TAGS = new Set('main header footer nav article section aside div span p h1 h2 h3 h4 h5 h6 br hr blockquote ul ol li dl dt dd strong b em i u s sub sup small ruby rb rt rp figure figcaption img pre code kbd samp mark table thead tbody tfoot tr td th caption colgroup col bdi bdo'.split(' '));
const DROP = new Set('base meta link title script iframe frame frameset object embed form input button select option textarea audio video source track svg math canvas template noscript portal'.split(' '));
const ATTRS = new Set('class id lang dir style title role alt width height colspan rowspan scope start reversed aria-label aria-hidden'.split(' '));
const RASTER = /^data:image\/(?:png|jpeg|gif|webp|avif);base64,[A-Za-z0-9+/=\s]+$/i;

/** Build an inert preview; callers must still use iframe sandbox="".
 * Parsing uses template contents so raw assets/links cannot load during cleanup.
 */
export function isolateSnapshotHtml(raw: string, language = 'zh-CN'): string {
  if (typeof raw !== 'string' || !raw.trim()) throw Error('没有可显示的快照。');
  if (raw.length > MAX_HTML) throw Error('快照超过 3 MB，请比较较短的书稿。');
  const template = document.createElement('template');
  template.innerHTML = raw;
  const display = document.createElement('div');
  const styles = document.createElement('div');
  let visited = 0;
  const append = (source: Node, parent: HTMLElement, depth: number): void => {
    if (++visited > MAX_NODES || depth > 160) throw Error('快照结构过大，无法安全预览。');
    if (source.nodeType === Node.TEXT_NODE) {
      parent.append(document.createTextNode(source.textContent ?? ''));
      return;
    }
    if (source.nodeType !== Node.ELEMENT_NODE) return;
    const element = source as Element;
    const name = element.localName;
    if (name === 'style') {
      const style = document.createElement('style');
      style.textContent = (element.textContent ?? '').replace(/<(?=\/style)/gi, '\\3c ');
      styles.append(style);
      return;
    }
    if (DROP.has(name)) return;
    if (!TAGS.has(name)) {
      for (const child of element.childNodes) append(child, parent, depth + 1);
      return;
    }
    const safe = document.createElement(name);
    for (const attribute of element.attributes) {
      if (ATTRS.has(attribute.name)) safe.setAttribute(attribute.name, attribute.value);
    }
    const src = name === 'img' ? element.getAttribute('src') : null;
    if (src && RASTER.test(src)) safe.setAttribute('src', src);
    parent.append(safe);
    for (const child of element.childNodes) append(child, safe, depth + 1);
  };
  for (const item of template.content.childNodes) append(item, display, 0);
  const lang = /^[a-z]{2,8}(?:-[a-z0-9]{1,8})*$/i.test(language) ? language : 'zh-CN';
  return '<!doctype html><html lang="' + lang + '"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="' + CSP +
    '"><meta name="referrer" content="no-referrer">' + styles.innerHTML + '</head><body>' + display.innerHTML + '</body></html>';
}
