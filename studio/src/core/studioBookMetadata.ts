import type { BookMetadataEdit } from '../state/store';

export type StudioBookMetadataFields = { title: string; author: string; language: string };

export function validateStudioBookMetadata(input: StudioBookMetadataFields): BookMetadataEdit {
  const title = input.title.trim(), author = input.author.trim(), lang = input.language.trim();
  if (!title || title.length > 240 || /[\u0000-\u001f\u007f]/.test(title))
    throw new Error('请输入 1–240 个字符的书名，不要使用控制字符。');
  if (author.length > 160 || /[\u0000-\u001f\u007f]/.test(author))
    throw new Error('作者署名最多 160 个字符，不要使用控制字符。');
  let language: string | undefined;
  if (lang) {
    try {
      if (lang.length > 35) throw new Error();
      language = Intl.getCanonicalLocales(lang)[0];
      if (!language || language.length > 35) throw new Error();
    } catch {
      throw new Error('请输入有效的语言标签，例如 zh-CN 或 en-US；也可以留空。');
    }
  }
  return { title, author: author || undefined, language };
}
