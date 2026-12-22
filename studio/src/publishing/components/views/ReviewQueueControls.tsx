import { useId, useRef, useState, type KeyboardEvent } from 'react';
import {
  addExactException, ALLOWLIST_STORAGE_KEY, CATEGORY_OPTIONS, entryKey, exactAllowlistEntry,
  readAllowlist, STATUS_OPTIONS, visibleReviewQueue,
  type AllowlistEntry, type QueueFilter, type ReviewQueueItem,
} from '../../core/reviewQueue';

interface Props {
  items: readonly ReviewQueueItem[];
  activeId: number | null;
  onSelect: (id: number) => void;
  locale?: 'zh' | 'en';
}

const COPY = {
  zh: {
    heading: '修订队列', category: '问题类别', status: '审阅状态',
    allCategories: '全部类别', allStatuses: '全部状态',
    projected: '类别按本地引擎的规则字段归类；无法识别的归入「其他」。',
    device: '允许列表仅保存在此设备的应用/浏览器配置中，记录精确匹配的短文本。它只隐藏队列中待审的匹配项，不改书稿或审阅决定。',
    storageUnavailable: '本地存储不可用或原有数据无法读取，此窗口内的改动不会保存。',
    showAllowed: '显示已列入允许列表的待审项',
    count: '条可见', empty: '没有符合条件的修订。',
    strip: '删除片段', add: '加入允许列表', added: '已加入允许列表。',
    removed: '已移除匹配规则。', capacity: '允许列表已满，请先移除条目。',
    managed: '管理允许列表', remove: '移除', noEntries: '允许列表为空。',
    matched: '匹配允许列表', shortcut: '聚焦到该项的「加入白名单」按钮后，可按 W 或直接激活按钮。',
    categoryNames: { spelling: '错字', punctuation: '标点', terminology: '术语', consistency: '一致性', format: '格式', other: '其他' },
    statusNames: { Proposed: '待审', Approved: '已采纳', Rejected: '已驳回' },
    ruleNames: {
      idiom_typo: '成语 / 固定搭配', repeated_character: '叠字', repeated_word: '叠词',
      repeated_punctuation: '重复标点', canonical_term: '规范术语', mojibake_repair: '乱码修复',
      unicode_nfc: 'Unicode NFC', invisible_control: '不可见字符', other: '其他',
    },
  },
  en: {
    heading: 'Revision queue', category: 'Issue category', status: 'Review status',
    allCategories: 'All categories', allStatuses: 'All statuses',
    projected: 'Categories are mapped from local engine rules. Unrecognized rules are listed as Other.',
    device: 'The allowlist stores exact short excerpts in this app/browser profile on this device. It only hides matching pending rows; it does not change the manuscript or review decisions.',
    storageUnavailable: 'Local storage is unavailable or unreadable. Changes in this window will not be saved.',
    showAllowed: 'Show allowlisted pending items',
    count: 'visible', empty: 'No revisions match these filters.',
    strip: 'Remove text', add: 'Add to allowlist', added: 'Added to allowlist.',
    removed: 'Removed the exact-match rule.', capacity: 'The allowlist is full. Remove an entry first.',
    managed: 'Manage allowlist', remove: 'Remove', noEntries: 'The allowlist is empty.',
    matched: 'On allowlist', shortcut: 'On the row\'s Add to allowlist button, press W or activate the button normally.',
    categoryNames: { spelling: 'Spelling', punctuation: 'Punctuation', terminology: 'Terminology', consistency: 'Consistency', format: 'Formatting', other: 'Other' },
    statusNames: { Proposed: 'Pending', Approved: 'Accepted', Rejected: 'Rejected' },
    ruleNames: {
      idiom_typo: 'Idiom / collocation', repeated_character: 'Repeated character', repeated_word: 'Repeated word',
      repeated_punctuation: 'Repeated punctuation', canonical_term: 'Canonical term', mojibake_repair: 'Encoding repair',
      unicode_nfc: 'Unicode NFC', invisible_control: 'Invisible character', other: 'Other',
    },
  },
};

const stack = { display: 'grid', gap: 9, minWidth: 0 };
const pair = { display: 'flex', flexWrap: 'wrap' as const, gap: 8, justifyContent: 'space-between', alignItems: 'baseline' };
const small = { fontSize: 12, overflowWrap: 'anywhere' as const };

function loadState(): { entries: readonly AllowlistEntry[]; durable: boolean } {
  try {
    return { entries: readAllowlist(window.localStorage.getItem(ALLOWLIST_STORAGE_KEY)), durable: true };
  } catch {
    return { entries: [], durable: false };
  }
}

export function ReviewQueueControls({ items, activeId, onSelect, locale = 'zh' }: Props) {
  const t = COPY[locale];
  const title = useId();
  const filterFocus = useRef<HTMLSelectElement>(null);
  const [filter, setFilter] = useState<QueueFilter>({ category: 'all', status: 'all', showAllowlisted: false });
  const [storage, setStorage] = useState(loadState);
  const [notice, setNotice] = useState('');
  const rows = visibleReviewQueue(items, filter, storage.entries);

  function commit(entries: readonly AllowlistEntry[]) {
    let durable = storage.durable;
    if (durable) {
      try {
        window.localStorage.setItem(ALLOWLIST_STORAGE_KEY, JSON.stringify(entries));
      } catch {
        durable = false;
      }
    }
    setStorage({ entries, durable });
  }

  function allow(row: ReviewQueueItem, button: HTMLButtonElement) {
    const entry = exactAllowlistEntry(row);
    if (!entry) return;
    try {
      const next = addExactException(storage.entries, entry);
      if (next === storage.entries) return;
      commit(next);
      const rowControl = button.previousElementSibling;
      if (filter.showAllowlisted && rowControl instanceof HTMLButtonElement) rowControl.focus();
      else filterFocus.current?.focus();
      setNotice(t.added);
    } catch {
      setNotice(t.capacity);
    }
  }

  function addOnKeyboard(event: KeyboardEvent<HTMLButtonElement>, item: ReviewQueueItem) {
    if (event.target !== event.currentTarget || document.activeElement !== event.currentTarget ||
      event.defaultPrevented || event.repeat || event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229 ||
      event.metaKey || event.altKey || event.ctrlKey || event.shiftKey || event.key !== 'w') return;
    event.preventDefault();
    allow(item, event.currentTarget);
  }

  return (
    <section aria-labelledby={title} style={stack}>
      <h2 className="field-label" id={title}>{t.heading}</h2>
      <div style={pair}>
        <label className="field-group" style={{ flex: '1 1 110px' }}>
          <span className="field-label">{t.category}</span>
          <select className="field-input" value={filter.category} ref={filterFocus}
            onChange={(e) => setFilter({ ...filter, category: e.target.value as QueueFilter['category'] })}>
            <option value="all">{t.allCategories}</option>
            {CATEGORY_OPTIONS.map((category) => <option key={category} value={category}>{t.categoryNames[category]}</option>)}
          </select>
        </label>
        <label className="field-group" style={{ flex: '1 1 105px' }}>
          <span className="field-label">{t.status}</span>
          <select className="field-input" value={filter.status}
            onChange={(e) => setFilter({ ...filter, status: e.target.value as QueueFilter['status'] })}>
            <option value="all">{t.allStatuses}</option>
            {STATUS_OPTIONS.map((status) => <option key={status} value={status}>{t.statusNames[status]}</option>)}
          </select>
        </label>
      </div>
      <p style={small}>{t.projected}</p>
      <label style={small}><input type="checkbox" checked={filter.showAllowlisted}
        onChange={(e) => setFilter({ ...filter, showAllowlisted: e.target.checked })} /> {t.showAllowed}</label>
      <div role="status" aria-live="polite" style={small}>
        {rows.length} / {items.length} {t.count}{notice ? ' · ' + notice : ''}
      </div>
      {!rows.length && <p style={small}>{t.empty}</p>}
      <ul style={{ ...stack, listStyle: 'none', padding: 0, margin: 0 }} data-queue-list>
        {rows.map(({ item, categories, allowlisted }) => (
          <li key={item.id}>
            <button type="button" aria-pressed={item.id === activeId}
              className={'diff-queue-item' + (item.id === activeId ? ' active' : '') +
                (item.status === 'Proposed' ? '' : ' resolved')}
              style={{ width: '100%', textAlign: 'left' }} onClick={() => onSelect(item.id)}>
              <span style={pair}><span>{item.ch} · {item.patch.block_index + 1}</span>
                <span>{t.statusNames[item.status]}</span></span>
              <span style={{ display: 'block', ...small }}>{item.from} → {item.to ?? t.strip}</span>
              <span style={small}>
                {categories.map((category) => t.categoryNames[category]).join(' / ')} · {item.patch.level}
                {allowlisted ? ' · ' + t.matched : ''}
              </span>
            </button>
            {!allowlisted && exactAllowlistEntry(item) && <button className="btn-secondary" type="button"
              aria-label={`${t.add}: ${item.ch} · ${item.patch.block_index + 1}`} aria-keyshortcuts="W"
              onKeyDown={(event) => addOnKeyboard(event, item)}
              onClick={(event) => allow(item, event.currentTarget)}>{t.add}</button>}
          </li>
        ))}
      </ul>
      <details className="glass-card" style={{ padding: 10 }}>
        <summary>{t.managed} ({storage.entries.length})</summary>
        <p style={small}>{t.device}</p>
        <p style={small}>{t.shortcut}</p>
        {!storage.durable && <p role="alert" style={small}>{t.storageUnavailable}</p>}
        {!storage.entries.length && <p style={small}>{t.noEntries}</p>}
        <ul style={{ ...stack, listStyle: 'none', padding: 0, margin: 0 }}>
          {storage.entries.map((entry) => (
            <li key={entryKey(entry)} style={pair}>
              <span style={small}><strong>{t.ruleNames[entry.rule]}</strong>
                {' · '}{entry.original} → {entry.replacement ?? t.strip}</span>
              <button className="btn-secondary" type="button" onClick={() => {
                commit(storage.entries.filter((item) => entryKey(item) !== entryKey(entry)));
                setNotice(t.removed);
              }}>{t.remove}</button>
            </li>
          ))}
        </ul>
      </details>
    </section>
  );
}
