import { closedCodeExampleFences } from './authoredCodeExampleManifest';

export const RESEARCH_FOLIO_STYLES = ['literary', 'researchfolio'] as const;
export type ResearchFolioStyle = typeof RESEARCH_FOLIO_STYLES[number];
export type ResearchArticle = { chapter_index: number; heading: string; byline: string; abstract: string; keywords?: string };
export type ResearchFolioChoice = { chapterIndex: number; includeKeywords: boolean };
const limit = 32 * 1024;
const literal = (value: string, max: number) => !!value && !/^\p{White_Space}|\p{White_Space}$/u.test(value) &&
  !/[\p{C}\u2028\u2029]/u.test(value) && [...value].length <= max;
const blank = (value: string) => /^[\p{White_Space}\u001c-\u001f]*$/u.test(value);

export function researchArticle(chapterRows: readonly string[], outerTitle: string, chapter: number, includeKeywords: boolean): ResearchArticle | null {
  if (!Number.isSafeInteger(chapter) || chapter < 0 || chapterRows.length < (includeKeywords ? 5 : 4)) return null;
  const [heading, byline, abstract, keywords] = chapterRows;
  if (heading === outerTitle || !literal(heading, 160) || !literal(byline, 160) || !literal(abstract, 1400) ||
      (includeKeywords && !literal(keywords, 320))) return null;
  return { chapter_index: chapter, heading, byline, abstract, ...(includeKeywords ? { keywords } : {}) };
}
const positions = (article: ResearchArticle) => [article.heading, article.byline, article.abstract,
  ...(article.keywords === undefined ? [] : [article.keywords])];

export function encodeResearchFolio(titles: readonly string[], chapters: readonly string[][], physicalRows: readonly string[],
  choices: readonly ResearchFolioChoice[]) {
  if (choices.length < 1 || choices.length > 8 || new Set(choices.map(choice => choice.chapterIndex)).size !== choices.length) return null;
  const selected: ResearchArticle[] = [];
  const wanted = new Map<string, { from: number; to: number } | null>(), endpoints = new Set<string>();
  for (const row of [...choices].sort((a, b) => a.chapterIndex - b.chapterIndex)) {
    const chapter = chapters[row.chapterIndex], title = titles[row.chapterIndex];
    const article = chapter && title ? researchArticle(chapter, title, row.chapterIndex, row.includeKeywords) : null;
    if (!article) return null;
    const expected = positions(article), key = JSON.stringify(expected);
    if (wanted.has(key)) return null;
    wanted.set(key, null); endpoints.add(expected[expected.length - 1]); selected.push(article);
  }
  const window: { index: number; line: string }[] = [];
  const fences = closedCodeExampleFences(physicalRows);
  for (let index = 0; index < physicalRows.length; index++) {
    const line = physicalRows[index];
    if (blank(line)) continue;
    if (window.length === 4) window.shift();
    window.push({ index, line });
    if (!endpoints.has(line)) continue;
    for (const size of [3, 4]) {
      if (window.length < size) continue;
      const candidate = window.slice(-size), key = JSON.stringify(candidate.map(row => row.line));
      if (!wanted.has(key)) continue;
      const first = candidate[0].index;
      if (wanted.get(key) || fences.some(fence => fence.start <= index && fence.end >= first)) return null;
      wanted.set(key, { from: first, to: index });
    }
  }
  const spans = [...wanted.values()].filter((span): span is { from: number; to: number } => span !== null).sort((a, b) => a.from - b.from);
  if (spans.length !== selected.length || spans.some((span, i) => i > 0 && spans[i - 1].to >= span.from)) return null;
  const json = JSON.stringify({ articles: selected }, null, 2) + '\n';
  return new TextEncoder().encode(json).byteLength <= limit ? { json, articles: selected } : null;
}
