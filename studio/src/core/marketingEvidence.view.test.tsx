// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { EditorialInsights } from '../components/views/EditorialInsights';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('shows only the authored subject as input, distinguishes untargeted advice, and keeps the draft unchanged', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const draft: BookAst = { title: 'Draft', subject: 'Historical fiction', chapters: [], word_count: 0, total_blocks: 0, source_kind: 'txt' };
  function Harness() {
    const { ast, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(draft); setLang('en'); }, [loadAst, setLang]);
    return <><EditorialInsights marketing={{
      title_candidates: [], description_candidates: [], selling_points: [], audience_profile: 'Suggested audience',
      channel_suggestions: ['Suggested channel'], basis: 'Local editorial draft.',
    }} /><button onClick={() => loadAst({ ...draft, subject: undefined })}>No subject</button>
      <output>{JSON.stringify(ast)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const panel = () => host.querySelector('details')!.textContent;
    expect(panel()).toContain('Authored subject: Historical fiction');
    expect(panel()).toContain('not readership data or platform approval');
    expect(host.querySelector('output')?.textContent).toContain('Historical fiction');
    await act(() => host.querySelector('button')!.click());
    expect(panel()).not.toContain('Historical fiction');
    expect(panel()).toContain('No authored subject');
    expect(panel()).toContain('Suggested audience');
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
