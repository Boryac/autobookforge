import type { BookAst, BuildOptions } from '../types';

const persistedFields = ['preset', 'category', 'template', 'base_font_size', 'vertical', 'enable_ruby', 'enable_bilingual', 'palette', 'colophon', 'title_page'] as const;
export type StoredDraftStyle = Pick<BuildOptions, typeof persistedFields[number]>;
export interface StudioDraft {
  format: 'autobookforge.studio-draft';
  version: 1;
  manuscript: BookAst;
  style: StoredDraftStyle;
}

export function isStudioDraftPath(path: string): boolean {
  return /\.abfstudio$/i.test(path.trim());
}

/** The style subset never contains filesystem paths or export destinations. */
export function styleForDraft(current: StoredDraftStyle): StoredDraftStyle {
  return {
    preset: current.preset,
    category: current.category,
    template: current.template ?? null,
    base_font_size: current.base_font_size,
    vertical: current.vertical,
    enable_ruby: current.enable_ruby,
    enable_bilingual: current.enable_bilingual,
    palette: current.palette,
    colophon: current.colophon ?? false,
    title_page: current.title_page ?? null,
  };
}
