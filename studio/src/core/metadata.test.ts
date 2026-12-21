import { describe, expect, it } from 'vitest';
import type { BookAst } from '../types';
import { applyMetadata, metadataDraft, metadataIssues, tomlString } from './metadata';

const source: BookAst = { title: 'Original', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };

describe('metadata editor draft', () => {
  it('keeps source immutable, applies supported fields, and preserves the original body reference', () => {
    const draft = { ...metadataDraft(source), title: ' Edited ', author: ' Publisher ', rights: '© Owner', language: 'zh-CN', isbn: '978-0-306-40615-7', publish_date: '2024-02-29' };
    expect(metadataIssues(draft)).toEqual([]);
    const next = applyMetadata(source, draft);
    expect(next).toMatchObject({ title: 'Edited', author: 'Publisher', rights: '© Owner', language: 'zh-CN' });
    expect(source.title).toBe('Original');
    expect(source.rights).toBeUndefined();
    expect(next.chapters).toBe(source.chapters);
  });
  it('separates publication warnings from malformed identifiers and dates', () => {
    const draft = { ...metadataDraft(source), title: ' ', isbn: '978-0-306-40615-6', publish_date: '2025-02-29', language: '中文' };
    const issues = metadataIssues(draft);
    expect(issues.filter(issue => issue.level === 'error').map(issue => issue.field)).toEqual(['title', 'isbn', 'publish_date', 'language']);
    expect(issues.filter(issue => issue.level === 'warning').map(issue => issue.field)).toEqual(['author', 'rights']);
    expect(() => applyMetadata(source, draft)).toThrow();
    expect(metadataIssues({ ...draft, isbn: '0-8044-2957-X' }).some(issue => issue.field === 'isbn')).toBe(false);
  });
  it('escapes rights text and paths for the Bookfile preview', () => {
    expect(tomlString('第一行\n"第二行" C:\\书')).toBe('"第一行\\n\\"第二行\\" C:\\\\书"');
  });
});
