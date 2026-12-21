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
