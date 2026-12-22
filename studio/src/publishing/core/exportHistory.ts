export interface ExportHistoryEntry {
  snapshot: string;
  timestamp: number;
  title: string;
  formats: string[];
  files: string[];
  chapters: number;
  blocks: number;
  elapsed_ms: number;
}
export interface RecoveryResult {
  folder: string;
  files: string[];
}
export interface RecoveryPreview {
  review_id: number;
  snapshot: string;
  snapshot_blake3: string;
  folder_name: string;
  can_audit_epub: boolean;
  artifacts: {
    file: string;
    archived: { bytes: number; blake3: string };
    current: { bytes: number; blake3: string } | null;
    current_status: 'identical' | 'different' | 'current_missing';
  }[];
}

export interface RetainedEpubAudit {
  spine_documents: number;
  findings_total: number;
  broken_targets: number;
  image_alt_missing: number;
  image_alt_empty_needs_review: number;
  heading_level_jump_advisories: number;
  publication_approved: false;
}

export interface RegisteredEditionLineage {
  nodes: {
    id: string;
    parent: string | null;
    depth: number;
    kind: 'first' | 'new_edition' | 'revised' | 'expanded';
    manifest_bound: boolean;
    history_record: 'listed' | 'not_listed' | 'ambiguous';
    history_snapshot?: string;
  }[];
  archive_files_read: false;
  publication_approved: false;
}

const DIGEST = /^[0-9a-f]{64}$/;
const LEAF = /^[^\\/:\x00-\x1f]+$/u;
const isLeaf = (value: unknown): value is string =>
  typeof value === 'string' && LEAF.test(value) && value !== '.' && value !== '..';

export function reviewMatchesHistory(preview: RecoveryPreview, row: ExportHistoryEntry): boolean {
  const names = preview.artifacts.map(artifact => artifact.file);
  return preview.snapshot === row.snapshot && DIGEST.test(preview.snapshot_blake3)
    && isLeaf(preview.folder_name) && names.length > 0 && new Set(names).size === names.length
    && preview.artifacts.every(artifact => isLeaf(artifact.file) && DIGEST.test(artifact.archived.blake3)
      && Number.isSafeInteger(artifact.archived.bytes) && artifact.archived.bytes >= 0);
}

export function recoveryReceiptMatches(preview: RecoveryPreview, result: RecoveryResult): boolean {
  const tail = typeof result?.folder === 'string' ? result.folder.split(/[\\/]/).pop() : undefined;
  if (tail !== preview.folder_name || !Array.isArray(result?.files)
      || result.files.length !== preview.artifacts.length) return false;
  const observed = new Set(result.files);
  return observed.size === result.files.length && preview.artifacts.every(artifact => observed.has(artifact.file));
}
