import type { BookAst } from '../types';

export const snapshotMetadataFields = [
  { key: 'title', label: '书名' }, { key: 'author', label: '作者' }, { key: 'language', label: '语言' },
] as const;

export function StudioSnapshotMetadata({ before, after, beforeLabel, afterLabel }: {
  before: BookAst; after: BookAst; beforeLabel: string; afterLabel: string;
}) {
  const value = (text: string | null | undefined) =>
    text == null ? <em>未填写</em> : text === '' ? <em>空值</em> : <span style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{text}</span>;
  return <table>
    <caption>项目书目信息对比</caption>
    <thead><tr><th scope="col">字段</th><th scope="col">{beforeLabel}</th><th scope="col">{afterLabel}</th></tr></thead>
    <tbody>{snapshotMetadataFields.map(({ key, label }) => <tr key={key}>
      <th scope="row">{label}</th><td>{value(before[key])}</td><td>{value(after[key])}</td>
    </tr>)}</tbody>
  </table>;
}
