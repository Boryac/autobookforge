import type { BookAst } from '../../types';
import { useStudio } from '../../state/store';

interface Anchor { chapter_id: string; chapter_index: number; block_index: number | null }
interface Evidence { anchor: Anchor; excerpt: string }
interface NamedCount { name: string; count: number; evidence: Evidence[] }
interface Marker { label: string; evidence: Evidence }
interface EventDayClaim {
  day: { year: number; month: number; day: number };
  anchor: Anchor;
  date_span: { start: number; end: number };
}
interface EventDateReview {
  valid_markers: number;
  invalid_markers: Anchor[];
  conflicts: { event_id: string; claims: EventDayClaim[] }[];
  truncated: boolean;
}

const dateBytes = new TextEncoder();
const dateMark = '\u3010\u4e8b\u4ef6\u65e5\u671f\u3011';
function eventDay(ast: BookAst, event: string, claim: EventDayClaim): string | null {
  const { anchor, day, date_span: span } = claim;
  if (!anchor || !day || !span || !Number.isInteger(anchor.chapter_index) || anchor.chapter_index < 0 ||
      anchor.block_index == null || !Number.isInteger(anchor.block_index) || anchor.block_index < 0) return null;
  const chapter = ast.chapters[anchor.chapter_index];
  if (!anchor.chapter_id || chapter?.id !== anchor.chapter_id ||
      ast.chapters.some((candidate, i) => i !== anchor.chapter_index && candidate.id === anchor.chapter_id)) return null;
  const block = chapter.blocks[anchor.block_index];
  if (block?.kind !== 'paragraph' || block.text.length > 160 || /[\r\n]/.test(block.text)) return null;
  const { year, month, day: number } = day;
  if (![year, month, number].every(Number.isInteger) || year < 1 || year > 9999 || month < 1 || month > 12 || number < 1) return null;
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  if (number > [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1]) return null;
  const date = [String(year).padStart(4, '0'), String(month).padStart(2, '0'), String(number).padStart(2, '0')].join('-');
  const bytes = dateBytes.encode(block.text);
  if (bytes.length > 160) return null;
  const pipe = block.text.indexOf('|');
  const head = block.text.slice(0, pipe).trimStart();
  const tail = block.text.slice(pipe + 1);
  const start = dateBytes.encode(block.text.slice(0, pipe + 1)).length + dateBytes.encode(tail.slice(0, tail.length - tail.trimStart().length)).length;
  return pipe >= 0 && head.startsWith(dateMark) && head.slice(dateMark.length).trim() === event &&
    tail.trim() === date && span.start === start && span.end === start + 10 ? date : null;
}

function AuthoredEventDates({ ast, review, english }: { ast: BookAst; review: EventDateReview; english: boolean }) {
  if (!Array.isArray(review.conflicts) || !Array.isArray(review.invalid_markers)) return null;
  const t = (zh: string, en: string) => english ? en : zh;
  let withheld = false;
  let partial = review.truncated === true || review.conflicts.length > 8;
  const rows = review.conflicts.slice(0, 8).flatMap(conflict => {
    if (!conflict || !/^[a-z][a-z0-9-]{0,47}$/.test(conflict.event_id) || !Array.isArray(conflict.claims)) {
      withheld = true; return [];
    }
    partial ||= conflict.claims.length > 12;
    const observed = new Set<string>();
    const claims = conflict.claims.slice(0, 12).flatMap(claim => {
      const date = claim && eventDay(ast, conflict.event_id, claim);
      if (!date || observed.has(date)) { withheld = true; return []; }
      observed.add(date);
      return [{ date, claim }];
    });
    if (claims.length < 2) { withheld = true; return []; }
    return [{ id: conflict.event_id, claims }];
  });
  const title = t('\u4f5c\u8005\u58f0\u660e\u7684\u4e8b\u4ef6\u65e5\u671f', 'Authored event dates');
  return <section aria-label={title}>
    <h4>{title}</h4>
    <p>{t('\u4ec5\u5bf9\u6bd4\u4f5c\u8005\u586b\u5199\u7684\u65e5\u671f\uff0c\u4e0d\u63a8\u65ad\u65f6\u5e8f\u3002', 'Compares only explicitly declared dates, not inferred chronology.')}</p>
    <p>{t('\u62a5\u544a\u7684\u65e0\u6548\u58f0\u660e\uff1a', 'Malformed declarations reported: ')}{review.invalid_markers.length}</p>
    {partial && <p>{t('\u672c\u6b21\u4ec5\u663e\u793a\u90e8\u5206\u7ed3\u679c\u3002', 'This review is partial; more declarations or results may exist.')}</p>}
    {withheld && <p>{t('\u90e8\u5206\u51b2\u7a81\u65e0\u6cd5\u4e0e\u5f53\u524d\u8349\u7a3f\u6838\u5bf9\uff0c\u5df2\u9690\u85cf\u3002', 'Some conflict evidence could not be verified in this draft and is not shown.')}</p>}
    {rows.map(({ id, claims }, i) => <div key={i}>
      <strong>{id}</strong>
      <ul>{claims.map(({ date, claim }) => <li key={date}>
        <time dateTime={date}>{date}</time>{' / '}{t('\u7ae0\u8282', 'Chapter')} {claim.anchor.chapter_index + 1}
        {' / '}{t('\u5185\u5bb9\u5757', 'block')} {claim.anchor.block_index! + 1}
        {' / '}{t('\u5757\u5185 UTF-8 \u5b57\u8282', 'block UTF-8 bytes')} [{claim.date_span.start}, {claim.date_span.end})
      </li>)}</ul>
    </div>)}
  </section>;
}

export interface EditorialSignals {
  characters: NamedCount[];
  cooccurrences: { first: string; second: string; count: number; evidence: Evidence[] }[];
  timeline: Marker[];
  event_dates?: EventDateReview | null;
  scenes: Marker[];
  foreshadowing: { label: string; setups: Evidence[]; payoffs: Evidence[] }[];
  terms: { preferred: string; variants: { value: string; count: number; evidence: Evidence[] }[] }[];
  watch_hits: NamedCount[];
  structure: { kind: string; anchor: Anchor; rationale: string }[];
  mood: { chapter_index: number; positive: number; negative: number }[];
}
export interface MarketingSignals {
  title_candidates: string[];
  description_candidates: string[];
  selling_points: string[];
  audience_profile: string;
  channel_suggestions: string[];
  basis: string;
}

export function EditorialInsights({ editorial, marketing }: { editorial?: EditorialSignals; marketing?: MarketingSignals }) {
  const { ast, lang, setLayout, setView } = useStudio();
  if (!ast || (!editorial && !marketing)) return null;
  const t = (zh: string, en: string) => lang === 'en' ? en : zh;
  // Overview only mounts these signals for its exact, still-current BI snapshot.
  const subject = ast.subject?.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '') ?? '';
  let shownSubject = '';
  let subjectCount = 0;
  for (const char of subject) {
    if (subjectCount++ === 160) { shownSubject += '\u2026'; break; }
    shownSubject += char;
  }
  function source(anchor: Anchor, excerpt: string) {
    const index = ast!.chapters.findIndex(chapter => chapter.id === anchor.chapter_id);
    return <>{excerpt && <span> · {excerpt}</span>} {index >= 0 && <button className="btn-secondary" onClick={event => {
      setLayout({ chapterIdx: index });
      setView('layout', event.currentTarget);
    }}>{t('打开章节', 'Open chapter')} {index + 1}{anchor.block_index != null ? ` · ${t('段落', 'block')} ${anchor.block_index + 1}` : ''}</button>}</>;
  }
  const markerList = (items: Marker[]) => items.slice(0, 8).map((row, i) => <li key={i}>{row.label}{source(row.evidence.anchor, row.evidence.excerpt)}</li>);
  return (
    <div style={{ marginTop: 12 }}>
      {editorial && (
        <details style={{ marginBottom: 8 }}>
          <summary>{t('查看编辑线索', 'Review editorial signals')}</summary>
          <p>{t('仅根据书稿中的标记和词语统计，不自动断定人物关系或修改原文。', 'Based on manuscript markers and lexical counts; no inferred relationships or edits are applied.')}</p>
          {editorial.characters.length > 0 && <><h4>{t('人物提及', 'Character mentions')}</h4><ul>{editorial.characters.slice(0, 8).map(row => <li key={row.name}>{row.name} · {row.count}{row.evidence[0] && source(row.evidence[0].anchor, row.evidence[0].excerpt)}</li>)}</ul></>}
          {editorial.cooccurrences.length > 0 && <><h4>{t('同段出现（不代表人物关系）', 'Same-block co-occurrence, not a relationship')}</h4><ul>{editorial.cooccurrences.slice(0, 8).map((row, i) => <li key={i}>{row.first} / {row.second} · {row.count}{row.evidence[0] && source(row.evidence[0].anchor, row.evidence[0].excerpt)}</li>)}</ul></>}
          {editorial.timeline.length > 0 && <><h4>{t('时间线标记', 'Timeline markers')}</h4><ul>{markerList(editorial.timeline)}</ul></>}
          {editorial.event_dates && <AuthoredEventDates ast={ast} review={editorial.event_dates} english={lang === 'en'} />}
          {editorial.scenes.length > 0 && <><h4>{t('场景标记', 'Scene markers')}</h4><ul>{markerList(editorial.scenes)}</ul></>}
          {editorial.foreshadowing.length > 0 && <><h4>{t('伏笔与回收', 'Setup and payoff markers')}</h4><ul>{editorial.foreshadowing.slice(0, 8).map(row => <li key={row.label}>{row.label} · {t('伏笔', 'Setups')} {row.setups.length} / {t('回收', 'Payoffs')} {row.payoffs.length}{[...row.setups, ...row.payoffs].slice(0, 3).map((item, i) => <div key={i}>{source(item.anchor, item.excerpt)}</div>)}</li>)}</ul></>}
          {editorial.terms.length > 0 && <><h4>{t('术语变体', 'Term variants')}</h4><ul>{editorial.terms.slice(0, 8).map(term => <li key={term.preferred}>{term.preferred}{term.variants.slice(0, 5).map(v => <div key={v.value}>{v.value} · {v.count}{v.evidence[0] && source(v.evidence[0].anchor, v.evidence[0].excerpt)}</div>)}</li>)}</ul></>}
          {editorial.watch_hits.length > 0 && <><h4>{t('关注词匹配', 'Watch-list matches')}</h4><ul>{editorial.watch_hits.slice(0, 8).map(row => <li key={row.name}>{row.name} · {row.count}{row.evidence[0] && source(row.evidence[0].anchor, row.evidence[0].excerpt)}</li>)}</ul></>}
          {editorial.structure.length > 0 && <><h4>{t('结构建议', 'Structural suggestions')}</h4><ul>{editorial.structure.slice(0, 8).map((row, i) => <li key={i}>{source(row.anchor, row.rationale)}</li>)}</ul></>}
          {editorial.mood.length > 0 && <><h4>{t('情绪词计数（正向 / 负向）', 'Mood lexicon counts (positive / negative)')}</h4><ul>{editorial.mood.slice(0, 12).map(row => <li key={row.chapter_index}>{t('章节', 'Chapter')} {row.chapter_index + 1} · {row.positive} / {row.negative}</li>)}</ul></>}
        </details>
      )}
      {marketing && (
        <details>
          <summary>{t('查看宣传文案草案', 'Review marketing draft')}</summary>
          <p>{marketing.basis}</p>
          {(marketing.audience_profile || marketing.channel_suggestions.length > 0) && <>
            <p>{shownSubject ? <>{t('作者填写的主题：', 'Authored subject: ')}{shownSubject}</>
              : t('未填写主题，以下是通用建议。', 'No authored subject; these are general suggestions.')}</p>
            <p>{t('读者与投放渠道仅为编辑假设，不代表读者数据或平台审核结果。',
              'Audience and channel suggestions are editorial hypotheses, not readership data or platform approval.')}</p>
          </>}
          {([
            [t('标题候选', 'Titles'), marketing.title_candidates],
            [t('简介候选', 'Descriptions'), marketing.description_candidates],
            [t('卖点', 'Selling points'), marketing.selling_points],
            [t('平台建议', 'Suggested channels'), marketing.channel_suggestions],
          ] as const).map(([name, items]) => items.length > 0 && <section key={name}><h4>{name}</h4><ul>{items.slice(0, 8).map((item, i) => <li key={i}>{item}</li>)}</ul></section>)}
          {marketing.audience_profile && <p>{t('读者定位：', 'Audience: ')}{marketing.audience_profile}</p>}
        </details>
      )}
    </div>
  );
}
