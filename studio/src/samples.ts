// 内置示例书稿清单：与 abf-studio-core 的 `SAMPLES` 表一致（正文随 Studio 二进制内嵌，
// 经 `ingest_sample` 导入；浏览器 mock 模式返回同构样例）。
export interface SampleInfo {
  id: string;
  title: string;
  author: string;
}

export const SAMPLES: SampleInfo[] = [
  { id: 'shanhai', title: '山海异闻录', author: '青梧' },
  { id: 'fanren', title: '凡人小传', author: '沈遇' },
  { id: 'shici', title: '山行小集', author: '临溪' },
  { id: 'kewen', title: '山行讲义', author: '讲义编写组' },
];
