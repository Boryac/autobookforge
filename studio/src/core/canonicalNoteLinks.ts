export const MAX_CANONICAL_HTML = 2_000_000;
const MAX_ANCHORS = 20_000;

type NoteIssue = 'invalid_reference' | 'missing_target' | 'duplicate_id' | 'non_note_target' | 'missing_return' | 'duplicate_return';
type Audit = { status: 'limit' } | { status: 'checked'; references: number; reciprocal: number; reasons: Record<NoteIssue, number> };

function fragment(value: string | null): string | null {
  if (!value?.startsWith('#') || value.length < 2 || value.length > 160) return null;
  try {
    const decoded = decodeURIComponent(value.slice(1));
    return /^[A-Za-z0-9_-]+$/.test(decoded) ? decoded : null;
  } catch { return null; }
}

// Parse only into a detached, inert template. Never attach these elements, fetch links,
// alter the source HTML or try to access the document inside Studio's sandboxed iframe.
export function inspectCanonicalNoteLinks(html: string, doc: Document = document): Audit {
  if (html.length > MAX_CANONICAL_HTML) return { status: 'limit' };
  const template = doc.createElement('template');
  template.innerHTML = html;
  const root = template.content;
  const anchors = root.querySelectorAll('[id], [role~="doc-noteref"], [role~="doc-backlink"]');
  if (anchors.length > MAX_ANCHORS) return { status: 'limit' };
  const hasDocumentBase = root.querySelector("base[href]") !== null;
  const ids = new Map<string, { element: Element; count: number }>();
  const returns = new Map<Element, Map<string, number>>();
  const references: Element[] = [];
  const notes = '[role~="doc-footnote"], [role~="doc-endnote"]';
  for (const element of anchors) {
    if (element.id) {
      const group = ids.get(element.id);
      if (group) group.count++;
      else ids.set(element.id, { element, count: 1 });
    }
    const roles = element.getAttribute('role')?.split(/\s+/) ?? [];
    if (roles.includes('doc-noteref')) references.push(element);
    if (element.localName === 'a' && roles.includes('doc-backlink')) {
      const note = element.closest(notes);
      const source = fragment(element.getAttribute('href'));
      if (!note || !source) continue;
      const matches = returns.get(note) ?? new Map<string, number>();
      matches.set(source, (matches.get(source) ?? 0) + 1);
      returns.set(note, matches);
    }
  }
  const reasons: Record<NoteIssue, number> = {
    invalid_reference: 0, missing_target: 0, duplicate_id: 0, non_note_target: 0, missing_return: 0, duplicate_return: 0,
  };
  let reciprocal = 0;
  for (const ref of references) {
    const targetId = fragment(ref.getAttribute('href'));
    const source = ids.get(ref.id);
    if (hasDocumentBase || !targetId || !source || ref.localName !== 'a' || !/^[A-Za-z0-9_-]{1,159}$/.test(ref.id)) {
      reasons.invalid_reference++;
      continue;
    }
    const target = ids.get(targetId);
    if (source.count > 1 || (target?.count ?? 0) > 1) { reasons.duplicate_id++; continue; }
    if (!target) { reasons.missing_target++; continue; }
    if (target.element === ref || !target.element.matches(notes)) { reasons.non_note_target++; continue; }
    const back = returns.get(target.element)?.get(ref.id) ?? 0;
    if (back === 0) reasons.missing_return++;
    else if (back > 1) reasons.duplicate_return++;
    else reciprocal++;
  }
  return { status: 'checked', references: references.length, reciprocal, reasons };
}
