// 字符级 LCS Diff —— 与 Rust 侧 diff_text 同语义（equal / insert / delete）。
// 纯函数，浏览器 mock 与单元测试共用；Tauri 环境改走 IPC。
import type { DiffPart } from '../types';

export function diffText(original: string, revised: string): DiffPart[] {
  const a = Array.from(original);
  const b = Array.from(revised);
  const n = a.length;
  const m = b.length;

  // LCS 长度表（自底向上）。
  const dp: number[][] = Array.from({ length: n + 1 }, () => new Array<number>(m + 1).fill(0));
  for (let i = n - 1; i >= 0; i--) {
    for (let j = m - 1; j >= 0; j--) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }

  // 回溯生成编辑脚本。
  const raw: Array<{ op: DiffPart['op']; ch: string }> = [];
  let i = 0;
  let j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      raw.push({ op: 'equal', ch: a[i] });
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      raw.push({ op: 'delete', ch: a[i] });
      i++;
    } else {
      raw.push({ op: 'insert', ch: b[j] });
      j++;
    }
  }
  while (i < n) raw.push({ op: 'delete', ch: a[i++] });
  while (j < m) raw.push({ op: 'insert', ch: b[j++] });

  // 合并相邻同类片段。
  const parts: DiffPart[] = [];
  for (const r of raw) {
    const last = parts[parts.length - 1];
    if (last && last.op === r.op) {
      last.text += r.ch;
    } else {
      parts.push({ op: r.op, text: r.ch });
    }
  }
  return parts;
}

/** Diff 统计：新增 / 删除字符数，用于校对台概要。 */
export function diffStats(parts: DiffPart[]): { insert: number; delete: number } {
  let insert = 0;
  let del = 0;
  for (const p of parts) {
    if (p.op === 'insert') insert += Array.from(p.text).length;
    else if (p.op === 'delete') del += Array.from(p.text).length;
  }
  return { insert, delete: del };
}
