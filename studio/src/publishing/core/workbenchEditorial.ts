/** Local desktop Workbench transport; all spans refer to original UTF-8 bytes. */
import type { EditorialPatch, EditorialPreview, EditorialPreviewRequest } from './editorialProposal';

type WorkbenchNavigationRule = 'nav-exact' | 'nav-expanded';
type WorkbenchMode =
  | { kind: 'conservative' | 'standard' }
  | { kind: 'custom'; rule_ids: WorkbenchNavigationRule[] };

export interface WorkbenchPreviewRequest extends EditorialPreviewRequest {
  settings: { mode: WorkbenchMode; protection: string[] };
}

export interface WorkbenchApprovalRequest extends WorkbenchPreviewRequest {
  current_revision: number;
  preview_id: number;
  patch_ids: number[];
}

export interface WorkbenchRollbackRequest extends EditorialPreviewRequest {
  current_revision: number;
}

type WorkbenchPatch = Omit<EditorialPatch, 'kind' | 'level' | 'reason' | 'replacement'> & {
  kind: 'Strip';
  level: 'L1';
  reason: WorkbenchNavigationRule;
  replacement: null;
};

export interface WorkbenchPreview extends Omit<EditorialPreview, 'patches'> {
  patches: WorkbenchPatch[];
}
