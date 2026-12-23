import { useStudio, type DraftImportOrigin } from '../state/store';

const originLabels: Record<DraftImportOrigin, string> = {
  'desktop-local': '桌面本地文件导入',
  'native-cleaned': '桌面原生清洗稿（未覆盖源文件）',
  'browser-demo': '浏览器演示载入（未读取本地源文件）',
  builtin: '内置示例',
  portable: '打开 Studio 草稿副本',
  authored: '在 Studio 新建（未从源文件读取）',
  unrecorded: '未记录载入方式',
};
const sourceKinds = new Map([['txt', 'TXT'], ['markdown', 'Markdown'], ['epub', 'EPUB'], ['studio', 'Studio 新建稿件']]);

export function StudioImportProvenance() {
  const { original, importOrigin } = useStudio();
  if (!original) return null;
  const rawEncoding = original.source_encoding;
  const encoding = typeof rawEncoding === 'string' && /^[a-zA-Z0-9][a-zA-Z0-9_ .:+-]{0,63}$/.test(rawEncoding) ? rawEncoding : null;
  const confidence = original.encoding_confidence;
  const measured = encoding && typeof confidence === 'number' && Number.isFinite(confidence) &&
    confidence >= 0 && confidence <= 1 ? new Intl.NumberFormat('zh-CN', { style: 'percent', maximumFractionDigits: 1 }).format(confidence) : null;
  return <details className="abf-hint">
    <summary>导入来源与编码</summary>
    <dl aria-label="当前稿件的导入记录">
      <dt>载入方式</dt><dd>{originLabels[importOrigin]}</dd>
      <dt>记录的稿件格式</dt><dd>{sourceKinds.get(original.source_kind) ?? '未记录或无法识别'}</dd>
      <dt>记录的原始编码</dt><dd>{encoding ?? '未提供'}</dd>
      {measured && <><dt>记录的编码识别置信度</dt><dd>{measured}</dd></>}
    </dl>
    <p>{importOrigin === 'desktop-local' ? '显示导入时的记录，不会重新读取源文件或确认其编码。'
      : importOrigin === 'portable' ? '原始格式和编码来自草稿副本的记录，未独立核验。'
      : '这些是载入的稿件记录，不等同于读取或核验真实源文件。'}</p>
  </details>;
}
