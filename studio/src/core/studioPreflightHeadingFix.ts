import type { BlockDto, BookAst } from '../types';

export type PreflightHeadingTarget = { chapterId: string; blockIndex: number; original: BlockDto };
export const needsHeadingLevelCorrection = (block: BlockDto) =>
  block.kind === 'heading' && ((block.level ?? 0) === 0 || (block.level ?? 0) > 6);

export function correctPreflightHeadingLevel(ast: BookAst, target: PreflightHeadingTarget, level: number): BookAst | null {
  if (!Number.isInteger(level) || level < 1 || level > 6 || !target.chapterId.trim() ||
      !Number.isSafeInteger(target.blockIndex) || target.blockIndex < 0 || !needsHeadingLevelCorrection(target.original) ||
      ast.chapters.length > 10_000) return null;
  const index=ast.chapters.findIndex(chapter=>chapter.id===target.chapterId);
  if(index<0||ast.chapters.some((chapter,i)=>i!==index&&chapter.id===target.chapterId))return null;
  const chapter=ast.chapters[index];
  if(chapter.blocks[target.blockIndex]!==target.original)return null;
  const blocks=chapter.blocks.slice(),chapters=ast.chapters.slice();
  blocks[target.blockIndex]={...target.original,level};
  chapters[index]={...chapter,blocks};
  return {...ast,chapters};
}
