import type { BookAst, StructureOp, StudioVolume } from '../types';

export const MAX_STUDIO_VOLUMES = 200;

export function validatedVolumeName(value: string): string | undefined {
  const name = value.trim();
  if (!name || new TextEncoder().encode(name).length > 400 || /[\u0000-\u001f\u007f-\u009f]/.test(name)) return;
  return name;
}

export function addVolume(volumes: StudioVolume[], value: string): StudioVolume[] | undefined {
  const name = validatedVolumeName(value);
  if (!name || volumes.length >= MAX_STUDIO_VOLUMES) return;
  const used = new Set(volumes.map(v => v.id));
  let index = 1;
  while (used.has(`volume-${index}`)) index++;
  return [...volumes, { id: `volume-${index}`, name, chapter_ids: [] }];
}

export function assignVolume(volumes: StudioVolume[], id: string, volumeId: string): StudioVolume[] {
  if (volumeId && !volumes.some(v => v.id === volumeId)) return volumes;
  const previous = volumes.find(v => v.chapter_ids.includes(id))?.id ?? '';
  if (previous === volumeId) return volumes;
  return volumes.map(volume => {
    const members = volume.chapter_ids.filter(member => member !== id);
    if (volume.id === volumeId) members.push(id);
    return { ...volume, chapter_ids: members };
  });
}

export function volumesAfterEdit(before: BookAst, after: BookAst, op: StructureOp): StudioVolume[] | undefined {
  const old = before.studio_volumes;
  if (!old?.length || (op.kind !== 'split' && op.kind !== 'merge')) return old;
  const surviving = new Set(after.chapters.map(chapter => chapter.id));
  const original = before.chapters[op.index]?.id;
  const newId = op.kind === 'split' ? after.chapters[op.index + 1]?.id : undefined;
  return old.map(v => {
    const chapter_ids = v.chapter_ids.filter(id => surviving.has(id));
    const at = original ? chapter_ids.indexOf(original) : -1;
    if (at !== -1 && newId) chapter_ids.splice(at + 1, 0, newId);
    return { ...v, chapter_ids };
  });
}


/** A merged chapter keeps its first ID; never infer a replacement volume from the removed ID. */
export function mergeVolumeScope(volumes: readonly StudioVolume[], first: string, next: string) {
  function owner(id: string): StudioVolume | null | undefined {
    const matches = volumes.filter(volume => volume.chapter_ids.includes(id));
    if (matches.length === 0) return null;
    if (matches.length !== 1) return undefined;
    const selected = matches[0];
    if (!selected.id.trim() || volumes.filter(volume => volume.id === selected.id).length !== 1 ||
        selected.chapter_ids.filter(chapter => chapter === id).length !== 1) return undefined;
    return selected;
  }
  const a = owner(first);
  const b = owner(next);
  if (a === undefined || b === undefined) return { status: 'ambiguous' as const };
  if (a?.id === b?.id) return { status: 'same' as const };
  return { status: 'different' as const, first: a?.name ?? null, next: b?.name ?? null };
}

export function assignVolumeSelection(ast: BookAst, selected: ReadonlySet<string>, target: string) {
  const volumes = ast.studio_volumes ?? [];
  const volumeIds = new Set(volumes.map(volume => volume.id));
  const chapterIds = new Set(ast.chapters.map(chapter => chapter.id));
  if (selected.size < 2 || selected.size > 1000 || volumeIds.size !== volumes.length ||
      volumes.some(volume => !volume.id.trim()) || (target !== '' && !volumeIds.has(target)) ||
      chapterIds.size !== ast.chapters.length || [...selected].some(id => !id.trim() || !chapterIds.has(id))) {
    return { status: 'invalid' as const };
  }
  const owner = new Map<string, string>();
  for (const volume of volumes) for (const id of volume.chapter_ids) {
    if (!selected.has(id)) continue;
    if (owner.has(id)) return { status: 'invalid' as const };
    owner.set(id, volume.id);
  }
  const moved = ast.chapters.filter(chapter => selected.has(chapter.id) && (owner.get(chapter.id) ?? '') !== target)
    .map(chapter => chapter.id);
  if (moved.length === 0) return { status: 'unchanged' as const };
  const movedIds = new Set(moved);
  const next = volumes.map(volume => {
    const chapter_ids = volume.chapter_ids.filter(id => !movedIds.has(id));
    if (volume.id === target) chapter_ids.push(...moved);
    return chapter_ids.length === volume.chapter_ids.length &&
      chapter_ids.every((id, index) => id === volume.chapter_ids[index]) ? volume : { ...volume, chapter_ids };
  });
  return { status: 'ready' as const, changed: moved.length, volumes: next };
}

/** Keep the first selected chapter anchored. Collect later members beside it
 * in manuscript order; the order of every other chapter stays relative. */
export function contiguousVolumePlan(ast: BookAst, volumeId: string) {
  const volumes = ast.studio_volumes ?? [];
  if (!volumeId.trim() || ast.chapters.length > 1000 || volumes.length > MAX_STUDIO_VOLUMES) {
    return { status: 'invalid' as const };
  }
  const positions = new Map(ast.chapters.map((chapter, index) => [chapter.id, index]));
  if (positions.size !== ast.chapters.length || ast.chapters.some(chapter => !chapter.id.trim())) {
    return { status: 'invalid' as const };
  }
  const volumeIds = new Set<string>();
  const memberships = new Set<string>();
  let selected: StudioVolume | undefined;
  for (const group of volumes) {
    if (!group.id.trim() || volumeIds.has(group.id) || group.chapter_ids.length > positions.size) return { status: 'invalid' as const };
    volumeIds.add(group.id);
    if (group.id === volumeId) selected = group;
    for (const id of group.chapter_ids) {
      if (!positions.has(id) || memberships.has(id)) return { status: 'invalid' as const };
      memberships.add(id);
    }
  }
  if (!selected) return { status: 'invalid' as const };
  const members = new Set(selected.chapter_ids);
  const first = ast.chapters.findIndex(chapter => members.has(chapter.id));
  if (first < 0 || members.size < 2) return { status: 'unchanged' as const };
  const ordered = [
    ...ast.chapters.slice(0, first),
    ...ast.chapters.filter(chapter => members.has(chapter.id)),
    ...ast.chapters.slice(first).filter(chapter => !members.has(chapter.id)),
  ];
  const changed = ordered.flatMap((chapter, index) => {
    const from = positions.get(chapter.id)!;
    return from === index ? [] : [{ id: chapter.id, title: chapter.title, from: from + 1, to: index + 1 }];
  });
  if (!changed.length) return { status: 'unchanged' as const };
  return { status: 'ready' as const, ids: ordered.map(chapter => chapter.id), changed };
}
