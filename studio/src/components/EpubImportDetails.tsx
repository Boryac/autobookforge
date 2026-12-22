import type { BookAst } from '../types';

function label(title: string) {
  let text = '', units = 0;
  for (const char of title) {
    if (units++ === 80) return text + '…';
    text += char;
  }
  return text || '（未命名章节）';
}

export function EpubImportDetails({ book }: { book: BookAst }) {
  return <>
    <h3>EPUB 导入核对</h3>
    <p>《{label(book.title)}》· 已提取 {book.chapters.length} 章、{book.total_blocks} 个编辑块。</p>
    <p>这是转入编辑器的内容，不是原书的完整复制。原 EPUB 的图片、样式和链接关系不进入编辑稿；
      注释文字可能被提取，但注释跳转和对应关系不会保留。</p>
    <p>这里没有重新检查源书中实际有哪些素材或注释。核对下列章节后再应用，应用前不改动当前稿件。</p>
    <ol>{book.chapters.slice(0, 8).map((chapter, index) =>
      <li key={index}>{label(chapter.title)} · {chapter.blocks.length} 块</li>)}</ol>
    {book.chapters.length > 8 && <p>仅列出前 8 章。</p>}
  </>;
}
