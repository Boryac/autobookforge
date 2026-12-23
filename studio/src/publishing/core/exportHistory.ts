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
  findings?: unknown;
  broken_targets: number;
  image_alt_missing: number;
  image_alt_empty_needs_review: number;
  heading_level_jump_advisories: number;
  publication_approved: false;
}

const ARCHIVED_FINDING_CAP = 96;
const archivedFindingLabels = {
  table_without_native_header_review: ['表格缺少原生表头', 'Table without native headers'],
  table_header_reference_review: ['表头引用待复核', 'Review table header reference'],
  xhtml_language_conflict: ['文档语言声明冲突', 'Conflicting document languages'],
  xhtml_language_missing_or_invalid: ['文档语言缺失或无效', 'Missing or invalid document language'],
  xhtml_scoped_language_conflict_review: ['局部语言声明冲突', 'Conflicting scoped languages'],
  heading_level_jump_review: ['标题层级跳跃', 'Heading level jump'],
  image_empty_alt_needs_review: ['图片替代文字为空，待复核', 'Review empty image alt text'],
  image_alt_missing: ['图片缺少替代文字', 'Missing image alt text'],
  xhtml_document_title_missing_empty_or_invalid: ['文档标题缺失或无效', 'Missing or invalid document title'],
  duplicate_main_landmarks_review: ['主要内容区域重复标记', 'Duplicate main landmarks'],
  package_language_missing_or_invalid: ['书包语言缺失或无效', 'Missing or invalid package language'],
  broken_bodymatter_target: ['正文导航目标无效', 'Broken body matter target'],
  broken_toc_target: ['目录目标无效', 'Broken table of contents target'],
  page_list_declared_without_links_review: ['页码导航未提供链接', 'Page list declared without links'],
  page_list_target_review: ['页码导航目标待复核', 'Review page list target'],
  toc_missing_or_empty: ['目录缺失或为空', 'Missing or empty table of contents'],
  bodymatter_landmark_missing_or_invalid: ['正文导航标记缺失或无效', 'Missing or invalid body matter landmark'],
  navigation_document_missing: ['导航文档缺失', 'Missing navigation document'],
  noteref_missing_fragment_review: ['注释引用缺少片段标识', 'Note reference missing a fragment'],
  noteref_target_outside_audited_spine_review: ['注释引用目标不在此次检查范围', 'Note reference target outside the audited spine'],
  noteref_target_anchor_missing_review: ['注释引用目标锚点缺失', 'Note reference target anchor missing'],
  noteref_target_not_marked_as_note_review: ['注释引用目标未标记为注释', 'Note reference target not marked as a note'],
  note_backlink_without_anchored_note_review: ['注释返回链接无所属注释锚点', 'Note backlink without an anchored note'],
  note_backlink_missing_fragment_review: ['注释返回链接缺少片段标识', 'Note backlink missing a fragment'],
  note_backlink_target_outside_audited_spine_review: ['注释返回链接目标不在此次检查范围', 'Note backlink target outside the audited spine'],
  note_backlink_target_anchor_missing_review: ['注释返回链接目标锚点缺失', 'Note backlink target anchor missing'],
  note_backlink_target_not_marked_as_noteref_review: ['注释返回链接目标未标记为注释引用', 'Note backlink target not marked as a note reference'],
} as const;

export function archivedEpubFindings(audit: RetainedEpubAudit) {
  const ordinal = (value: unknown): value is number =>
    typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value < Number.MAX_SAFE_INTEGER;
  if (audit.publication_approved !== false || !Array.isArray(audit.findings)
      || !ordinal(audit.findings_total) || !ordinal(audit.spine_documents)
      || audit.findings.length !== Math.min(audit.findings_total, ARCHIVED_FINDING_CAP)) return [];
  const findings = [];
  for (const entry of audit.findings) {
    if (!entry || typeof entry !== 'object') return [];
    const { code, spine_index, occurrence } = entry as Record<string, unknown>;
    if (typeof code !== 'string' || !Object.prototype.hasOwnProperty.call(archivedFindingLabels, code)
        || (spine_index !== null && (!ordinal(spine_index) || spine_index >= audit.spine_documents))
        || (occurrence !== null && !ordinal(occurrence))) return [];
    findings.push({ labels: archivedFindingLabels[code as keyof typeof archivedFindingLabels],
      documentNumber: spine_index === null ? null : spine_index + 1,
      itemNumber: occurrence === null ? null : occurrence + 1 });
  }
  return findings;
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
