import type { StudioSampleOptions } from '../../types';

type Props = {
  value: StudioSampleOptions | null;
  chapterCount?: number;
  lang: string;
  onChange: (value: StudioSampleOptions | null) => void;
};

export function SampleExportSettings({ value, chapterCount, lang, onChange }: Props) {
  const copy = (en: string, zh: string) => lang === 'en' ? en : zh;
  const number = Number(value?.amount);
  const invalid = value !== null && (!/^[0-9]{1,8}$/.test(value.amount) ||
    (value.mode === 'percent' ? number < 1 || number > 99 :
      number < 1 || (chapterCount != null && chapterCount > 0 && number >= chapterCount)));
  return (
    <div className="field-group">
      <label className="field-label" htmlFor="set-sample-mode">{copy('Publication scope', '导出范围')}</label>
      <select id="set-sample-mode" className="field-input" value={value?.mode ?? 'full'} onChange={(event) => {
        const next = event.currentTarget.value;
        if (next === 'full') onChange(null);
        if (next === 'chapters' || next === 'percent') {
          onChange({ mode: next, amount: '', purchase_url: value?.purchase_url ?? null, public_synopsis: value?.public_synopsis ?? null });
        }
      }}>
        <option value="full">{copy('Full book', '整书')}</option>
        <option value="chapters">{copy('Trial: first chapters', '试读：前几章')}</option>
        <option value="percent">{copy('Trial: percentage of text', '试读：正文比例')}</option>
      </select>
      {value && <>
        <label className="field-label" htmlFor="set-sample-amount">{value.mode === 'percent'
          ? copy('Percentage (1–99)', '比例（1–99）')
          : copy('Number of opening chapters', '开头章节数')}</label>
        <input id="set-sample-amount" className="field-input" inputMode="numeric" maxLength={8}
          value={value.amount} aria-invalid={invalid} aria-describedby="set-sample-hint"
          onChange={(event) => onChange({ ...value, amount: event.currentTarget.value })} />
        <label className="field-label" htmlFor="set-sample-purchase">{copy('Purchase link (optional, HTTPS)', '购买链接（可选，HTTPS）')}</label>
        <input id="set-sample-purchase" className="field-input" inputMode="url" maxLength={2048}
          value={value.purchase_url ?? ''} onChange={(event) => onChange({ ...value, purchase_url: event.currentTarget.value })} />
        <label className="field-label" htmlFor="set-sample-synopsis">{copy('Public trial synopsis (optional)', '试读公开简介（可选）')}</label>
        <input id="set-sample-synopsis" className="field-input" maxLength={800}
          value={value.public_synopsis ?? ''} aria-describedby="set-sample-privacy"
          onChange={(event) => onChange({ ...value, public_synopsis: event.currentTarget.value })} />
        <p id="set-sample-privacy" style={{ marginTop: 6, fontSize: 11 }}>
          {copy('The trial keeps the title, author, language and existing rights statement. The full-book synopsis, subtitle, subject, publisher, date, series and ISBN are excluded. Anything entered here is included in the trial EPUB metadata.',
            '试读保留书名、作者、语言和原版权声明，不带入原书简介、副标题、主题、出版方、出版日期、丛书和 ISBN。这里填写的内容会写入试读 EPUB 的元数据。')}
        </p>
        <div id="set-sample-hint" role={invalid ? 'alert' : undefined} style={{ marginTop: 6, fontSize: 11 }}>
          {invalid
            ? copy('Enter a valid trial limit. Export is blocked until you fix it or explicitly select Full book.',
              '请填写有效的试读范围。修正前不会导出，也不会自动改为整书。')
            : copy('Exports a watermarked excerpt. A percentage uses complete paragraphs or other content blocks. Links are not opened.',
              '导出带标识的试读。按比例时只保留完整段落或内容块。不会打开购买链接。')}
        </div>
      </>}
    </div>
  );
}
