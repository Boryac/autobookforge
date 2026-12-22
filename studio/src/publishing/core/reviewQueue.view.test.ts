// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ReviewQueueControls } from '../components/views/ReviewQueueControls';
import {
  ALLOWLIST_STORAGE_KEY, exactAllowlistEntry, projectReviewRule, readAllowlist, type ReviewQueueItem,
} from './reviewQueue';

const environment = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
let element: HTMLDivElement;
let root: Root;

function makeItem(id: number, status: ReviewQueueItem['status'] = 'Proposed', at = 0): ReviewQueueItem {
  return {
    id, status, ch: 'Chapter ' + id, from: '句子。。', to: '句子。',
    patch: { id, chapter_index: 1, block_index: 0, block_start: at, original: '。', kind: 'strip',
      level: 'L2', reason: '重复标点', confidence: 1, actionable: true },
  };
}

beforeEach(() => {
  environment.IS_REACT_ACT_ENVIRONMENT = true;
  window.localStorage.clear();
  element = document.createElement('div');
  document.body.append(element);
  root = createRoot(element);
});

afterEach(async () => {
  await act(() => root.unmount());
  element.remove();
  environment.IS_REACT_ACT_ENVIRONMENT = false;
});

function queueRows() {
  return Array.from(element.querySelectorAll('[data-queue-list] > li'));
}

async function select(index: number, value: string) {
  const input = element.querySelectorAll('select')[index];
  await act(() => {
    input.value = value;
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
}

describe('ReviewQueueControls', () => {
  it('projects real rule fields, filters by category and status, and preserves source order', async () => {
    const later = makeItem(7, 'Proposed', 30);
    const earlier = makeItem(8, 'Approved', 2);
    const other = {
      ...makeItem(9, 'Proposed', 5),
      patch: { ...makeItem(9, 'Proposed', 5).patch, level: 'L4' as const, reason: 'constructor' },
    };
    const onSelect = vi.fn();
    await act(() => root.render(createElement(ReviewQueueControls, {
      items: [later, earlier, other], activeId: 7, locale: 'en', onSelect,
    })));
    expect(projectReviewRule(other.patch)).toBe('other');
    expect(exactAllowlistEntry(other)).toBeNull();
    expect(queueRows()[0].textContent).toContain('Chapter 8');
    expect(queueRows()[2].textContent).toContain('Chapter 7');
    await select(0, 'punctuation');
    expect(queueRows()).toHaveLength(2);
    await select(1, 'Proposed');
    expect(queueRows()).toHaveLength(1);
    await act(() => queueRows()[0].querySelector('button')?.click());
    expect(onSelect).toHaveBeenCalledWith(7);
  });

  it('W writes an exact removable local exception without touching decisions or selecting an item', async () => {
    const allowed = makeItem(1, 'Proposed', 1);
    const accepted = makeItem(2, 'Approved', 2);
    const unmatched = {
      ...makeItem(3, 'Proposed', 3),
      patch: { ...makeItem(3, 'Proposed', 3).patch, original: '！' },
    };
    const onSelect = vi.fn();
    await act(() => root.render(createElement(ReviewQueueControls, {
      items: [unmatched, accepted, allowed], activeId: 1, locale: 'en', onSelect,
    })));
    expect(queueRows()).toHaveLength(3);
    const key = (target: HTMLButtonElement, options: KeyboardEventInit = {}) => act(() => {
      target.focus();
      target.dispatchEvent(new KeyboardEvent('keydown', { key: 'w', bubbles: true, cancelable: true, ...options }));
    });
    const exact = queueRows().find(row => row.textContent?.includes('Chapter 1'))!.querySelectorAll('button')[1];
    await key(queueRows()[0].querySelector('button')!);
    await key(exact, { isComposing: true });
    await key(exact, { repeat: true });
    await key(exact, { ctrlKey: true });
    expect(window.localStorage.getItem(ALLOWLIST_STORAGE_KEY)).toBeNull();
    expect(exact.getAttribute('aria-keyshortcuts')).toBe('W');
    await key(exact);
    expect(document.activeElement).toBe(element.querySelector('select'));
    expect(queueRows()).toHaveLength(2);
    expect(queueRows()[0].textContent).toContain('Accepted');
    expect(onSelect).not.toHaveBeenCalled();
    expect(allowed.status).toBe('Proposed');
    expect(readAllowlist(window.localStorage.getItem(ALLOWLIST_STORAGE_KEY))).toEqual([
      { rule: 'repeated_punctuation', original: '。', replacement: null },
    ]);

    const checkbox = element.querySelector('input[type=checkbox]') as HTMLInputElement;
    await act(() => checkbox.click());
    expect(queueRows()).toHaveLength(3);
    await act(() => checkbox.click());
    const management = element.querySelector('details')!;
    await act(() => { management.open = true; management.querySelector('button')?.click(); });
    expect(queueRows()).toHaveLength(3);
    expect(readAllowlist(window.localStorage.getItem(ALLOWLIST_STORAGE_KEY))).toEqual([]);
  });

  it('W targets the focused row instead of selected row and preserves focus when allowed items remain visible', async () => {
    const first = makeItem(1, 'Proposed', 1);
    const second = { ...makeItem(2, 'Proposed', 2), patch: { ...makeItem(2, 'Proposed', 2).patch, original: '!' } };
    const onSelect = vi.fn();
    await act(() => root.render(createElement(ReviewQueueControls, { items: [first, second], activeId: first.id, locale: 'en', onSelect })));
    await act(() => (element.querySelector('input[type=checkbox]') as HTMLInputElement).click());
    const [selectRow, add] = queueRows()[1].querySelectorAll('button');
    await act(() => {
      add.focus();
      add.dispatchEvent(new KeyboardEvent('keydown', { key: 'w', bubbles: true, cancelable: true }));
    });
    expect(readAllowlist(window.localStorage.getItem(ALLOWLIST_STORAGE_KEY))).toEqual([{ rule: 'repeated_punctuation', original: '!', replacement: null }]);
    expect(queueRows()).toHaveLength(2);
    expect(document.activeElement).toBe(selectRow);
    expect(first.status).toBe('Proposed');
    expect(second.status).toBe('Proposed');
    expect(onSelect).not.toHaveBeenCalled();
  });

  it('does not overwrite unreadable storage and reports memory-only fallback', async () => {
    window.localStorage.setItem(ALLOWLIST_STORAGE_KEY, 'old-unreadable-value');
    await act(() => root.render(createElement(ReviewQueueControls, {
      items: [makeItem(1)], activeId: 1, locale: 'en', onSelect: vi.fn(),
    })));
    await act(() => queueRows()[0].querySelectorAll('button')[1].click());
    expect(window.localStorage.getItem(ALLOWLIST_STORAGE_KEY)).toBe('old-unreadable-value');
    expect(element.querySelector('[role=alert]')?.textContent).toContain('will not be saved');
    expect(queueRows()).toHaveLength(0);
  });
});
