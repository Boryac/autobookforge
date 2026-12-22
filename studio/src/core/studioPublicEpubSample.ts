export type PublicSampleChapter = { ordinal: string; title: string; paragraphs: string };
export type PublicSampleMetadata = { title: string; author: string; language: string; notice: string };

// Keep this list aligned with tools/repair_epub_primary_language.py. The CLI remains authoritative.
export const PUBLIC_SAMPLE_LANGUAGES = ('en en-US en-GB en-AU en-CA zh zh-Hans zh-Hant zh-CN zh-TW zh-HK ja ja-JP ko ko-KR ' +
  'fr fr-FR fr-CA de de-DE es es-ES es-MX it it-IT pt pt-PT pt-BR ar ru hi th vi id nl pl tr uk').split(' ');

function literal(value: string, limit: number) {
  return value.length > 0 && value.trim() === value && [...value].length <= limit &&
    !/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069\ud800-\udfff]/u.test(value);
}

export function preparePublicEpubSample(digest: string, chapters: PublicSampleChapter[], metadata: PublicSampleMetadata, editorialLabel?: string) {
  if (digest.length !== 64 || !/^[0-9a-f]+$/.test(digest) || chapters.length < 1 || chapters.length > 3 ||
      !PUBLIC_SAMPLE_LANGUAGES.includes(metadata.language) || !literal(metadata.title, 160) ||
      !literal(metadata.author, 160) || !literal(metadata.notice, 400) ||
      (editorialLabel !== undefined && !literal(editorialLabel, 64))) return null;

  const selected = [];
  let last = 0;
  for (const row of chapters) {
    const ordinal = Number(row.ordinal);
    const paragraphs = row.paragraphs.split('\n');
    if (!Number.isInteger(ordinal) || String(ordinal) !== row.ordinal || ordinal <= last || ordinal > 256 ||
        !literal(row.title, 160) || paragraphs.length > 8 || new Set(paragraphs).size !== paragraphs.length ||
        paragraphs.some(line => !literal(line, 4096))) return null;
    selected.push({ ordinal, title: row.title, paragraphs });
    last = ordinal;
  }

  const selection = JSON.stringify({ schema: 'autobookforge.epub-public-excerpt-selection.v1', chapters: selected }, null, 2);
  const publicInfo = JSON.stringify({
    schema: 'autobookforge.epub-public-sample.v1',
    title: metadata.title, author: metadata.author, language: metadata.language, notice: metadata.notice,
    ...(editorialLabel === undefined ? {} : { presentation: { style: 'editorial', sample_label: editorialLabel } }),
  }, null, 2);
  if (new TextEncoder().encode(selection).length > 64 * 1024) return null;
  return {
    selection, publicInfo,
    command: 'python tools/prepare_public_sample_epub.py preview book.epub public-selection.json sample-info.json --sha256 ' + digest,
  };
}
