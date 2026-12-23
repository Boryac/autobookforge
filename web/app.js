/* AutoBookForge — Web UI 交互逻辑（原生 JS，零构建） */
'use strict';

const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

const state = { file: null, jobId: null, result: null, timer: null, llm: null, llmEnabled: false };

let submittedJob = null;
let jobOperation = 0;
let previewOperation = 0;

function invalidateJob() {
  clearTimeout(state.timer);
  state.timer = null;
  state.jobId = null;
  submittedJob = null;
  renderEpubCheckNotice(null);
  renderPunctuationAdvice(null);
  renderCorrectionEvidenceNotice(null);
  renderOutputFormatsNotice();
  $('#reportActions').hidden = true;
  $('#fileList')?.querySelectorAll('[data-epub-receipt]').forEach(node => node.remove());
  $('#btnStart').disabled = false;
  return ++jobOperation;
}

function failJobStatus() {
  invalidateJob();
  setStatus('无法获取此任务状态', false);
}

function rememberTerminalJob(job, polledId) {
  if (!submittedJob || submittedJob.id !== polledId || job.id !== polledId || state.jobId !== polledId) return;
  if (job.status !== 'done' && job.status !== 'error') return;
  const history = $('#recentJobStatus');
  const list = $('ol', history);
  const item = document.createElement('li');
  item.textContent = submittedJob.filename + '：' + (job.status === 'done' ? '处理完成' : '处理失败');
  list.prepend(item);
  while (list.children.length > 5) list.lastElementChild.remove();
  history.hidden = false;
  submittedJob = null;
}

const STAGE_STEP = {
  encoding: 0, ad_filter_llm: 0, cleaning: 0, splitting: 1, title_llm: 1,
  correcting: 2, proof_llm: 2, toc_llm: 2, cover: 4, fonts: 4, epub: 5, convert: 5,
};

/* ---------------- 工具 ---------------- */
function escapeHtml(s) {
  return String(s == null ? '' : s)
    .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

let toastTimer = null;
function toast(msg, ms) {
  const el = $('#toast');
  el.textContent = msg;
  el.classList.add('on');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.remove('on'), ms || 2600);
}

function setSteps(activeIndex, doneUpTo) {
  $$('#steps li').forEach((li, i) => {
    li.classList.toggle('active', i === activeIndex);
    li.classList.toggle('done', doneUpTo != null && i <= doneUpTo && i !== activeIndex);
  });
}

function setStatus(text, live) {
  $('#statusText').textContent = text;
  $('#liveDot').classList.toggle('idle', !live);
  const sc = $('.side-scroll');
  if (sc) sc.classList.toggle('steps-pinned', !!live);
}

function setProgress(progress, stageLabel) {
  $('#progressWrap').hidden = false;
  const pct = Math.round((progress || 0) * 100);
  $('#progressFill').style.width = pct + '%';
  $('#progressPct').textContent = pct + '%';
  if (stageLabel) $('#progressStage').textContent = stageLabel;
}

/* ---------------- 设置读取 ---------------- */
function segValue(sel) {
  const on = $(sel + ' button.on');
  return on ? on.dataset.value : null;
}

function getSettings() {
  const formats = $$('#chkFormats input:checked').map(i => i.value);
  const coverOn = segValue('#segCover') !== 'off';
  const layout = $('#segStyle button.on');
  return {
    title: $('#inpTitle').value.trim(),
    author: $('#inpAuthor').value.trim(),
    style: layout?.dataset.value || 'literary',
    correct_level: parseInt(segValue('#segCorrect') || '2', 10),
    cover: coverOn,
    cover_style: layout?.hasAttribute('data-layout-candidate') ? 'auto' : (layout?.dataset.value || 'auto'),
    formats: formats.length ? formats : ['epub'],
    llm: !!state.llmEnabled && !!(state.llm && state.llm.configured),
    llm_budget: segValue('#segBudget') || (state.llm && state.llm.budget) || 'standard',
    font_embed: segValue('#segFontEmbed') || 'body',
    font_body: valOf('#selFontBody'),
    font_title: valOf('#selFontTitle'),
    font_format: valOf('#selFontFormat') || 'woff2',
    indent_mode: segValue('#segIndent') || 'space',
    page_ornament: segValue('#segOrnament') || 'chapter',
    title_page: !!($('#chkTitlePage') && $('#chkTitlePage').checked),
    vertical: !!($('#chkVertical') && $('#chkVertical').checked),
  };
}

const CLEANER_PREVIEW_FIELDS = Object.freeze([
  'remove_ads','normalize_spaces','smart_linebreak','paragraph_indent',
]);
let cleanerPreviewRevision = 0;
let cleanerDraftReceipt = null;
let cleanerExcerptController = null;
let cleanerDecisionCount = 0;
let cleanerSelectedCopyController = null;
let cleanerProtectedController = null;
let cleanerProtectedDraftController = null;
let cleanerProtectedDraftReceipt = null;

function canExportWholeCleanerDraft(selected) {
  return selected && !selected.truncated && selected.sourceSha !== selected.draftSha && !cleanerDecisionCount;
}
let cleanerExportRevision = 0;
let generatedCleanerScope = null;

function clearGeneratedCleanerScope() {
  generatedCleanerScope = null;
  $('#cleanerScopeHeadings').replaceChildren();
  $('#cleanerScopeStatus').textContent = '';
}

async function cleanerFingerprint(bytes) {
  return Array.from(new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes)),
    value => value.toString(16).padStart(2,'0')).join('');
}

function bindReviewedCleanerExport(formFor, valuesNow) {
  const scopeInput = $('#cleanerExportScope'), authority = $('#cleanerExportConfirmed');
  const button = $('#btnCleanerExport'), status = $('#cleanerExportStatus');
  const draftInput = $('#cleanerScopeDraft'), headingInput = $('#cleanerHeadingLines');
  const build = $('#btnCleanerBuildScope'), scopeStatus = $('#cleanerScopeStatus');
  const scopeNow = () => scopeInput.files[0] || generatedCleanerScope;
  const names = ['title','author','style','language'];
  const inputs = names.map(name => $('#cleanerExport' + name[0].toUpperCase() + name.slice(1)));
  const refresh = () => {
    button.disabled = !(canExportWholeCleanerDraft(cleanerDraftReceipt) && authority.checked && scopeNow() && inputs[0].value.trim() && inputs[1].value.trim());
  };
  const reset = () => {
    cleanerExportRevision++;
    authority.checked = false;
    status.textContent = '';
    refresh();
  };
  scopeInput.addEventListener('change',clearGeneratedCleanerScope);
  for (const input of [draftInput,headingInput]) {
    const invalidate = () => { clearGeneratedCleanerScope(); reset(); };
    input.addEventListener('input',invalidate);
    input.addEventListener('change',invalidate);
  }
  build.addEventListener('click',async () => {
    clearGeneratedCleanerScope();
    reset();
    const receipt = cleanerDraftReceipt, file = draftInput.files[0], raw = headingInput.value.trim();
    const revision = cleanerExportRevision;
    const current = () => receipt === cleanerDraftReceipt && revision === cleanerExportRevision
      && file === draftInput.files[0] && raw === headingInput.value.trim();
    if (!receipt || receipt.truncated || receipt.sourceSha === receipt.draftSha
        || !file || !/\.txt$/i.test(file.name) || !file.size || file.size !== receipt.bytes
        || !globalThis.crypto?.subtle?.digest) {
      scopeStatus.textContent = '请选择与当前预览对应的 TXT 草稿，并在支持指纹检查的页面使用。';
      return;
    }
    const fields = raw.split(/[,，\s]+/);
    if (fields.length < 2 || fields.length > 128 || fields.some(part => !/^[1-9][0-9]{0,3}$/.test(part))) {
      scopeStatus.textContent = '请按顺序填写 2–128 个正整数行号。';
      return;
    }
    const numbers = fields.map(Number);
    if (numbers.some((line,i) => line > 2400 || (i && line <= numbers[i-1]))) {
      scopeStatus.textContent = '行号必须严格递增、不重复，且不超过 2400。';
      return;
    }
    build.disabled = true;
    try {
      const bytes = await file.arrayBuffer();
      if (!current()) return;
      const digest = await cleanerFingerprint(bytes);
      if (!current()) return;
      if (bytes.byteLength !== receipt.bytes || digest !== receipt.draftSha) {
        scopeStatus.textContent = '这份草稿的指纹与当前预览不一致。';
        return;
      }
      const chapters = [];
      const lines = new TextDecoder('utf-8',{fatal:true}).decode(bytes).split('\n');
      for (const line of numbers) {
        const heading = lines[line-1];
        if (!heading || !heading.trim() || Array.from(heading).length > 256 || /[\p{C}\u2028\u2029]/u.test(heading)) {
          scopeStatus.textContent = '第 ' + line + ' 行不是可选的章标题文字，请检查行号。';
          return;
        }
        chapters.push({line,heading});
      }
      const scope = new File([JSON.stringify({
        schema:'autobookforge.cross-chapter-repetition-scope.v1', source_sha256:digest, chapters, protected_ranges:[],
      })],'cleaner-chapters.json',{type:'application/json'});
      if (scope.size > 32 * 1024) {
        scopeStatus.textContent = '这份章节清单超过 32 KiB。';
        return;
      }
      scopeInput.value = '';
      generatedCleanerScope = scope;
      for (const {line,heading} of chapters) {
        const item = document.createElement('li');
        item.textContent = '第 ' + line + ' 行：' + heading;
        $('#cleanerScopeHeadings').append(item);
      }
      scopeStatus.textContent = '已生成 ' + chapters.length + ' 章的临时清单。请核对章名后另行确认导出。';
      refresh();
    } catch { if (current()) scopeStatus.textContent = '无法读取这份 TXT 草稿。'; }
    finally { build.disabled = false; }
  });
  for (const input of [scopeInput,...inputs]) {
    input.addEventListener('input',reset);
    input.addEventListener('change',reset);
  }
  authority.addEventListener('change', () => { cleanerExportRevision++; status.textContent = ''; refresh(); });
  button.addEventListener('click',async () => {
    const selected = cleanerDraftReceipt, scope = scopeNow(), revision = ++cleanerExportRevision;
    const chosen = inputs.map(input => input.value.trim());
    const current = () => selected && selected === cleanerDraftReceipt && selected.file === state.file
      && selected.values.every((value,i) => value === valuesNow()[i]) && revision === cleanerExportRevision
      && canExportWholeCleanerDraft(selected) && authority.checked && scope === scopeNow()
      && chosen.every((value,i) => value === inputs[i].value.trim());
    if (!current()) return;
    if (!scope || !/\.json$/i.test(scope.name) || !scope.size || scope.size > 32 * 1024 || !chosen[0] || !chosen[1]) {
      status.textContent = '请选择 32 KiB 以内的章节确认 JSON，并填写书名和作者。';
      return;
    }
    if (!globalThis.crypto?.subtle?.digest) {
      status.textContent = '浏览器无法校验下载指纹，请使用 HTTPS 或本机地址。';
      return;
    }
    const unavailable = '未生成下载。请检查章节清单是否绑定这份草稿，并核对书名和作者。';
    button.disabled = true;
    status.textContent = '正在核对并生成 EPUB 候选稿，不会再次清洗。';
    try {
      const scopeBytes = await scope.arrayBuffer();
      if (!current()) return;
      if (scopeBytes.byteLength !== scope.size) throw new Error('changed scope');
      const scopeSha = await cleanerFingerprint(scopeBytes);
      if (!current()) return;
      const form = formFor(selected.file,selected.values);
      form.append('scope_file',scope);
      form.append('source_sha256',selected.sourceSha);
      form.append('draft_utf8_sha256',selected.draftSha);
      form.append('download_receipt',selected.tag);
      form.append('confirmed','true');
      names.forEach((name,i) => form.append(name,chosen[i]));
      const response = await fetch('/api/cleaner-preview/epub',{method:'POST',body:form,cache:'no-store'});
      if (!current()) return;
      if (response.status === 409) {
        resetCleanerPreview();
        $('#cleanerPreviewStatus').textContent = '预览已失效。请重新检查原稿，再确认并导出。';
        return;
      }
      const header = name => response.headers?.get(name);
      const length = Number(header('Content-Length')), chapters = Number(header('X-Chapter-Count'));
      const epubSha = header('X-EPUB-SHA256');
      if (!response.ok || header('X-Cleaner-Export-State') !== 'reviewed-candidate'
          || header('X-Source-SHA256') !== selected.sourceSha || header('X-Draft-SHA256') !== selected.draftSha
          || header('X-Scope-SHA256') !== scopeSha || header('X-Second-Cleaning') !== 'false'
          || header('X-Publication-Approved') !== 'false' || !/^[a-f0-9]{64}$/.test(epubSha || '')
          || !/^application\/epub\+zip(?:;|$)/i.test(header('Content-Type') || '')
          || !Number.isSafeInteger(chapters) || chapters < 2 || chapters > 128
          || !Number.isSafeInteger(length) || length < 1 || length > 8 * 1024 * 1024) {
        status.textContent = response.status === 429 ? '已有清洗导出在处理，请稍后再试。' : unavailable;
        return;
      }
      const bytes = await response.arrayBuffer();
      if (!current()) return;
      if (bytes.byteLength !== length || await cleanerFingerprint(bytes) !== epubSha) {
        if (current()) status.textContent = 'EPUB 字节与回执不一致，没有发起下载。';
        return;
      }
      if (!current()) return;
      const link = document.createElement('a');
      const href = URL.createObjectURL(new Blob([bytes],{type:'application/epub+zip'}));
      link.href = href;
      link.download = 'reviewed-cleaner-' + selected.draftSha.slice(0,12) + '.epub';
      document.body.append(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(href),1000);
      status.textContent = '已发起 EPUB 候选稿下载：' + chapters + ' 章，未再次清洗，原稿未修改。';
    } catch { if (current()) status.textContent = unavailable; }
    finally { if (current()) refresh(); }
  });
}

function resetCleanerPreview() {
  cleanerPreviewRevision++;
  cleanerDraftReceipt = null;
  cleanerDecisionCount = 0;
  $('#cleanerDecisions').hidden = true;
  $('#cleanerDecisionCounts').textContent = '';
  cleanerSelectedCopyController?.abort();
  cleanerSelectedCopyController = null;
  $('#cleanerSelectedCopyConfirmed').onchange = null;
  $('#cleanerSelectedCopyConfirmed').checked = false;
  $('#cleanerSelectedCopyConfirmed').disabled = true;
  $('#btnCleanerSelectedCopy').onclick = null;
  $('#btnCleanerSelectedCopy').disabled = true;
  $('#cleanerSelectedCopyStatus').textContent = '';
  for (const id of ['btnCleanerAcceptPending','btnCleanerRejectPending','btnCleanerResetDecisions','btnCleanerExportDecisions']) {
    const control = $('#' + id);
    control.onclick = null;
    control.disabled = true;
  }
  cleanerExcerptController?.abort();
  cleanerExcerptController = null;
  cleanerExportRevision++;
  $('#cleanerReviewedExport').hidden = true;
  $('#cleanerExportScope').value = '';
  $('#cleanerScopeDraft').value = '';
  $('#cleanerHeadingLines').value = '';
  clearGeneratedCleanerScope();
  $('#cleanerExportConfirmed').checked = false;
  $('#btnCleanerExport').disabled = true;
  $('#cleanerExportStatus').textContent = '';
  $('#btnCleanerDraft').hidden = true;
  $('#btnCleanerDraft').disabled = true;
  $('#cleanerDraftStatus').textContent = '';
  $('#btnCleanerPreview').disabled = !state.file;
  $('#cleanerPreviewStatus').textContent = '';
  $('#cleanerPreviewResult').hidden = true;
  $('#cleanerPreviewSource').textContent = '';
  $('#cleanerPreviewDraft').textContent = '';
  $('#cleanerPreviewChanges').replaceChildren();
  $('#cleanerPreviewExcerpt').replaceChildren();
}

function protectedCleanerTerms() {
  const terms = $('#cleanerProtectedTerms').value.split('\n').filter(Boolean);
  return terms.length >= 1 && terms.length <= 20 && new Set(terms).size === terms.length
    && terms.every(term => term.trim() && Array.from(term).length <= 120 && !/[\p{Cc}\p{Cs}\p{Zl}\p{Zp}]/u.test(term))
    ? terms : null;
}

function refreshProtectedCleanerPreview() {
  const file = state.file;
  $('#btnCleanerProtectedPreview').disabled = !!cleanerProtectedController || !!cleanerProtectedDraftController || !file
    || file.size < 1 || file.size > 512 * 1024 || !protectedCleanerTerms();
  const confirm = $('#cleanerProtectedDraftConfirmed');
  confirm.disabled = !cleanerProtectedDraftReceipt || !!cleanerProtectedController || !!cleanerProtectedDraftController;
  $('#btnCleanerProtectedDraft').disabled = confirm.disabled || !confirm.checked;
}

function resetProtectedCleanerPreview(clearTerms = false) {
  cleanerProtectedController?.abort();
  cleanerProtectedController = null;
  cleanerProtectedDraftController?.abort();
  cleanerProtectedDraftController = null;
  cleanerProtectedDraftReceipt = null;
  $('#cleanerProtectedDraftConfirmed').checked = false;
  $('#cleanerProtectedDraftStatus').textContent = '';
  if (clearTerms) $('#cleanerProtectedTerms').value = '';
  $('#cleanerProtectedResult').hidden = true;
  $('#cleanerProtectedStatus').textContent = '';
  for (const id of ['cleanerProtectedSourceSha','cleanerProtectedScopeSha','cleanerProtectedDraftSha'])
    $('#' + id).textContent = '';
  $('#cleanerProtectedRows').replaceChildren();
  $('#cleanerProtectedChanges').replaceChildren();
  $('#cleanerProtectedChangeSummary').textContent = '';
  refreshProtectedCleanerPreview();
}

function bindProtectedCleanerPreview(formFor,valuesNow) {
  const textarea = $('#cleanerProtectedTerms');
  const button = $('#btnCleanerProtectedPreview');
  const status = $('#cleanerProtectedStatus');
  const abort = () => resetProtectedCleanerPreview();
  textarea.addEventListener('input',abort);
  textarea.addEventListener('change',abort);
  const confirm = $('#cleanerProtectedDraftConfirmed');
  const download = $('#btnCleanerProtectedDraft');
  const downloadStatus = $('#cleanerProtectedDraftStatus');
  confirm.addEventListener('change',refreshProtectedCleanerPreview);
  download.addEventListener('click',async () => {
    const selected = cleanerProtectedDraftReceipt;
    if (!selected || cleanerProtectedDraftController || !confirm.checked || selected.file !== state.file
        || selected.literal !== textarea.value || !selected.values.every((value,i) => value === valuesNow()[i])) return;
    confirm.checked = false;
    const controller = new AbortController();
    cleanerProtectedDraftController = controller;
    const current = () => cleanerProtectedDraftController === controller && !controller.signal.aborted
      && selected === cleanerProtectedDraftReceipt && selected.file === state.file
      && selected.literal === textarea.value && selected.values.every((value,i) => value === valuesNow()[i]);
    refreshProtectedCleanerPreview();
    downloadStatus.textContent = '正在重新核对这份未审核保护草稿。';
    try {
      const form = formFor(selected.file,selected.values);
      form.append('whitelist_file',new File([selected.scope],'cleaner-literal-whitelist.json',{type:'application/json'}));
      form.append('source_sha256',selected.sourceSha);
      form.append('scope_sha256',selected.scopeSha);
      form.append('draft_utf8_sha256',selected.draftSha);
      form.append('protected_download_receipt',selected.tag);
      form.append('confirmed','true');
      const response = await fetch('/api/cleaner-preview/protected/draft',
        {method:'POST',body:form,cache:'no-store',signal:controller.signal});
      const headers = response.headers;
      if (!current() || !response.ok || headers?.get('X-Cleaner-Draft-State') !== 'protected-unapproved'
          || headers.get('X-Source-SHA256') !== selected.sourceSha || headers.get('X-Scope-SHA256') !== selected.scopeSha
          || headers.get('X-Draft-SHA256') !== selected.draftSha || headers.get('Content-Length') !== String(selected.bytes)
          || !/^text\/plain(?:;|$)/i.test(headers.get('Content-Type') || '') || !response.body?.getReader) {
        void response.body?.cancel().catch(() => {});
        throw new Error('invalid protected draft response');
      }
      const bytes = new Uint8Array(selected.bytes);
      const reader = response.body.getReader();
      let done = false, offset = 0;
      try {
        while (current()) {
          const chunk = await reader.read();
          if (chunk.done) { done = true; break; }
          if (chunk.value.byteLength > bytes.length - offset) throw new Error('protected draft exceeds receipt');
          bytes.set(chunk.value,offset);
          offset += chunk.value.byteLength;
        }
      } finally {
        if (!done) void reader.cancel().catch(() => {});
        reader.releaseLock();
      }
      if (!current()) return;
      if (offset !== bytes.length || await cleanerFingerprint(bytes) !== selected.draftSha) throw new Error('draft mismatch');
      if (!current()) return;
      const href = URL.createObjectURL(new Blob([bytes],{type:'text/plain;charset=utf-8'}));
      const link = document.createElement('a');
      const filename = 'cleaner-protected-draft-unapproved-' + selected.draftSha.slice(0,12) + '.txt';
      link.href = href;
      link.download = selected.file.name.toLowerCase() === filename ? 'copy-' + filename : filename;
      document.body.append(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(href),1000);
      downloadStatus.textContent = '已下载未审核的保护草稿 TXT；原稿未修改。';
    } catch {
      if (current()) downloadStatus.textContent = '未下载。请重新核对原稿和白名单。';
    } finally {
      if (cleanerProtectedDraftController === controller) {
        cleanerProtectedDraftController = null;
        refreshProtectedCleanerPreview();
      }
    }
  });
  button.addEventListener('click',async () => {
    const file = state.file, terms = protectedCleanerTerms();
    if (cleanerProtectedController || cleanerProtectedDraftController || !file || file.size < 1 || file.size > 512 * 1024 || !terms) return;
    const literal = textarea.value, values = valuesNow();
    resetProtectedCleanerPreview();
    const controller = new AbortController();
    cleanerProtectedController = controller;
    const current = () => cleanerProtectedController === controller && !controller.signal.aborted
      && file === state.file && literal === textarea.value && values.every((value,i) => value === valuesNow()[i]);
    refreshProtectedCleanerPreview();
    status.textContent = '正在核对保护位置。';
    try {
      const raw = await file.arrayBuffer();
      const source = new TextDecoder('utf-8',{fatal:true}).decode(raw);
      if (raw.byteLength !== file.size || source.includes('\0')) throw new Error('invalid source');
      const rows = source.split(/\r\n|\r|\n/);
      if (rows.at(-1) === '') rows.pop();
      if (rows.length > 2400) throw new Error('too many rows');
      const matches = [], used = new Set();
      for (let i=0;i<rows.length;i++) {
        let hit = false;
        for (const term of terms) if (rows[i].includes(term)) { used.add(term);hit = true; }
        if (hit) matches.push(i+1);
      }
      if (!matches.length || matches.length > 256 || used.size !== terms.length) throw new Error('invalid protected scope');
      const sourceSha = await cleanerFingerprint(raw);
      if (!current()) return;
      const scope = JSON.stringify({schema:'autobookforge.cleaner-literal-whitelist.v1',source_sha256:sourceSha,terms});
      const scopeBytes = new TextEncoder().encode(scope);
      if (scopeBytes.length > 32 * 1024) throw new Error('scope too large');
      const scopeSha = await cleanerFingerprint(scopeBytes);
      if (!current()) return;
      const form = formFor(file,values);
      form.append('whitelist_file',new File([scope],'cleaner-literal-whitelist.json',{type:'application/json'}));
      const response = await fetch('/api/cleaner-preview/protected',
        {method:'POST',body:form,cache:'no-store',signal:controller.signal});
      const data = await response.json(), report = data?.report;
      if (!current()) return;
      if (!response.ok || data?.schema !== 'autobookforge.web-cleaner-protected-preview.v1'
          || data.export_created !== false || data.llm_used !== false || 'draft_download_receipt' in data
          || data.source_bytes !== file.size || !Number.isSafeInteger(data.draft_bytes)
          || data.draft_bytes < 1 || data.draft_bytes > 528 * 1024
          || report?.schema !== 'autobookforge.cleaner-literal-whitelist-review.v1'
          || report.source_sha256 !== sourceSha || report.scope_sha256 !== scopeSha
          || typeof report.draft_utf8_sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(report.draft_utf8_sha256)
          || report.publication_approved !== false || typeof report.candidate_transport_bom !== 'boolean'
          || !CLEANER_PREVIEW_FIELDS.every((key,i) => report.options?.[key] === values[i])
          || !Array.isArray(report.protected_source_rows) || report.protected_source_rows.length !== matches.length
          || !matches.every((row,i) => report.protected_source_rows[i] === row)
          || !Array.isArray(report.protected_row_mapping) || report.protected_row_mapping.length !== matches.length) {
        throw new Error('invalid protected review');
      }
      const token = data.protected_draft_download_receipt;
      if (token !== null && token !== undefined && (typeof token !== 'string' || !/^[a-f0-9]{64}$/.test(token)
          || report.truncated !== false || sourceSha === report.draft_utf8_sha256)) throw new Error('invalid protected receipt');
      const count = report.changed_span_count, groups = report.changed_spans;
      const range = (span, bound) => Number.isSafeInteger(span?.first_line) && span.first_line >= 1
        && Number.isSafeInteger(span.end_line_exclusive) && span.end_line_exclusive >= span.first_line
        && span.end_line_exclusive <= bound;
      const labels = {replace:'变化',delete:'移除',insert:'加入'};
      if (!Number.isSafeInteger(count) || count < 0 || count > 4800 || report.truncated !== (count > 64)
          || !Array.isArray(groups) || groups.length !== Math.min(count,64)) throw new Error('invalid change count');
      const changed = [];
      let oldEnd = 0, newEnd = 0;
      const describe = ({first_line:first,end_line_exclusive:end}) =>
        end === first ? '第 ' + first + ' 行前' : end === first+1 ? '第 ' + first + ' 行' : '第 ' + first + ' 至 ' + (end-1) + ' 行';
      for (const group of groups) {
        if (!Object.hasOwn(labels,group?.alignment) || !range(group.source,rows.length+1) || !range(group.draft,2401)
            || group.source.first_line <= oldEnd || group.draft.first_line <= newEnd
            || (group.source.first_line === group.source.end_line_exclusive) !== (group.alignment === 'insert')
            || (group.draft.first_line === group.draft.end_line_exclusive) !== (group.alignment === 'delete')) {
          throw new Error('invalid change location');
        }
        oldEnd = group.source.end_line_exclusive;
        newEnd = group.draft.end_line_exclusive;
        const li = document.createElement('li');
        li.textContent = labels[group.alignment] + '：原稿' + describe(group.source) + ' → 草稿' + describe(group.draft);
        changed.push(li);
      }
      const locators = [];
      let previous = 0;
      for (const [index,item] of report.protected_row_mapping.entries()) {
        if (item?.source_row !== matches[index] || !Number.isSafeInteger(item.draft_row)
            || item.draft_row <= previous || item.draft_row > 2400) throw new Error('invalid location');
        previous = item.draft_row;
        const line = document.createElement('li');
        line.textContent = '原稿第 ' + item.source_row + ' 行 → 草稿第 ' + item.draft_row + ' 行';
        locators.push(line);
      }
      $('#cleanerProtectedSourceSha').textContent = sourceSha;
      $('#cleanerProtectedScopeSha').textContent = scopeSha;
      $('#cleanerProtectedDraftSha').textContent = report.draft_utf8_sha256;
      $('#cleanerProtectedRows').replaceChildren(...locators);
      $('#cleanerProtectedChanges').replaceChildren(...changed);
      $('#cleanerProtectedChangeSummary').textContent = '共 ' + count + ' 处对齐变化'
        + (report.truncated ? '，仅列出前 64 处' : '') + '；不是规则命中或已批准修改。';
      $('#cleanerProtectedResult').hidden = false;
      if (token) cleanerProtectedDraftReceipt = {file,literal,values,scope,sourceSha,scopeSha,
        draftSha:report.draft_utf8_sha256,bytes:data.draft_bytes,tag:token};
      status.textContent = '已核对保护位置；不会自动下载或修改原稿。';
    } catch {
      if (current()) status.textContent = '未能核对保护位置。请确认原稿和白名单精确匹配。';
    } finally {
      if (cleanerProtectedController === controller) {
        cleanerProtectedController = null;
        refreshProtectedCleanerPreview();
      }
    }
  });
}

function bindCleanerPreview() {
  const panel = $('#cleanerPreview');
  const button = $('#btnCleanerPreview');
  const status = $('#cleanerPreviewStatus');
  const download = $('#btnCleanerDraft');
  const draftStatus = $('#cleanerDraftStatus');
  const checkboxes = CLEANER_PREVIEW_FIELDS.map(key => panel.querySelector('input[name="' + key + '"]'));
  for (const checkbox of checkboxes) checkbox.addEventListener('change',() => {
    resetCleanerPreview();
    resetProtectedCleanerPreview();
  });
  const valuesNow = () => checkboxes.map(checkbox => checkbox.checked);
  const formFor = (file, values) => {
    const form = new FormData();
    form.append('file',file);
    CLEANER_PREVIEW_FIELDS.forEach((key,i) => form.append(key,String(values[i])));
    return form;
  };
  bindProtectedCleanerPreview(formFor,valuesNow);
  async function showExcerpt(group,selected) {
    const active = () => selected === cleanerDraftReceipt && selected.file === state.file
      && selected.revision === cleanerPreviewRevision;
    if (!active()) return;
    cleanerExcerptController?.abort();
    const controller = new AbortController();
    cleanerExcerptController = controller;
    const current = () => !controller.signal.aborted && cleanerExcerptController === controller && active();
    const excerpt = $('#cleanerPreviewExcerpt');
    excerpt.textContent = '正在核对所选片段。';
    const form = formFor(selected.file,selected.values);
    form.append('source_sha256',selected.sourceSha);
    form.append('draft_utf8_sha256',selected.draftSha);
    form.append('download_receipt',selected.tag);
    const readCaption = (text,range) => {
      const rows = text.split(/\r\n|\r|\n/);
      if (rows.at(-1) === '') rows.pop();
      if (range.end_line_exclusive > rows.length + 1) throw new Error('invalid line range');
      if (range.first_line === range.end_line_exclusive) return '（无文本）';
      const stop = Math.min(range.end_line_exclusive - 1, range.first_line - 1 + 8);
      const limit = 1024;
      const encoder = new TextEncoder();
      let count = 0, result = '', truncated = stop < range.end_line_exclusive - 1;
      for (const char of rows.slice(range.first_line - 1,stop).join('\n')) {
        count += encoder.encode(char).byteLength;
        if (count > limit) { truncated = true; break; }
        result += char;
      }
      return result + (truncated ? '\n（片段已截断）' : '');
    };
    try {
      const response = await fetch('/api/cleaner-preview/draft',{method:'POST',body:form,cache:'no-store',signal:controller.signal});
      if (!current() || !response.ok || response.headers?.get('X-Cleaner-Draft-State') !== 'unapproved'
          || response.headers.get('X-Source-SHA256') !== selected.sourceSha
          || response.headers.get('X-Draft-SHA256') !== selected.draftSha
          || !/^text\/plain(?:;|$)/i.test(response.headers.get('Content-Type') || '')) {
        void response.body?.cancel().catch(() => {});
        throw new Error('invalid draft response');
      }
      const reader = response.body.getReader();
      const draft = new Uint8Array(selected.bytes);
      let offset = 0, done = false;
      try {
        while (current()) {
          const chunk = await reader.read();
          if (chunk.done) { done = true; break; }
          if (chunk.value.byteLength > draft.length - offset) throw new Error('draft exceeds receipt');
          draft.set(chunk.value,offset);
          offset += chunk.value.byteLength;
        }
      } finally {
        if (!done) void reader.cancel().catch(() => {});
        reader.releaseLock();
      }
      if (!current()) return;
      const source = await selected.file.arrayBuffer();
      if (offset !== draft.length || source.byteLength !== selected.file.size
          || await cleanerFingerprint(source) !== selected.sourceSha
          || await cleanerFingerprint(draft) !== selected.draftSha) throw new Error('receipt mismatch');
      if (!current()) return;
      const sourceText = new TextDecoder('utf-8',{fatal:true}).decode(source);
      const draftText = new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(draft);
      const snippets = [['原文',sourceText,group.source],['预览草稿',draftText,group.draft]].map(([label,text,range]) => {
        const block = document.createElement('pre');
        block.textContent = label + '：\n' + readCaption(text,range);
        return block;
      });
      excerpt.replaceChildren(...snippets);
    } catch {
      if (current()) excerpt.textContent = '未能核对所选片段，未显示内容。';
    } finally {
      if (cleanerExcerptController === controller) cleanerExcerptController = null;
    }
  }
  function bindSpanDecisions(selected,groups,rows) {
    if (selected.truncated || !groups.length) return;
    const panel = $('#cleanerDecisions');
    const notes = $('#btnCleanerExportDecisions');
    const confirmCopy = $('#cleanerSelectedCopyConfirmed');
    const copy = $('#btnCleanerSelectedCopy');
    const copyStatus = $('#cleanerSelectedCopyStatus');
    const choices = ['pending','accept','reject'];
    const labels = ['待审','接受','拒绝'];
    const active = () => selected === cleanerDraftReceipt && selected.revision === cleanerPreviewRevision
      && selected.file === state.file;
    const selects = groups.map((_,index) => {
      const select = document.createElement('select');
      select.setAttribute('aria-label','第 ' + (index+1) + ' 条的审阅决定');
      choices.forEach((value,i) => select.add(new Option(labels[i],value)));
      rows.children[index].append(' ',select);
      return select;
    });
    const copyEligible = () => {
      const accepted = groups.filter((_,i) => selects[i].value === 'accept');
      const removeAds = selected.values[CLEANER_PREVIEW_FIELDS.indexOf('remove_ads')] === true;
      return active() && accepted.length > 0 && accepted.every(row =>
        row.source.end_line_exclusive === row.source.first_line + 1 && (
          (row.alignment === 'replace' && row.draft.end_line_exclusive === row.draft.first_line + 1)
          || (removeAds && row.alignment === 'delete' && row.draft.end_line_exclusive === row.draft.first_line)
        ));
    };
    const refreshCopy = () => {
      confirmCopy.disabled = !copyEligible() || !!cleanerSelectedCopyController;
      copy.disabled = confirmCopy.disabled || !confirmCopy.checked;
    };
    const refresh = () => {
      if (!active()) return;
      const counts = choices.map(value => selects.filter(select => select.value === value).length);
      cleanerDecisionCount = counts[1] + counts[2];
      if (cleanerDecisionCount) {
        cleanerExportRevision++;
        $('#cleanerExportConfirmed').checked = false;
        $('#btnCleanerExport').disabled = true;
        $('#cleanerExportStatus').textContent = '';
      }
      $('#cleanerReviewedExport').hidden = !canExportWholeCleanerDraft(selected);
      $('#cleanerDecisionCounts').textContent = labels.map((label,i) => label + ' ' + counts[i]).join(' · ');
      notes.disabled = !cleanerDecisionCount;
      $('#btnCleanerAcceptPending').disabled = !counts[0];
      $('#btnCleanerRejectPending').disabled = !counts[0];
      $('#btnCleanerResetDecisions').disabled = !cleanerDecisionCount;
      cleanerSelectedCopyController?.abort();
      cleanerSelectedCopyController = null;
      confirmCopy.checked = false;
      copyStatus.textContent = '';
      refreshCopy();
    };
    const markPending = value => {
      if (!active()) return;
      selects.forEach(select => {if (select.value === 'pending') select.value = value;});
      refresh();
    };
    selects.forEach(select => select.addEventListener('change',refresh));
    $('#btnCleanerAcceptPending').onclick = () => markPending('accept');
    $('#btnCleanerRejectPending').onclick = () => markPending('reject');
    $('#btnCleanerResetDecisions').onclick = () => {
      if (!active()) return;
      selects.forEach(select => {select.value = 'pending';});
      refresh();
    };
    const location = ({first_line,end_line_exclusive}) => ({first_line,end_line_exclusive});
    const decisionRecord = () => {
      if (!active() || !cleanerDecisionCount || selects.some(select => !choices.includes(select.value))) return null;
      return {
        schema:'autobookforge.web-cleaner-decisions.v1',
        source_sha256:selected.sourceSha,
        draft_utf8_sha256:selected.draftSha,
        options:Object.fromEntries(CLEANER_PREVIEW_FIELDS.map((key,i) => [key,selected.values[i]])),
        applied:false,
        materialization_authorized:false,
        decisions:groups.map((group,i) => ({
          ordinal:i+1,alignment:group.alignment,source:location(group.source),draft:location(group.draft),
          decision:selects[i].value,
        })),
      };
    };
    notes.onclick = () => {
      const record = decisionRecord();
      if (!record) return;
      const href = URL.createObjectURL(new Blob([JSON.stringify(record,null,2)],{type:'application/json'}));
      const link = document.createElement('a');
      link.href = href;
      link.download = 'cleaner-review-decisions-' + selected.draftSha.slice(0,12) + '.json';
      document.body.append(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(href),1000);
    };
    confirmCopy.onchange = refreshCopy;
    copy.onclick = async () => {
      if (!copyEligible() || !confirmCopy.checked || cleanerSelectedCopyController) return;
      const decision = decisionRecord();
      if (!decision) return;
      confirmCopy.checked = false;
      const controller = new AbortController();
      cleanerSelectedCopyController = controller;
      const current = () => !controller.signal.aborted && cleanerSelectedCopyController === controller && active();
      refreshCopy();
      copyStatus.textContent = '正在核对原稿与所选单行修改。';
      try {
        const manifest = JSON.stringify(decision,null,2);
        const manifestSha = await cleanerFingerprint(new TextEncoder().encode(manifest));
        if (!current()) return;
        const form = formFor(selected.file,selected.values);
        form.append('decisions_file',new File([manifest],'cleaner-decisions.json',{type:'application/json'}));
        form.append('source_sha256',selected.sourceSha);
        form.append('draft_utf8_sha256',selected.draftSha);
        form.append('download_receipt',selected.tag);
        form.append('confirmed','true');
        const response = await fetch('/api/cleaner-preview/selected-copy',
          {method:'POST',body:form,cache:'no-store',signal:controller.signal});
        const headers = response.headers;
        const length = headers?.get('Content-Length') || '';
        const digest = headers?.get('X-Selected-Copy-SHA256') || '';
        if (!current() || !response.ok || headers?.get('X-Cleaner-Copy-State') !== 'reviewed-selected-copy'
            || headers.get('X-Source-SHA256') !== selected.sourceSha || headers.get('X-Draft-SHA256') !== selected.draftSha
            || headers.get('X-Decisions-SHA256') !== manifestSha || !/^[a-f0-9]{64}$/.test(digest)
            || !/^[1-9][0-9]{0,5}$/.test(length) || Number(length) > 528 * 1024
            || !/^text\/plain(?:;|$)/i.test(headers.get('Content-Type') || '') || !response.body?.getReader) {
          void response.body?.cancel().catch(() => {});
          throw new Error('invalid selected copy response');
        }
        const bytes = new Uint8Array(Number(length));
        const reader = response.body.getReader();
        let done = false, offset = 0;
        try {
          while (current()) {
            const chunk = await reader.read();
            if (chunk.done) { done = true; break; }
            if (chunk.value.byteLength > bytes.length - offset) throw new Error('selected copy exceeds receipt');
            bytes.set(chunk.value,offset);
            offset += chunk.value.byteLength;
          }
        } finally {
          if (!done) void reader.cancel().catch(() => {});
          reader.releaseLock();
        }
        if (!current()) return;
        if (offset !== bytes.length || await cleanerFingerprint(bytes) !== digest) throw new Error('selected copy mismatch');
        if (!current()) return;
        const href = URL.createObjectURL(new Blob([bytes],{type:'text/plain;charset=utf-8'}));
        const link = document.createElement('a');
        const filename = 'cleaner-selected-copy-' + digest.slice(0,12) + '.txt';
        link.href = href;
        link.download = selected.file.name.toLowerCase() === filename ? 'copy-' + filename : filename;
        document.body.append(link);
        link.click();
        link.remove();
        setTimeout(() => URL.revokeObjectURL(href),1000);
        copyStatus.textContent = '已下载选中修改的 TXT 副本，原稿未修改。';
      } catch {
        if (current()) copyStatus.textContent = '未下载。请核对是否仅选了单行替换或独立广告、导航单行删除。';
      } finally {
        if (cleanerSelectedCopyController === controller) {
          cleanerSelectedCopyController = null;
          if (active()) refreshCopy();
        }
      }
    };
    panel.hidden = false;
    refresh();
  }
  bindReviewedCleanerExport(formFor, valuesNow);
  button.addEventListener('click',async () => {
    const file = state.file;
    resetCleanerPreview();
    if (!file) return;
    if (file.size < 1 || file.size > 512 * 1024) {
      status.textContent = '请选择不超过 512 KiB 的非空 UTF-8 TXT。';
      return;
    }
    const revision = cleanerPreviewRevision;
    const values = valuesNow();
    const current = () => revision === cleanerPreviewRevision && file === state.file
      && values.every((value,i) => value === checkboxes[i].checked);
    const form = formFor(file,values);
    button.disabled = true;
    status.textContent = '正在核对原稿和清洗预览…';
    const unavailable = '未能核对清洗预览。请确认 UTF-8 编码与文件大小、行数限制。';
    const within = (value,min,max) => Number.isSafeInteger(value) && value >= min && value <= max;
    const digest = value => typeof value === 'string' && /^[a-f0-9]{64}$/.test(value);
    const validRange = span => within(span?.first_line,1,2401)
      && within(span.end_line_exclusive,span.first_line,2401);
    const rangeLabel = ({first_line:first,end_line_exclusive:stop}) => stop === first ? '第 ' + first + ' 行前'
      : stop === first+1 ? '第 ' + first + ' 行' : '第 ' + first + ' 至 ' + (stop-1) + ' 行';
    const labels = {delete:'移除',insert:'新增',replace:'变化'};
    try {
      const response = await fetch('/api/cleaner-preview',{method:'POST',body:form});
      const data = await response.json();
      if (!current()) return;
      const report = data?.report;
      const count = report?.changed_span_count;
      const groups = report?.changed_spans;
      if (!response.ok || data?.schema !== 'autobookforge.web-cleaner-preview.v1' || data.source_bytes !== file.size
          || !within(data.draft_bytes,0,528*1024) || data.export_created !== false || data.llm_used !== false
          || report?.kind !== 'cleaner-fidelity-review-v1'
          || report.disposition !== 'human_review_required_no_source_changes_or_approved_deletions'
          || !digest(report.source_sha256) || !digest(report.draft_utf8_sha256)
          || !CLEANER_PREVIEW_FIELDS.every((key,i) => report.options?.[key] === values[i])
          || !within(count,0,4800) || report.truncated !== (count > 64)
          || !Array.isArray(groups) || groups.length !== Math.min(count,64)
          || !groups.every(row => Object.hasOwn(labels,row?.alignment)
            && validRange(row.source) && validRange(row.draft)
            && (row.source.end_line_exclusive === row.source.first_line) === (row.alignment === 'insert')
            && (row.draft.end_line_exclusive === row.draft.first_line) === (row.alignment === 'delete'))) {
        status.textContent = response.status === 429 ? '另一份预览正在核对，请稍后重试。' : unavailable;
        return;
      }
      const sourceSha = await cleanerFingerprint(await file.arrayBuffer());
      if (!current()) return;
      if (sourceSha !== report.source_sha256) {
        status.textContent = unavailable;
        return;
      }
      $('#cleanerPreviewSource').textContent = report.source_sha256;
      $('#cleanerPreviewDraft').textContent = report.draft_utf8_sha256;
      const rows = $('#cleanerPreviewChanges');
      for (const group of groups) {
        const item = document.createElement('li');
        item.textContent = labels[group.alignment] + '：原稿' + rangeLabel(group.source)
          + '；预览' + rangeLabel(group.draft);
        rows.append(item);
      }
      $('#cleanerPreviewResult').hidden = false;
      status.textContent = '列出 ' + count + ' 处行差异' + (report.truncated ? '（仅显示前 64 处；不供审批）' : '')
        + '。未导出或修改原稿；变化位置仍需人工复核。';
      if (data.draft_bytes > 0 && digest(data.draft_download_receipt)) {
        cleanerDraftReceipt = {file,revision,values,sourceSha:report.source_sha256,
          draftSha:report.draft_utf8_sha256,bytes:data.draft_bytes,tag:data.draft_download_receipt,
          truncated:report.truncated};
        const selected = cleanerDraftReceipt;
        groups.forEach((group,index) => {
          const open = document.createElement('button');
          open.type = 'button';
          open.className = 'chip';
          open.textContent = '查看这处差异';
          open.setAttribute('aria-controls','cleanerPreviewExcerpt');
          open.addEventListener('click',() => showExcerpt(group,selected));
          rows.children[index].append(' ',open);
        });
        download.hidden = false;
        download.disabled = false;
        $('#cleanerReviewedExport').hidden = !canExportWholeCleanerDraft(selected);
        bindSpanDecisions(selected,groups,rows);
      }
    } catch { if (current()) status.textContent = unavailable; }
    finally { if (current()) button.disabled = false; }
  });
  download.addEventListener('click',async () => {
    const selected = cleanerDraftReceipt;
    const current = () => selected && selected === cleanerDraftReceipt
      && selected.revision === cleanerPreviewRevision && selected.file === state.file
      && selected.values.every((value,i) => value === checkboxes[i].checked);
    if (!current()) return;
    const form = formFor(selected.file,selected.values);
    form.append('source_sha256',selected.sourceSha);
    form.append('draft_utf8_sha256',selected.draftSha);
    form.append('download_receipt',selected.tag);
    download.disabled = true;
    draftStatus.textContent = '正在重新核对原稿和未审批草稿指纹…';
    const unavailable = '未能重新核对草稿，没有发起下载。';
    try {
      const response = await fetch('/api/cleaner-preview/draft',{method:'POST',body:form,cache:'no-store'});
      if (!current()) return;
      if (response.status === 409) {
        resetCleanerPreview();
        draftStatus.textContent = '预览已失效。请先重新检查，再下载草稿。';
        return;
      }
      if (!response.ok || response.headers?.get('X-Cleaner-Draft-State') !== 'unapproved'
          || response.headers.get('X-Source-SHA256') !== selected.sourceSha
          || response.headers.get('X-Draft-SHA256') !== selected.draftSha
          || !/^text\/plain(?:;|$)/i.test(response.headers.get('Content-Type') || '')) {
        draftStatus.textContent = response.status === 429 ? '另一份预览正在核对，请稍后重试。' : unavailable;
        return;
      }
      const draft = await response.blob();
      if (!current()) return;
      if (draft.size !== selected.bytes) {
        draftStatus.textContent = unavailable;
        return;
      }
      const href = URL.createObjectURL(draft);
      const link = document.createElement('a');
      link.href = href;
      const name = 'cleaner-draft-unapproved-' + selected.draftSha.slice(0,12) + '.txt';
      link.download = selected.file.name.toLowerCase() === name ? 'copy-' + name : name;
      document.body.append(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(href),1000);
      draftStatus.textContent = '已发起未审批 TXT 副本下载；原稿未修改。'
        + (selected.truncated ? ' 变化位置报告只显示前 64 处。' : '');
    } catch { if (current()) draftStatus.textContent = unavailable; }
    finally { if (current()) download.disabled = false; }
  });
}

/* ---------------- 文件选择 ---------------- */
function acceptFile(file) {
  if (!file) return;
  if (!/\.(txt|text)$/i.test(file.name)) { toast('仅支持 TXT 文件'); return; }
  invalidateAuthoredPreflight();
  state.file = file;
  resetCleanerPreview();
  resetProtectedCleanerPreview(true);
  $('#uploadHint').textContent = `已选择：${file.name}　${(file.size / 1024).toFixed(1)} KB`;
  setSteps(0, -1);
  setStatus('文件已就绪', false);
  toast('文件已就绪，可点击「开始处理」');
}

/* ---------------- 开始处理 ---------------- */
const LAYOUT_STRUCTURES = Object.freeze({
  marginal: {input:'#authoredSidenoteFile', label:'旁注', restriction:'只匹配原稿中紧接正文段落的作者旁注；仅单独横排 EPUB。'},
  promptbook: {input:'#dramaticScriptFile', label:'剧本', restriction:'只使用作者指定的舞台动作与对白，不自动增补场记。'},
  annotatedverse: {input:'#authoredVerseFile', asset:'#scholarlyNoteFile', assetLabel:'选择章节尾注 JSON', label:'诗行',
    missing:'请同时选择诗行与章节尾注清单。',
    restriction:'只核对明确提供的诗行和尾注锚点；不自动补写注释，也不为文献来源背书。'},
  revisionledger: {input:'#publicHistoryFile', label:'公开版本历史',
    restriction:'只核对作者明确标为公开的条目；检查不导出，实际转换前仍需确认把记录放在书末。'},
  stepmanual: {input:'#authoredProcedureFile', label:'工序', restriction:'只排版原稿中已经明确写出的工序；仅单独横排 EPUB，不与其他清单混用。'},
  referencefolio: {input:'#authoredBibliographyFile', label:'参考文献', restriction:'只连接作者明确提供的文献和原稿标记，不推断出版信息；不与公开版本历史或其他清单混用。'},
  citationcabinet: {input:'#authoredBibliographyFile', label:'参考文献', restriction:'只连接作者明确提供的文献和原稿标记，不推断出版信息；不与公开版本历史或其他清单混用。'},
  gazetteer: {input:'#annalRecordFile', label:'纪事选段', restriction:'在原稿同一章直接选定连续且唯一的日期、正文与编者按。允许显式选择横排或竖排 EPUB，但不保证实际阅读器版式。'},
  transcriptfolio: {composition:true,
    hint:'「对录」使用整书 v2 主清单和两个作者子清单：同一章的 chat（对话）和 sidenote（旁注）必须准确匹配、互不重叠。先检查，再明确确认同一份原稿、清单和设置；不会推断说话人或续写回复。'},
  workbenchfolio: {composition:true,
    hint:'并排布局需要 v2 主清单在同一章分别指定互不重叠的 procedure（步骤）和 reference-table（参考表），原稿中参考表要紧跟步骤。先检查选段，再确认同一稿件、清单和设置；不会自动配表。只有参考表可用本页参考表清单，单独的步骤请用 CLI 的 --authored-procedure。'},
  thresholdfolio: {input:'#authoredEpigraphFile', alsoComposition:true, label:'章首题辞',
    restriction:'只匹配原稿章首的引文及署名，随后必须有正文。同章题辞与诗节另用 v2 主清单引用 epigraph 和 verse 子清单，不能与独立清单混用。不会从正文猜测题辞。'},
  readalong: {input:'#illustratedLessonFile', asset:'#illustratedLessonPng', label:'亲子阅读', restriction:'需同时选择 JSON 及其声明的 PNG，核对原稿两段亲子读文、图片指纹和文本顺序。此流程不是固定版式，不检查视觉效果或版权。'},
  interviewdesk: {composition:true,
    hint:'访谈只通过组合清单导入：主清单引用 kind: interview 子清单与稿件章名。子清单需精确匹配 2–4 组原稿问答；同时提供主清单内的其他真实选段，例如另一章的书信。可在 Studio 整理访谈子清单。先检查，再确认同一稿件、清单和设置，不会自动把对话转成访谈。'},
  chronograph: {input:'#authoredTimelineFile', label:'时间线', restriction:'只使用作者声明且与原稿顺序一致的日期和事件，不推断日期或重排。'},
  practicefolio: {input:'#authoredSelfCheckFile', label:'自测', restriction:'只使用作者声明的题目、选项、答案和解析。答案随 EPUB 提供，不适用于保密考试。'},
  mapplate: {input:'#authoredMapPlateFile', support:'#inlineFigureFile', asset:'#inlineFigurePng', label:'地图图例',
    missing:'请同时选取图例 JSON、单图 JSON 和对应的 PNG。',
    restriction:'关闭纠错。原图、图注和图例逐行与原稿对应；不会推断地理位置、坐标或图例。'},
  researchfolio: {input:'#authoredResearchFile', label:'论文卷首', required:true,
    restriction:'只匹配章节正文开头的题名、署名、摘要和作者可选的关键词。请关闭纠错；不会生成或补写内容。'},
  codefolio: {input:'#authoredCodeExampleFile', label:'代码例', required:true,
    restriction:'只使用原稿内的题签、完整围栏和作者说明。请关闭纠错；代码仅排版，不运行。'},
  witnessfolio: {input:'#authoredWitnessFile', label:'异文', required:true,
    restriction:'仅使用原稿中的两个底本及可选取舍理由；请关闭纠错，工具不选择底本或撰写裁决。'},
  reviewworksheet: {input:'#authoredSelfCheckFile', label:'自测', restriction:'只使用作者声明的题目、选项、答案和解析。答案随 EPUB 提供，不适用于保密考试。'},
  lexiconfolio: {input:'#authoredGlossaryFile', label:'词汇表', restriction:'只为清单中明确选中的术语添加双向链接，不提取普通术语或生成释义。'},
  rehearsal: {input:'#dramaticScriptFile', label:'剧本'},
  lightserial: {input:'#systemPanelFile', label:'系统面板', restriction:'系统面板需横排且不能与其他清单合用；普通对白不会自动变成面板。'},
  criticalfolio: {input:'#scholarlyNoteFile', label:'章节尾注', restriction:'原文和尾注由作者明确写出，不自动补引文或来源。'},
  featuredesk: {label:'完整的特写标题、导语、署名、配图与图注', flow:'包含作者特写图文清单的 CLI 流程'},
  letterdesk: {input:'#authoredLetterFile', label:'书信', restriction:'只匹配原稿中连续且唯一的日期、称呼、正文及落款，不推断人物或日期。单独的时间线用时间线清单；如需多个作者结构，使用整书组合清单。'},
  correspondencedocket: {input:'#authoredLetterFile', label:'书信', restriction:'只匹配原稿中连续且唯一的日期、称呼、正文及落款，不推断人物或日期。单独的时间线用时间线清单；如需多个作者结构，使用整书组合清单。'},
  versefolio: {input:'#authoredVerseFile', label:'诗行'},
  openfolio: {input:'#inlineFigureFile', asset:'#inlineFigurePng', label:'章内插图',
    restriction:'需要配套 PNG 与作者清单；按清单用确切章名定位章首，或按唯一原文段落定位，不检查版权。'},
  atlasfolio: {input:'#inlineFigureFile', asset:'#inlineFigurePng', label:'章内插图',
    restriction:'保留作者提供的图注和替代文本；核对图片指纹与原文选段，不检查视觉效果或版权。'},
  interlinearfolio: {input:'#parallelTextFile', label:'双语对照', restriction:'保留原稿里的原文和译文以及作者明确填写的语言和方向，不自动生成译文。'},
  labworksheet: {input:'#authoredProcedureFile', label:'工序', restriction:'仅整理原稿明确写出的准备、步骤、核验和可选注意事项，不补写任何数据。'},
  registryfolio: {input:'#referenceTableFile', label:'参考表', restriction:'参考表需横排，且不能与其他清单合用。'},
  taleschat: {input:'#authoredChatFile', label:'对白', restriction:'发言人、正文和左右位置由作者声明；仅可单独横排。'},
  parallelfolio: {input:'#parallelTextFile', label:'双语对照', restriction:'只核对原稿中唯一相邻的原文和作者译文，不翻译、不改写。'},
});

function refreshLayoutStructure() {
  const setup = LAYOUT_STRUCTURES[segValue('#segStyle')];
  const panel = $('#layoutStructure');
  const hint = $('#layoutStructureHint');
  const choose = $('#layoutPickManifest');
  const check = $('#layoutCheckManifest');
  const pickAsset = $('#layoutPickAsset');
  const pickSupport = $('#layoutPickSupport');
  pickSupport.hidden = !setup?.support;
  if (setup?.support) pickSupport.setAttribute('aria-controls', $(setup.support).id);
  else pickSupport.removeAttribute('aria-controls');
  pickAsset.hidden = !setup?.asset;
  if (setup?.asset) {
    pickAsset.setAttribute('aria-controls', $(setup.asset).id);
    pickAsset.textContent = setup.assetLabel || '选择清单中的 PNG';
  } else {
    pickAsset.removeAttribute('aria-controls');
  }
  $('#layoutPickComposition').hidden = !setup?.alsoComposition;
  panel.hidden = !setup;
  check.hidden = !setup?.input;
  choose.hidden = !setup?.input && !setup?.composition;
  if (!setup) {
    hint.textContent = '';
    choose.removeAttribute('aria-controls');
    return;
  }
  if (setup.composition) {
    choose.textContent = '打开整书结构清单';
    choose.setAttribute('aria-controls','compositionUpload');
    hint.textContent = setup.hint;
    return;
  }
  if (!setup.input) {
    choose.removeAttribute('aria-controls');
    hint.textContent = '此版式的“' + setup.label + '”需要' + setup.flow
      + '。当前 Web 不接收该类清单；这里只选择版式，不会生成缺失结构。';
    return;
  }
  const input = $(setup.input);
  const selected = !!input.files[0] && (!setup.asset || !!$(setup.asset).files[0])
    && (!setup.support || !!$(setup.support).files[0]);
  choose.textContent = '选择' + setup.label + ' JSON';
  choose.setAttribute('aria-controls', input.id);
  check.disabled = !selected;
  hint.textContent = (selected ? '已选择' + setup.label + '清单，尚需核对原文。'
    : (setup.required ? '请先选择' + setup.label + '清单，没有清单不能生成此版式。' : setup.asset ? (setup.missing || '请同时选择清单和对应图片。') : '没有' + setup.label + '清单也可转书，但不会生成对应结构。'))
    + '选段检查不导出、不验证视觉效果；格式仅选 EPUB、关闭 LLM，TXT 不超过 1 MiB。'
    + (setup.restriction || '');
}

let authoredPreflightRevision = 0;
let approvedComposition = null;
function resetCompositionApproval() {
  approvedComposition = null;
  $('#compositionApprovalCheck').checked = false;
  $('#compositionApprovalLabel').hidden = true;
}
function invalidateAuthoredPreflight() {
  authoredPreflightRevision++;
  resetCompositionApproval();
  $('#authoredPreflightStatus').textContent = "";
}

async function startConvert(preflight = false) {
  if (!state.file) { toast('请先选择 TXT 文件'); return; }
  const s = getSettings();
  if (!preflight && state.file.size > 32 * 1024 * 1024) { toast('网页上传的 TXT 不得超过 32 MiB。'); return; }
  if (s.style === 'columnleaf' && !s.vertical) {
    toast('竖笺需要开启竖排；若要横排，请改选其他版式。');
    $('#chkVertical').focus();
    return;
  }
  const dramaticScript = $('#dramaticScriptFile').files[0];
  const authoredVerse = $('#authoredVerseFile').files[0];
  const scholarlyNote = $('#scholarlyNoteFile').files[0];
  const referenceTable = $('#referenceTableFile').files[0];
  const systemPanel = $('#systemPanelFile').files[0];
  const authoredChat = $('#authoredChatFile').files[0];
  const authoredGlossary = $('#authoredGlossaryFile').files[0];
  const authoredSelfCheck = $('#authoredSelfCheckFile').files[0];
  const authoredTimeline = $('#authoredTimelineFile').files[0];
  const lesson = $('#illustratedLessonFile').files[0];
  const lessonPng = $('#illustratedLessonPng').files[0];
  const publicHistory = $('#publicHistoryFile').files[0];
  const annal = $('#annalRecordFile').files[0];
  const letter = $('#authoredLetterFile').files[0];
  const epigraph = $('#authoredEpigraphFile').files[0];
  const bibliography = $('#authoredBibliographyFile').files[0];
  const procedure = $('#authoredProcedureFile').files[0];
  const sidenote = $('#authoredSidenoteFile').files[0];
  const figure = $('#inlineFigureFile').files[0];
  const figurePng = $('#inlineFigurePng').files[0];
  const figureCollection = $('#figureCollectionFile').files[0];
  const collectionPngs = [...$('#figureCollectionPngs').files];
  const figureIndex = $('#figureIndexFile').files[0];
  const collectionRequested = !!(figureCollection || collectionPngs.length || figureIndex);
  const parallel = $('#parallelTextFile').files[0];
  const witness = $('#authoredWitnessFile').files[0];
  const codeExample = $('#authoredCodeExampleFile').files[0];
  const research = $('#authoredResearchFile').files[0];
  const mapPlate = $('#authoredMapPlateFile').files[0];
  const publicHistoryConfirmed = publicHistory && $('#publicHistoryConfirm').checked;
  const composition = $('#authoredCompositionFile').files[0];
  const children = [...$('#authoredCompositionChildren').files];
  if (collectionRequested) {
    if (!figureCollection || collectionPngs.length < 2 || collectionPngs.length > 8
        || collectionPngs.some(img => !/^[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.png$/i.test(img.name)
                                      || !img.size || img.size > 2 * 1024 * 1024)
        || new Set(collectionPngs.map(img => img.name.toLowerCase())).size !== collectionPngs.length
        || collectionPngs.reduce((total, img) => total + img.size, 0) > 8 * 1024 * 1024) {
      toast('请选择插图集合 JSON 和 2–8 张清单指定的 PNG：每张最多 2 MiB，合计最多 8 MiB。');
      return;
    }
    if (dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat
        || authoredGlossary || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition
        || children.length || publicHistory || annal || letter || epigraph || bibliography || procedure
        || sidenote || figure || figurePng || parallel || witness || codeExample || research || mapPlate || s.llm || s.vertical
        || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.correct_level !== 0 || s.page_ornament === 'segment') {
      toast('插图集合仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰，不要混用清单。');
      return;
    }
    if (!state.file.size || state.file.size > 1024 * 1024) {
      toast('插图集合仅支持非空且不超过 1 MiB 的 TXT。');
      return;
    }
  }
  if (s.style === 'witnessfolio' && !witness) { toast('请先选择异文清单。'); return; }
  if (s.style === 'codefolio' && !codeExample) { toast('请先选择代码例清单。'); return; }
  if (s.style === 'researchfolio' && !research) { toast('请先选择论文卷首清单。'); return; }
  if (s.style === 'mapplate' && !mapPlate) { toast('请先选择地图图例清单。'); return; }
  if (mapPlate && (!figure || !figurePng || !['mapplate', 'literary'].includes(s.style))) {
    toast('请选择地图图例版式或文艺对照，以及图例 JSON、单图 JSON 和对应的 PNG。');
    return;
  }
  const standaloneCount = [witness, codeExample, research, mapPlate].filter(Boolean).length;
  if (standaloneCount > 1) { toast('异文、代码例、论文卷首与地图图例清单不可合用。'); return; }
  const standaloneLabel = witness ? '异文校勘' : codeExample ? '代码例' : research ? '论文卷首' : '地图图例';
  if (standaloneCount && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
    || annal || letter || epigraph || bibliography || procedure || sidenote || (!mapPlate && (figure || figurePng)) || parallel
    || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.vertical || s.llm || s.correct_level !== 0
    || s.page_ornament === 'segment'
  )) {
    toast(standaloneLabel + '仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰，不要混用清单。');
    return;
  }
  if (standaloneCount && (!state.file.size || state.file.size > 1024 * 1024)) {
    toast(standaloneLabel + '仅支持非空且不超过 1 MiB 的 TXT。');
    return;
  }
  if (parallel && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
    || annal || letter || epigraph || bibliography || procedure || sidenote || figure || figurePng
    || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('双语对照仅支持单独横排 EPUB，请关闭 LLM 和分节页饰，不与其他清单并用。');
    return;
  }
  if (figure || figurePng) {
    if (!figure || !figurePng || !/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,79}\.png$/i.test(figurePng.name)
        || !figurePng.size || figurePng.size > 2 * 1024 * 1024) {
      toast('请同时选择章内插图 JSON 和其声明的唯一 PNG，图像不超过 2 MiB。');
      return;
    }
    if (dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
        || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
        || annal || letter || epigraph || bibliography || procedure || sidenote || s.formats.length !== 1
        || s.formats[0] !== 'epub' || s.vertical || s.llm || s.page_ornament === 'segment') {
      toast('章内插图仅支持单独横排 EPUB，请关闭 LLM 和分节页饰，不与其他清单并用。');
      return;
    }
  }
  if (sidenote && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
    || annal || letter || epigraph || bibliography || procedure || s.formats.length !== 1 || s.formats[0] !== 'epub'
    || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('旁注仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单或公开版本历史合用。');
    return;
  }
  if (procedure && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
    || annal || letter || epigraph || bibliography || s.formats.length !== 1 || s.formats[0] !== 'epub'
    || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('工序仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单或公开版本历史合用。');
    return;
  }
  if (bibliography && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
    || annal || letter || epigraph || s.formats.length !== 1 || s.formats[0] !== 'epub'
    || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('参考文献仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单或公开版本历史合用。');
    return;
  }
  if (epigraph && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory || annal || letter
    || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('章首题辞仅支持单独横排 EPUB。题辞与诗节同章时使用整书 v2 组合清单。');
    return;
  }
  if (letter && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory || annal
    || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('书信仅支持单独横排 EPUB，请关闭 LLM 和分节页饰，不与其他清单合用。');
    return;
  }
  if (annal && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length || publicHistory
    || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.llm || s.page_ornament === 'segment'
  )) {
    toast('纪事选段仅支持单独 EPUB，请关闭 LLM 和分节页饰，不与其他清单合用。');
    return;
  }
  if (publicHistory && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || authoredTimeline || lesson || lessonPng || composition || children.length
    || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('公开版本历史仅支持单独横排 EPUB，请关闭 LLM 和分节页饰，不与其他清单合用。');
    return;
  }
  if (publicHistory && !preflight && !publicHistoryConfirmed) {
    toast('请确认将所选公开版本历史附在 EPUB 书末。');
    $('#publicHistoryConfirm').focus();
    return;
  }
  if (lesson || lessonPng) {
    if (!lesson || !lessonPng || !/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,79}\.png$/i.test(lessonPng.name)
        || !lessonPng.size || lessonPng.size > 2 * 1024 * 1024) {
      toast('请同时选择亲子阅读 JSON 和其中声明的一张 PNG（PNG 不超过 2 MiB）。');
      return;
    }
    if (dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat
        || authoredGlossary || authoredSelfCheck || authoredTimeline || composition || children.length
        || s.formats.length !== 1 || s.formats[0] !== 'epub' || s.vertical || s.llm || s.page_ornament === 'segment') {
      toast('亲子阅读仅支持单独横排 EPUB，请关闭 LLM 及分节页饰，不与其他清单合用。');
      return;
    }
  }
  if (authoredTimeline && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || authoredSelfCheck || composition || children.length || s.formats.length !== 1 || s.formats[0] !== 'epub'
    || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('时间线仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。');
    return;
  }
  if (authoredTimeline && (!authoredTimeline.size || authoredTimeline.size > 16 * 1024)) {
    toast('请选择 16 KiB 以内的非空时间线 JSON。');
    return;
  }
  if (authoredSelfCheck && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || authoredGlossary
    || composition || children.length || s.formats.length !== 1 || s.formats[0] !== 'epub'
    || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('自测仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。');
    return;
  }
  if (authoredSelfCheck && (!authoredSelfCheck.size || authoredSelfCheck.size > 16 * 1024)) {
    toast('请选择 16 KiB 以内的非空自测 JSON。');
    return;
  }
  if (authoredGlossary && (
    dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat
    || composition || children.length || s.formats.length !== 1 || s.formats[0] !== 'epub'
    || s.vertical || s.llm || s.page_ornament === 'segment'
  )) {
    toast('词汇表仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。');
    return;
  }
  if (authoredGlossary && (!authoredGlossary.size || authoredGlossary.size > 32 * 1024)) {
    toast('请选择 32 KiB 以内的非空词汇表 JSON。');
    return;
  }
  const sameChildren = () => {
    const selected = $('#authoredCompositionChildren').files;
    return selected.length === children.length && children.every((child,index) => selected[index] === child);
  };
  const compositionOptions = composition ? JSON.stringify(s) : null;
  let compositionApproval = null;
  if (composition || children.length) {
    if (!composition || children.length < 2 || children.length > 12 ||
        [composition,...children].some(input => !/^[a-zA-Z0-9][a-zA-Z0-9_-]{0,79}\.json$/.test(input.name) || !input.size)
        || new Set([composition,...children].map(input=>input.name.toLowerCase())).size !== children.length + 1
        || composition.size > 12 * 1024 || children.reduce((total, child) => total + child.size,0) > 192 * 1024) {
      toast('请选择 12 KiB 内的整书主清单和 2–12 份文件名各异的子清单（合计最多 192 KiB）。');
      return;
    }
    if (dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || authoredChat || s.vertical || s.llm) {
      toast('整书结构清单只支持单独横排 EPUB；关闭 LLM，不与其他清单合用。');
      return;
    }
    if (!preflight) {
      const selected = approvedComposition;
      if (!selected || !$('#compositionApprovalCheck').checked || selected.file !== state.file
          || selected.plan !== composition || selected.settings !== compositionOptions
          || selected.children.length !== children.length || !children.every((child,i)=>selected.children[i] === child)) {
        toast('请先检查这组整书选段，再勾选确认后转书。');
        return;
      }
      compositionApproval = selected.approval;
    }
  }
  if (authoredChat && (dramaticScript || authoredVerse || scholarlyNote || referenceTable || systemPanel || s.vertical || s.llm)) {
    toast('对白只支持单独的横排 EPUB；请关闭 LLM，不与其他清单合用。');
    return;
  }
  if (systemPanel && (dramaticScript || authoredVerse || scholarlyNote || referenceTable || s.vertical || s.llm)) {
    toast('系统面板只支持单独的横排 EPUB；请关闭 LLM，不与其他清单合用。');
    return;
  }
  if (systemPanel && (!systemPanel.size || systemPanel.size > 12 * 1024)) {
    toast('系统面板清单必须是非空的 UTF-8 JSON，且不超过 12 KiB。');
    return;
  }
  if (referenceTable && (dramaticScript || authoredVerse || scholarlyNote || s.vertical || s.llm)) {
    toast('参考表只支持单独的横排 EPUB；请关闭 LLM，不与其他清单合用。');
    return;
  }
  if (dramaticScript && (authoredVerse || scholarlyNote)) { toast('剧本清单不能与诗行或章末注释清单并用'); return; }
  const manifests = [dramaticScript, authoredVerse, scholarlyNote, referenceTable, systemPanel, authoredChat, authoredGlossary, authoredSelfCheck, authoredTimeline, lesson, publicHistory, annal, letter, epigraph, bibliography, procedure, sidenote, figure, figureCollection, figureIndex, parallel, witness, codeExample, research, mapPlate, composition].filter(Boolean);
  if (manifests.length) {
    if (manifests.some(manifest => !/\.json$/i.test(manifest.name) || !manifest.size || manifest.size > (manifest === bibliography ? 48 : (manifest === authoredGlossary || manifest === figureIndex || manifest === research) ? 32 : manifest === epigraph ? 8 : manifest === witness ? 12 : manifest === codeExample ? 20 : 16) * 1024)) {
      toast('选段清单须为非空 .json 文件，且不超过各清单标注的限制');
      return;
    }
    if (s.formats.length !== 1 || s.formats[0] !== 'epub' || s.page_ornament === 'segment') {
      toast('选段仅支持单独导出 EPUB，且不能使用逻辑页纹样');
      return;
    }
  }
  if (preflight && (!manifests.length || s.llm || state.file.size > 1024 * 1024 || !state.file.size)) {
    toast("检查选段需要清单、非空且不超过 1 MiB 的 TXT，并须关闭 LLM");
    return;
  }
  if (!preflight) { ++previewOperation; invalidateAuthoredPreflight(); }
  const operation = preflight ? null : invalidateJob();
  const fd = new FormData();
  const file = state.file;
  fd.append('file', file);
  if (dramaticScript) fd.append('dramatic_script_file', dramaticScript);
  if (authoredVerse) fd.append('authored_verse_file', authoredVerse);
  if (scholarlyNote) fd.append('scholarly_note_file', scholarlyNote);
  if (referenceTable) fd.append('reference_table_file', referenceTable);
  if (systemPanel) fd.append('authored_system_panel_file', systemPanel);
  if (authoredChat) fd.append('authored_chat_file', authoredChat);
  if (authoredGlossary) fd.append('authored_glossary_file', authoredGlossary);
  if (authoredSelfCheck) fd.append('authored_self_check_file', authoredSelfCheck);
  if (authoredTimeline) fd.append('authored_timeline_file', authoredTimeline);
  if (annal) fd.append('annal_record_file',annal);
  if (letter) fd.append('authored_letter_file',letter);
  if (epigraph) fd.append('authored_epigraph_file',epigraph);
  if (bibliography) fd.append('authored_bibliography_file',bibliography);
  if (procedure) fd.append('authored_procedure_file',procedure);
  if (sidenote) fd.append('authored_sidenote_file',sidenote);
  if (figure) fd.append('inline_figure_file',figure);
  if (figurePng) fd.append('inline_figure_png',figurePng);
  if (figureCollection) fd.append('inline_figure_collection_file', figureCollection);
  for (const png of collectionPngs) fd.append('inline_figure_collection_pngs', png);
  if (figureIndex) fd.append('figure_index_file', figureIndex);
  if (parallel) fd.append('parallel_text_file',parallel);
  if (witness) fd.append('authored_witness_file', witness);
  if (codeExample) fd.append('authored_code_example_file', codeExample);
  if (research) fd.append('authored_research_file', research);
  if (mapPlate) fd.append('authored_map_plate_file', mapPlate);
  if (publicHistory) {
    fd.append('public_history_file',publicHistory);
    if (!preflight && publicHistoryConfirmed) fd.append('public_history_confirmed','true');
  }
  if (lesson) {
    fd.append('illustrated_lesson_file',lesson);
    fd.append('illustrated_lesson_png',lessonPng);
  }
  if (composition) {
    fd.append('authored_composition_file', composition);
    for (const child of children) fd.append('authored_composition_children', child);
    if (compositionApproval) {
      fd.append('composition_approval', compositionApproval);
      fd.append('composition_confirmed', 'true');
    }
  }
  fd.append('style', s.style);
  fd.append('correct_level', String(s.correct_level));
  fd.append('cover', String(s.cover));
  fd.append('cover_style', s.cover_style);
  fd.append('title', s.title);
  fd.append('author', s.author);
  fd.append('formats', s.formats.join(','));
  fd.append('llm', String(!!s.llm));
  fd.append('llm_budget', s.llm_budget);
  fd.append('font_embed', s.font_embed);
  fd.append('font_body', s.font_body);
  fd.append('font_title', s.font_title);
  fd.append('font_format', s.font_format);
  fd.append('indent_mode', s.indent_mode);
  fd.append('page_ornament', s.page_ornament);
  fd.append('title_page', String(s.title_page));
  fd.append('vertical', String(s.vertical));

  if (preflight) {
    resetCompositionApproval();
    const revision = ++authoredPreflightRevision;
    const status = $('#authoredPreflightStatus');
    const current = () => revision === authoredPreflightRevision && state.file === file
      && JSON.stringify(getSettings()) === JSON.stringify(s)
      && $('#dramaticScriptFile').files[0] === dramaticScript
      && $('#authoredVerseFile').files[0] === authoredVerse
      && $('#scholarlyNoteFile').files[0] === scholarlyNote
      && $('#referenceTableFile').files[0] === referenceTable
      && $('#systemPanelFile').files[0] === systemPanel
      && $('#authoredChatFile').files[0] === authoredChat
      && $('#authoredGlossaryFile').files[0] === authoredGlossary
      && $('#authoredSelfCheckFile').files[0] === authoredSelfCheck
      && $('#authoredTimelineFile').files[0] === authoredTimeline
      && $('#illustratedLessonFile').files[0] === lesson && $('#illustratedLessonPng').files[0] === lessonPng
      && $('#publicHistoryFile').files[0] === publicHistory
      && $('#annalRecordFile').files[0] === annal
      && $('#authoredLetterFile').files[0] === letter
      && $('#authoredEpigraphFile').files[0] === epigraph
      && $('#authoredBibliographyFile').files[0] === bibliography
      && $('#authoredProcedureFile').files[0] === procedure
      && $('#authoredSidenoteFile').files[0] === sidenote
      && $('#inlineFigureFile').files[0] === figure && $('#inlineFigurePng').files[0] === figurePng
      && $('#figureCollectionFile').files[0] === figureCollection && $('#figureIndexFile').files[0] === figureIndex
      && $('#figureCollectionPngs').files.length === collectionPngs.length
      && collectionPngs.every((png, index) => $('#figureCollectionPngs').files[index] === png)
      && $('#parallelTextFile').files[0] === parallel
      && $('#authoredWitnessFile').files[0] === witness
      && $('#authoredCodeExampleFile').files[0] === codeExample
      && $('#authoredResearchFile').files[0] === research
      && $('#authoredMapPlateFile').files[0] === mapPlate
      && $('#authoredCompositionFile').files[0] === composition && sameChildren();
    status.textContent = "正在检查选段…";
    fd.append("authored_preflight", "true");
    try {
      const response = await fetch("/api/upload", {method: "POST", body: fd});
      const result = await response.json();
      if (current()) {
        status.textContent = response.ok && typeof result.message === "string"
          ? result.message : (typeof result.detail === "string" ? result.detail : "选段检查失败。");
        if (s.style === 'annotatedverse' && authoredVerse && scholarlyNote && response.ok
            && result.ready === true && result.checked_verse_and_note === true) {
          status.textContent += ' 诗行与章节尾注均已核对。';
        }
        if (publicHistory && response.ok && result.ready === true
            && Number.isInteger(result.checked_public_history_entries)
            && result.checked_public_history_entries >= 2 && result.checked_public_history_entries <= 8) {
          status.textContent += ' 已检查 ' + result.checked_public_history_entries + ' 条公开版本。';
        }
        if (letter && response.ok && result.ready === true && Number.isInteger(result.checked_letter_body_paragraphs)
            && result.checked_letter_body_paragraphs >= 1 && result.checked_letter_body_paragraphs <= 4) {
          status.textContent += ' 已核对日期、称呼、落款及 ' + result.checked_letter_body_paragraphs + ' 段正文。';
        }
        if (mapPlate && response.ok && result.ready === true && Number.isInteger(result.checked_map_legend_rows)
            && result.checked_map_legend_rows >= 2 && result.checked_map_legend_rows <= 8) {
          status.textContent += ' 已核对原图及 ' + result.checked_map_legend_rows + ' 条原稿图例。';
        }
        if (research && response.ok && result.ready === true && Number.isInteger(result.checked_research_articles)
            && result.checked_research_articles >= 1 && result.checked_research_articles <= 8) {
          status.textContent += ' 已核对 ' + result.checked_research_articles + ' 篇论文的原稿卷首。';
        }
        if (codeExample && response.ok && result.ready === true && result.checked_code_example === true) {
          status.textContent += ' 已核对题签、代码围栏和原稿说明；未运行代码。';
        }
        if (witness && response.ok && result.ready === true && result.checked_witnesses === 2) {
          status.textContent += ' 已核对两个底本；未生成或补写取舍理由。';
        }
        if (parallel && response.ok && result.ready === true && Number.isInteger(result.checked_parallel_pairs)
            && result.checked_parallel_pairs >= 1 && result.checked_parallel_pairs <= 16) {
          status.textContent += ' 已核对 ' + result.checked_parallel_pairs + ' 对原文和译文。';
        }
        if (figureCollection && response.ok && result.ready === true && result.checked_figure_count === collectionPngs.length) {
          status.textContent += ' 已核对 ' + result.checked_figure_count + ' 张插图。';
          if (figureIndex && Number.isInteger(result.checked_figure_index_entries)
              && result.checked_figure_index_entries >= 1 && result.checked_figure_index_entries <= collectionPngs.length) {
            status.textContent += ' 目录收录其中 ' + result.checked_figure_index_entries + ' 张。';
          }
        }
        if (figure && response.ok && result.ready === true
            && typeof result.checked_figure_png_sha256 === 'string' && /^[a-f0-9]{64}$/.test(result.checked_figure_png_sha256)) {
          status.textContent += ' 已核对的插图 SHA-256：' + result.checked_figure_png_sha256;
        }
        if (lesson && response.ok && result.ready === true
            && typeof result.checked_lesson_png_sha256 === 'string' && /^[a-f0-9]{64}$/.test(result.checked_lesson_png_sha256)) {
          status.textContent += ' 已核对的 PNG SHA-256：' + result.checked_lesson_png_sha256;
        }
        if (composition && response.ok && result.ready === true && typeof result.composition_approval === 'string' && /^[a-f0-9]{64}$/.test(result.composition_approval)) {
          approvedComposition = {file,plan:composition,children,settings:compositionOptions,approval:result.composition_approval};
          $('#compositionApprovalLabel').hidden = false;
        }
      }
    } catch { if (current()) status.textContent = "选段检查失败。"; }
    finally { if (revision === authoredPreflightRevision && !current()) invalidateAuthoredPreflight(); }
    return;
  }

  $('#btnStart').disabled = true;
  setProgress(0, '提交任务');
  setStatus('正在处理', true);
  try {
    const res = await fetch('/api/upload', { method: 'POST', body: fd });
    if (!res.ok) {
      const err = await res.json().catch(() => ({}));
      throw new Error(err.detail || ('HTTP ' + res.status));
    }
    const data = await res.json();
    if (operation !== jobOperation) return;
    if (typeof data.job_id !== 'string' || !data.job_id) throw new Error('未返回任务标识');
    state.jobId = data.job_id;
    submittedJob = { id: data.job_id, filename: file.name.slice(0, 160), formats: s.formats };
    poll(operation, data.job_id);
  } catch (e) {
    if (operation !== jobOperation) return;
    $('#btnStart').disabled = false;
    setStatus('提交失败', false);
    toast('提交失败：' + e.message);
  }
}

/* ---------------- 轮询进度 ---------------- */
async function poll(operation, polledId) {
  const current = () => operation === jobOperation && polledId === state.jobId;
  if (!current()) return;
  state.timer = null;
  const again = (delay) => {
    if (current()) state.timer = setTimeout(() => poll(operation, polledId), delay);
  };
  try {
    const res = await fetch('/api/jobs/' + encodeURIComponent(polledId));
    if (!current()) return;
    if (!res.ok) {
      if (res.status >= 500) again(1200);
      else failJobStatus();
      return;
    }
    const job = await res.json().catch(() => null);
    if (!current()) return;
    if (!job || job.id !== polledId || !['pending', 'running', 'done', 'error'].includes(job.status)
        || (job.status === 'done' && (!job.result || typeof job.result !== 'object'))) {
      failJobStatus();
      return;
    }
    const requestedFormats = submittedJob?.id === polledId ? submittedJob.formats : [];
    rememberTerminalJob(job, polledId);
    const stepIdx = STAGE_STEP[job.stage] != null ? STAGE_STEP[job.stage] : 0;
    setSteps(stepIdx, stepIdx - 1);
    setProgress(job.progress, job.stage_label || '处理中');
    setStatus(job.message || '处理中', true);

    if (job.status === 'done') {
      state.result = job.result;
      setProgress(1, '处理完成');
      setSteps(5, 5);
      setStatus('处理完成', false);
      $('#btnStart').disabled = false;
      renderResult(job.result, requestedFormats);
      toast('处理完成，共 ' + (job.result.chapter_count || 0) + ' 章');
      return;
    }
    if (job.status === 'error') {
      $('#btnStart').disabled = false;
      setStatus('处理失败', false);
      toast('处理失败：' + (job.error || '未知错误'), 4200);
      return;
    }
    again(500);
  } catch (e) {
    again(1200);
  }
}

/* ---------------- 结果渲染 ---------------- */
function renderResult(result, requestedFormats) {
  $('#reportActions').hidden = false;
  $('#viewUpload').classList.add('hidden');
  $('#viewResult').classList.remove('hidden');
  renderEpubCheckNotice(result);
  renderOutputFormatsNotice(requestedFormats, result.output_files);

  $('#metaTitle').textContent = result.book_title || '未命名书籍';
  $('#metaAuthor').textContent = (result.author || '佚名') + '　·　' + (result.encoding || '');
  $('#metaChars').textContent = (result.total_chars || 0).toLocaleString() + ' 字';

  const rep = result.report || {};
  renderPunctuationAdvice(rep.paired_punctuation_advice, "decoded_input_before_cleaning");
  const bySource = (rep.summary && rep.summary.by_source) || {};
  $('#stChapters').textContent = result.chapter_count || 0;
  $('#stRule').textContent = bySource.rule || 0;
  $('#stNgram').textContent = bySource.ngram || 0;
  $('#stTime').textContent = (result.elapsed || 0).toFixed(2);

  renderMeta(rep.meta || {}, rep.split_quality || {}, rep.clean_stats || {});
  renderTypo(rep.typography || {});
  renderChapters(rep.chapter_index || []);
  renderDiff(rep.chapters || [], rep.summary);
  renderCover(result);
  renderFiles(result);
  const llmRep = rep.llm || {};
  const llmOn = !!(llmRep.active || (llmRep.tasks && Object.keys(llmRep.tasks).length));
  $('#tabLlm').hidden = !llmOn;
  renderLlmReport(llmRep);
  switchTab('chapters');
}

function renderPunctuationAdvice(advice, basis) {
  const panel = $('#punctuationAdvice');
  const caption = $('#punctuationAdviceBasis');
  const list = $('#punctuationAdviceList');
  panel.hidden = true;
  caption.textContent = '';
  list.replaceChildren();
  const basisLabel = {
    decoded_input_before_cleaning: '位置按清洗前的解码原稿计算',
    preview_request_text: '位置按本次提交预览的原文本计算',
  }[basis];
  if (!basisLabel || advice?.source_basis !== basis) return;
  if (advice.state === 'not_checked') {
    const reasons = {source_limit: '文本超过检查上限', nesting_limit: '标点嵌套超过检查上限'};
    if (!Object.hasOwn(reasons, advice.reason)) return;
    caption.textContent = basisLabel + '；未检查：' + reasons[advice.reason] + '。';
    panel.hidden = false;
    return;
  }
  if (advice.state !== 'checked' || advice.offset_unit !== 'unicode_code_point' || !Array.isArray(advice.findings)) return;
  const labels = {unexpected_close: '结束标点不匹配', unclosed_open: '开始标点未闭合'};
  const scalar = value => typeof value === 'string' && value.length <= 2 && Array.from(value).length === 1;
  for (const finding of advice.findings.slice(0, 50)) {
    if (!finding || !Object.hasOwn(labels, finding.code)
        || !Number.isSafeInteger(finding.start) || finding.start < 0 || finding.start >= 512000
        || finding.end !== finding.start + 1 || !scalar(finding.token)) continue;
    const row = document.createElement('li');
    row.textContent = labels[finding.code] + '：' + finding.token + ' · [' + finding.start + ', ' + finding.end + ')'
      + (scalar(finding.expected) ? ' · 预期 ' + finding.expected : '');
    list.append(row);
  }
  if (!list.childElementCount) return;
  caption.textContent = basisLabel + '；以 Unicode 码点计，位置从 0 起算。'
    + (advice.truncated ? '最多显示前 50 条。' : '');
  panel.hidden = false;
}

function renderOutputFormatsNotice(requested = [], files = {}) {
  const notice = $('#outputFormatsNotice');
  const missing = requested.filter(fmt => !files?.[fmt]);
  notice.hidden = missing.length === 0;
  notice.textContent = notice.hidden ? '' : '未生成所选格式：' + missing.map(fmt => fmt.toUpperCase()).join('、')
    + '。请查看「产出文件」确认可下载的格式，并按需重试。';
}

function renderEpubCheckNotice(result) {
  const notice = $('#epubCheckNotice');
  const check = result?.epub_check;
  notice.hidden = check?.ok !== false;
  notice.textContent = '';
  if (notice.hidden) return;

  const knownItems = [
    ['mimetype', 'mimetype'],
    ['mimetype-content', 'mimetype-content'],
    ['mimetype-compression', 'MIME 条目不应压缩'],
    ['mimetype-order', 'MIME 条目不是 ZIP 中的首项'],
    ['META-INF/container.xml', 'META-INF/container.xml'],
    ['META-INF/container.xml#rootfile', '容器缺少出版包声明'],
    ['dcterms:modified', 'dcterms:modified'],
    [/^[^#:\\\r\n]+\.opf#spine(?::[^\r\n]*)?$/i, '出版包的阅读顺序声明无效'],
    [/^[^#:\\\r\n]+\.opf#nav$/i, '出版包的导航文件声明无效'],
    [/^[^#:\\\r\n]+\.x?html?#toc$/i, '导航文件缺少有效目录'],
    [/^[^#:\\\r\n]+\.x?html?#toc:[^\r\n]*$/i, '目录链接未指向有效正文'],
    ['EPUB/nav.xhtml', 'EPUB/nav.xhtml'],
    ['EPUB/cover.png', 'EPUB/cover.png'],
    ['EPUB/cover.jpg', 'EPUB/cover.jpg'],
  ];
  const findings = Array.isArray(check.missing) ? check.missing : [];
  const missing = knownItems.filter(([match]) => typeof match === 'string'
    ? findings.includes(match)
    : findings.some(item => typeof item === 'string' && match.test(item))
  ).map(([, label]) => label);
  const details = missing.length ? ' 已识别的异常项：' + missing.join('、') + '。' : '';
  const downloads = Object.keys(result.output_files || {}).length ? ' 已生成的文件仍可在「产出文件」下载。' : '';
  notice.textContent = '处理完成（EPUB 结构自检未通过；请查看检查详情）' + details
    + ' 这是本地结构自检，不是 EPUBCheck。提交前请用 EPUBCheck 检查并修复问题。' + downloads;
}

function renderMeta(meta, quality, clean) {
  const ml = $('#metaLine');
  const bits = [];
  if (meta.author) bits.push('作者 <b>' + escapeHtml(meta.author) + '</b>');
  if (meta.site) bits.push('来源水印 <b>' + escapeHtml(meta.site) + '</b>');
  if (meta.consumed_lines) bits.push('摘除元信息行 <b>' + meta.consumed_lines + '</b>');
  (meta.tags || []).forEach(t => bits.push('<span class="tag">' + escapeHtml(t) + '</span>'));
  ml.innerHTML = bits.join('　');
  ml.hidden = bits.length === 0;

  const sg = $('#structGrid');
  if (quality && quality.chapters) {
    $('#stVolumes').textContent = quality.volumes || 0;
    $('#stSections').textContent = quality.sections || 0;
    $('#stMedian').textContent = quality.median_len || 0;
    $('#stCoverage').textContent = Math.round((quality.coverage || 0) * 100) + '%';
    sg.hidden = false;
  } else {
    sg.hidden = true;
  }

  const cl = $('#cleanLine');
  if (clean && clean.lines_in) {
    cl.innerHTML =
      '水印整行删除 <b>' + (clean.ads_removed || 0) + '</b>　' +
      '段内水印剥离 <b>' + (clean.inline_ads_stripped || 0) + '</b>　' +
      '元信息行 <b>' + (clean.meta_removed || 0) + '</b>　' +
      '标题保护 <b>' + (clean.headings_protected || 0) + '</b>';
    cl.hidden = false;
  } else {
    cl.hidden = true;
  }
}

function renderChapters(list) {
  const ul = $('#chapterList');
  if (!list.length) {
    ul.innerHTML = '<li><span class="name">未识别到章节结构（整书作为单章处理）</span></li>';
    return;
  }
  ul.innerHTML = list.map((c, i) => {
    const lv = c.level === 1 ? '卷' : (c.level === 3 ? '节' : '章');
    return `
    <li class="lv-${c.level || 2}">
      <span class="idx">${String(i + 1).padStart(2, '0')}</span>
      <span class="name">${escapeHtml(c.title || ('第 ' + (i + 1) + ' 章'))}</span>
      <span class="badge">${lv}</span>
      <span class="len">${c.chars || 0} 字</span>
    </li>`;
  }).join('');
}

function segsToOriginal(segs) {
  return segs.map(s => s.changed
    ? `<del class="abf-del" title="${escapeHtml(s.note)}">${escapeHtml(s.text)}</del>`
    : escapeHtml(s.text)).join('');
}

function segsToCorrected(segs) {
  return segs.map(s => s.changed
    ? `<ins class="abf-ins" data-source="${escapeHtml(s.source)}" title="${escapeHtml(s.note)}">${escapeHtml(s.replacement)}</ins>`
    : escapeHtml(s.text)).join('');
}

function knownWithheld(summary) {
  const count = summary?.withheld_corrections;
  return Number.isSafeInteger(count) && count > 0 ? count : 0;
}

function correctionEvidenceIncomplete(summary) {
  return summary?.diff_complete === false || knownWithheld(summary) > 0;
}

function renderCorrectionEvidenceNotice(summary, chapterIncomplete = false) {
  const notice = $('#correctionEvidenceNotice');
  const partial = correctionEvidenceIncomplete(summary) || chapterIncomplete;
  notice.hidden = !partial;
  const withheld = knownWithheld(summary);
  notice.textContent = partial ? '校订明细不完整。仅显示能准确定位的校订，其余请以实际修订稿为准。'
    + (withheld ? '未列出 ' + withheld + ' 处。' : '') : '';
}

function exactChangedSegments(segments) {
  const rows = [];
  let previousEnd = 0;
  for (const row of (Array.isArray(segments) ? segments : [])) {
    if (row?.changed !== true || typeof row.text !== 'string' || typeof row.replacement !== 'string'
        || !Number.isSafeInteger(row.start) || !Number.isSafeInteger(row.end)
        || row.start < previousEnd || row.end < row.start) continue;
    let length = 0;
    for (const char of row.text) length += 1;
    if (row.end - row.start !== length || (!row.text.length && !row.replacement.length)) continue;
    rows.push(row);
    previousEnd = row.end;
  }
  return rows;
}

function partialDiffHtml(rows, render) {
  return rows.length ? rows.map(row => render([row])).join('<br>')
    : '<span>没有能准确定位的校订明细。</span>';
}

function renderDiff(chapterReports, summary) {
  const reports = Array.isArray(chapterReports) ? chapterReports.filter(Boolean) : [];
  const chapterIncomplete = reports.some(correctionEvidenceIncomplete);
  const partial = correctionEvidenceIncomplete(summary) || chapterIncomplete;
  renderCorrectionEvidenceNotice(summary, chapterIncomplete);
  const withFix = reports.filter(chapter => (Array.isArray(chapter.segments) && chapter.segments.length)
    || correctionEvidenceIncomplete(chapter));
  if (!withFix.length) {
    if (partial) {
      $('#diffOriginal').innerHTML = partialDiffHtml([], segsToOriginal);
      $('#diffCorrected').innerHTML = partialDiffHtml([], segsToCorrected);
      $('#diffSummary').textContent = '校订明细不完整 · 已定位 0 处';
    } else {
      $('#diffOriginal').innerHTML = '<span style="color:#a3a69b">本次未发现需要修正的内容。</span>';
      $('#diffCorrected').innerHTML = '<span style="color:#a3a69b">文本已通过规则层与统计层校验。</span>';
      $('#diffSummary').textContent = '未发现修正';
    }
    return;
  }
  const origHtml = [];
  const corrHtml = [];
  let total = 0;
  withFix.forEach(chapter => {
    const tooLittle = correctionEvidenceIncomplete(chapter) || (partial && chapter.diff_complete !== true);
    const native = Array.isArray(chapter.segments) ? chapter.segments : [];
    const rows = tooLittle ? exactChangedSegments(native) : native;
    const label = '<div class="diff-chapter">' + escapeHtml(chapter.title)
      + (tooLittle ? '（仅定位明细）' : '') + '</div>';
    origHtml.push(label, tooLittle ? partialDiffHtml(rows,segsToOriginal) : segsToOriginal(rows));
    corrHtml.push(label, tooLittle ? partialDiffHtml(rows,segsToCorrected) : segsToCorrected(rows));
    total += tooLittle ? rows.length : (chapter.count || 0);
  });
  $('#diffOriginal').innerHTML = origHtml.join('<br>');
  $('#diffCorrected').innerHTML = corrHtml.join('<br>');
  $('#diffSummary').textContent = partial ? '校订明细不完整 · 已定位 ' + total + ' 处'
    : '共 ' + withFix.length + ' 个章节发生改动 · 合计 ' + total + ' 处';
}
function renderCover(result, emptyMessage = '未生成封面') {
  const img = $('#coverImg');
  const empty = $('#coverPlaceholder');
  empty.hidden = !!result.cover_path;
  empty.textContent = result.cover_path ? '' : emptyMessage;
  if (result.cover_path) {
    img.src = `/api/jobs/${state.jobId}/cover?t=${Date.now()}`;
    img.style.display = '';
  } else {
    img.removeAttribute('src');
    img.style.display = 'none';
  }
}

const REVIEW_REQUEST_KEYS = ['schema', 'request_id', 'epub_sha256', 'epub_bytes', 'scope'];
const REVIEW_DECISIONS = {no_issue_observed:'未发现问题', revise:'建议修改', unable_to_review:'无法审阅'};
const REVIEW_ISSUES = {layout:'排版',content:'内容',accessibility:'无障碍',links:'链接',rights:'权利材料',other:'其他'};
function validReviewRequest(request) {
  return request?.schema === 'autobookforge.epub-review-request.v1' && request.scope === 'whole_epub'
    && typeof request.request_id === 'string' && /^[a-f0-9]{32}$/.test(request.request_id)
    && typeof request.epub_sha256 === 'string' && /^[a-f0-9]{64}$/.test(request.epub_sha256)
    && Number.isSafeInteger(request.epub_bytes) && request.epub_bytes > 0 && request.epub_bytes <= 32 * 1024 * 1024;
}
function validReviewDecision(decision, issues) {
  return typeof decision === 'string' && Object.hasOwn(REVIEW_DECISIONS, decision) && Array.isArray(issues) && issues.length <= 5
    && issues.every(issue => typeof issue === 'string' && Object.hasOwn(REVIEW_ISSUES, issue)) && new Set(issues).size === issues.length
    && (decision === 'revise') === (issues.length > 0);
}
function downloadReviewCard(card, filename) {
  const url = URL.createObjectURL(new Blob([JSON.stringify(card,null,2)+'\n'],{type:'application/json'}));
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}
function bindOfflineReviewer() {
  const requestInput = $('#reviewerRequest');
  const epubInput = $('#reviewerEpub');
  const verify = $('#reviewerVerify');
  const status = $('#reviewerStatus');
  const fieldset = $('#reviewerDecision');
  const reset = () => {
    verified = null;
    fieldset.disabled = true;
    status.textContent = '';
  };
  let verified = null;
  let busy = false;
  for (const input of [requestInput, epubInput]) input.addEventListener('change', reset);
  verify.addEventListener('click', async () => {
    if (busy) return;
    reset();
    const card = requestInput.files[0];
    const epub = epubInput.files[0];
    if (!card || !epub || !/\.json$/i.test(card.name) || !/\.epub$/i.test(epub.name)
        || !card.size || card.size > 4096 || !epub.size || epub.size > 32 * 1024 * 1024) {
      status.textContent = '请选择不超过 4 KiB 的请求卡和不超过 32 MiB 的 EPUB。';
      return;
    }
    const fresh = () => requestInput.files[0] === card && epubInput.files[0] === epub;
    verify.disabled = busy = true;
    status.textContent = '正在本地核对两份文件…';
    try {
      const raw = new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(await card.arrayBuffer());
      const request = JSON.parse(raw);
      // This schema is a flat object containing only ASCII primitive fields. Reject
      // escapes/duplicate keys and non-integer notation before relying on JSON.parse.
      const keys = Array.from(raw.matchAll(/"([a-z0-9_]+)"\s*:/g), match => match[1]);
      if (raw.includes('\\') || keys.length !== 5 || new Set(keys).size !== 5
          || !keys.every(key => REVIEW_REQUEST_KEYS.includes(key))
          || !/"epub_bytes"\s*:\s*[1-9][0-9]*\s*[,}]/.test(raw)
          || !validReviewRequest(request) || request.epub_bytes !== epub.size) throw new Error('bad review request');
      if (!globalThis.crypto?.subtle) {
        if (fresh()) status.textContent = '此浏览器上下文不能本地核验，请用 localhost 或安全连接打开。';
        return;
      }
      const digestBytes = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', await epub.arrayBuffer()));
      const digest = Array.from(digestBytes, x => x.toString(16).padStart(2,'0')).join('');
      if (!fresh()) return;
      if (digest !== request.epub_sha256) throw new Error('wrong EPUB bytes');
      verified = {request, card, epub};
      $('#reviewerDisposition').selectedIndex = 0;
      for (const check of $$('input[type=checkbox]',fieldset)) check.checked = false;
      fieldset.disabled = false;
      status.textContent = '请求卡和 EPUB 字节一致。请阅读该 EPUB 后手动填写建议。';
    } catch { if (fresh()) status.textContent = '请求卡无效，或 EPUB 与请求的字节不符。'; }
    finally {verify.disabled = busy = false;}
  });
  $('#reviewerDownload').addEventListener('click', () => {
    if (!verified || requestInput.files[0] !== verified.card || epubInput.files[0] !== verified.epub) return;
    const decision = $('#reviewerDisposition').value;
    const issues = $$('input[type=checkbox]:checked',fieldset).map(node => node.value);
    if (!validReviewDecision(decision,issues)) {
      status.textContent = '请选择有效结论；仅建议修改时选择 1–5 项问题类别。';
      return;
    }
    downloadReviewCard({...verified.request,schema:'autobookforge.epub-review-response.v1',decision,issues},
      'epub-review-response.json');
    status.textContent = '回复卡已生成；请自行交回，不会自动发送。';
  });
}
function roleReviewControls(job, current, readReceipt) {
  const node = document.createElement('li');
  node.dataset.epubReceipt = '';
  node.dataset.roleReview = '';
  node.hidden = true;
  node.style.display = 'none';
  const roleNames = {editorial:'编辑',proofreading:'校对',visual:'视觉',accessibility:'无障碍',delivery:'交付'};
  const baseRoles = ['editorial','proofreading','visual'];
  const group = document.createElement('fieldset');
  const legend = document.createElement('legend');
  legend.textContent = '分角色离线审阅';
  const intro = document.createElement('p');
  intro.textContent = '每轮包含编辑、校对和视觉三项，可增加无障碍及交付。角色只是分工，不认证身份，也不构成发布审批。';
  group.append(legend,intro);
  const optional = [];
  for (const key of ['accessibility','delivery']) {
    const label = document.createElement('label');
    const check = document.createElement('input');
    check.type = 'checkbox';
    label.append(check, document.createTextNode(' ' + roleNames[key]));
    group.append(label,document.createTextNode(' '));
    optional.push([key,check]);
  }
  const generate = document.createElement('button');
  generate.type = 'button';
  generate.className = 'chip';
  generate.textContent = '生成角色审阅请求包';
  const download = document.createElement('button');
  download.type = 'button';
  download.className = 'chip';
  download.textContent = '下载角色请求 ZIP';
  download.hidden = true;
  const status = document.createElement('p');
  status.setAttribute('role','status');
  status.style.overflowWrap = 'anywhere';
  node.append(group,generate,download,status);
  let requestGeneration = 0;
  let built = null;
  const reset = () => {
    ++requestGeneration;
    built = null;
    generate.disabled = false;
    download.hidden = true;
    download.disabled = false;
    status.textContent = '';
  };
  for (const [,check] of optional) check.addEventListener('change',reset);
  generate.addEventListener('click',async () => {
    const receipt = readReceipt();
    if (!current() || !receipt) return;
    reset();
    const version = requestGeneration;
    const roles = [...baseRoles,...optional.filter(([,check])=>check.checked).map(([key])=>key)];
    const fresh = () => current() && readReceipt() === receipt && requestGeneration === version;
    generate.disabled = true;
    status.textContent = '正在生成本地角色请求包…';
    try {
      const url = '/api/jobs/' + encodeURIComponent(job) + '/artifact-role-review-round?sha256='
        + receipt.sha256 + '&roles=' + encodeURIComponent(roles.join(','));
      const response = await fetch(url,{method:'POST',cache:'no-store'});
      const packet = await response.json();
      if (!fresh()) return;
      if (!response.ok || packet?.schema !== 'autobookforge.web-role-review-round-bundle.v1' || packet.job_id !== job
          || packet.sha256 !== receipt.sha256 || packet.bytes !== receipt.bytes
          || !Array.isArray(packet.roles) || packet.roles.length !== roles.length || !roles.every((role,i)=>packet.roles[i]===role)
          || typeof packet.round_sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(packet.round_sha256)
          || packet.reviewer_identity_verified !== false
          || packet.publication_approved !== false || !Number.isSafeInteger(packet.zip_bytes) || packet.zip_bytes <= 0
          || packet.zip_bytes > 16384 || typeof packet.zip_base64 !== 'string' || packet.zip_base64.length > 21848) {
        status.textContent = '无法核对当前 EPUB 的角色请求包。';
        return;
      }
      const text = atob(packet.zip_base64);
      if (text.length !== packet.zip_bytes || !text.startsWith('PK\x03\x04')) {
        status.textContent = '请求包的 ZIP 数据无效。';
        return;
      }
      built = {receipt,version,sha:packet.round_sha256,bytes:Uint8Array.from(text,c=>c.charCodeAt(0))};
      download.hidden = false;
      status.textContent = '已准备 ' + roles.map(role=>roleNames[role]).join('、') + '。轮次 SHA-256：' + built.sha
        + '。ZIP 不含 EPUB；下载后请自行分发对应角色请求卡和同一 EPUB。';
    } catch { if (fresh()) status.textContent = '无法生成角色请求包。'; }
    finally { if (fresh()) generate.disabled = false; }
  });
  download.addEventListener('click',async () => {
    const bundle = built;
    if (!current() || !bundle || readReceipt() !== bundle.receipt) return;
    const fresh = () => current() && built === bundle && readReceipt() === bundle.receipt && requestGeneration === bundle.version;
    download.disabled = true;
    try {
      const response = await fetch('/api/jobs/' + encodeURIComponent(job) + '/artifact-receipt',{cache:'no-store'});
      const latest = await response.json();
      if (!fresh()) return;
      if (!response.ok || latest?.schema !== 'autobookforge.epub-byte-receipt.v1' || latest.job_id !== job || latest.format !== 'epub'
          || latest.sha256 !== bundle.receipt.sha256 || latest.bytes !== bundle.receipt.bytes) {
        reset();
        status.textContent = '当前 EPUB 已改变。请重新核对文件并生成新的审阅轮次。';
        return;
      }
      const url = URL.createObjectURL(new Blob([bundle.bytes],{type:'application/zip'}));
      const link = document.createElement('a');
      link.href = url;
      link.download = 'epub-role-review-' + bundle.sha.slice(0,12) + '.zip';
      link.click();
      setTimeout(()=>URL.revokeObjectURL(url),0);
      status.textContent = '已生成本地下载。手动分发角色请求卡；返回后可使用本地审阅工具汇总。轮次 SHA-256：' + bundle.sha;
    } catch { if (fresh()) status.textContent = '无法重新核对 EPUB；没有下载请求包。'; }
    finally { if (fresh()) download.disabled = false; }
  });
  return {node,reset,show:()=>{ node.hidden = false; node.style.display = 'block'; }};
}

function authorReviewControls(job, current, readReceipt) {
  const node = document.createElement('li');
  node.dataset.epubReceipt = '';
  const create = document.createElement('button');
  create.type = 'button';
  create.className = 'chip';
  create.textContent = '生成并下载审阅请求卡';
  const group = document.createElement('div');
  group.hidden = true;
  const title = document.createElement('label');
  title.textContent = '导入本轮审阅回复卡 ';
  const responseFile = document.createElement('input');
  responseFile.type = 'file';
  responseFile.accept = '.json,application/json';
  title.append(responseFile);
  const check = document.createElement('button');
  check.type = 'button';
  check.className = 'chip';
  check.textContent = '核对本轮回复';
  group.append(title,check);
  const status = document.createElement('p');
  status.setAttribute('role','status');
  node.append(create,group,status);
  let request = null;
  let version = 0;
  let responseVersion = 0;
  const clear = () => {
    version++;
    responseVersion++;
    request = null;
    group.hidden = true;
    create.disabled = false;
    check.disabled = false;
    responseFile.value = '';
    status.textContent = '';
  };
  const reset = () => {
    clear();
    node.style.display = 'none';
    node.hidden = true;
  };
  reset();
  const show = () => { node.style.display = 'block'; node.hidden = false; };
  responseFile.addEventListener('change', () => {
    responseVersion++;
    check.disabled = false;
    status.textContent = '';
  });
  create.addEventListener('click', async () => {
    const receipt = readReceipt();
    if (!current() || !receipt) return;
    clear();
    const id = version;
    const fresh = () => current() && readReceipt() === receipt && id === version;
    create.disabled = true;
    status.textContent = '正在准备审阅请求卡…';
    try {
      const body = new FormData();
      body.append('sha256',receipt.sha256);
      const fetched = await fetch('/api/jobs/'+encodeURIComponent(job)+'/artifact-review-request',
        {method:'POST',cache:'no-store',body});
      const card = await fetched.json();
      if (!fresh()) return;
      if (!fetched.ok || !validReviewRequest(card) || card.job_id !== job
          || card.epub_sha256 !== receipt.sha256 || card.epub_bytes !== receipt.bytes) {
        status.textContent = '无法为当前 EPUB 生成请求卡。请重新核对指纹。';
        return;
      }
      request = Object.fromEntries(REVIEW_REQUEST_KEYS.map(key => [key,card[key]]));
      downloadReviewCard(request,'epub-review-request.json');
      group.hidden = false;
      status.textContent = '请求卡已生成。请自行分享请求卡和同一份 EPUB；刷新页面会结束本轮。';
    } catch {if (fresh()) status.textContent = '无法生成本轮审阅请求卡。';}
    finally {if (fresh()) create.disabled = false;}
  });
  check.addEventListener('click', async () => {
    const receipt = readReceipt();
    const selected = responseFile.files[0];
    const expected = request;
    if (!current() || !receipt || !expected) return;
    if (!selected || !/\.json$/i.test(selected.name) || !selected.size || selected.size > 4096) {
      status.textContent = '请选择不超过 4 KiB 的回复卡。';
      return;
    }
    const generation = ++responseVersion;
    const fresh = () => current() && readReceipt() === receipt && request === expected
      && responseVersion === generation && responseFile.files[0] === selected;
    check.disabled = true;
    status.textContent = '正在核对本轮回复…';
    try {
      const body = new FormData();
      body.append('sha256',receipt.sha256);
      body.append('request_card',JSON.stringify(expected));
      body.append('response_card',selected);
      const fetched = await fetch('/api/jobs/'+encodeURIComponent(job)+'/artifact-review-response',
        {method:'POST',cache:'no-store',body});
      const reply = await fetched.json();
      if (!fresh()) return;
      if (!fetched.ok || reply?.schema !== 'autobookforge.epub-review-response.v1' || reply.job_id !== job
          || !REVIEW_REQUEST_KEYS.filter(key => key !== 'schema').every(key => reply[key] === expected[key])
          || !validReviewDecision(reply.decision,reply.issues)) {
        status.textContent = '回复卡无效，或与本轮和当前 EPUB 不匹配。';
        return;
      }
      status.textContent = '本轮回复已核对：' + REVIEW_DECISIONS[reply.decision]
        + (reply.issues.length ? '（' + reply.issues.map(issue => REVIEW_ISSUES[issue]).join('、') + '）' : '')
        + '。这是审阅建议，不认证身份，也不会发布。';
    } catch {if (fresh()) status.textContent = '无法核对本轮回复卡。';}
    finally {if (fresh()) check.disabled = false;}
  });
  return {node,reset,show};
}
function normalizeEnteredIsbn(raw) {
  const digits = raw.replace(/[ -]/g, '');
  if (raw.length > 36 || !/^97[89][0-9]{10}$/.test(digits)
      || Array.from(digits).reduce((sum, digit, i) => sum + Number(digit) * (i % 2 ? 3 : 1), 0) % 10 !== 0) return null;
  return digits;
}
function tocPreflightControls(artifactJob,current,getReceipt) {
  const node = document.createElement('section');
  node.dataset.epubTocPreflight = '';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'chip';
  button.textContent = '检查 EPUB 目录链接';
  const status = document.createElement('p');
  status.setAttribute('role','status');
  const reset = () => {button.disabled = false; status.textContent = '';};
  node.append(button,status);
  const labels = Object.freeze({
    'unsupported-toc-target':'存在本检查不支持的目录目标',
    'toc-target-not-in-xhtml-spine':'目录目标不在 XHTML 阅读顺序中',
    'missing-or-ambiguous-toc-fragment':'目录锚点不存在或不唯一',
    'package-outside-toc-probe-scope-or-unreadable':'导航文件无法读取或不在检查范围内',
  });
  button.addEventListener('click',async () => {
    const receipt = getReceipt();
    if (!current() || !receipt) return;
    const fresh = () => current() && getReceipt() === receipt;
    const unavailable = '无法核对当前 EPUB 的目录链接。请重新核对文件指纹。';
    button.disabled = true;
    status.textContent = '正在核对当前 EPUB 的本地目录链接。';
    try {
      const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob)
        + '/artifact-toc-preflight?sha256=' + receipt.sha256,{cache:'no-store'});
      const report = await response.json();
      if (!fresh()) return;
      const findings = report?.findings;
      const checked = report?.checked;
      if (!response.ok || report?.schema !== 'autobookforge.epub-local-toc-preflight.v1'
          || report.job_id !== artifactJob || report.sha256 !== receipt.sha256 || report.bytes !== receipt.bytes
          || report.publication_approved !== false || !Number.isInteger(checked) || checked < 0 || checked > 2048
          || !Array.isArray(findings) || findings.length > Object.keys(labels).length
          || !findings.every(code => typeof code === 'string' && Object.hasOwn(labels,code))
          || new Set(findings).size !== findings.length || report.ok !== (findings.length === 0)
          || (report.ok && checked === 0)) {
        status.textContent = unavailable;
        return;
      }
      status.textContent = (report.ok ? '本地目标均可解析（' + checked + ' 项）'
        : '目录待核对：' + findings.map(code => labels[code]).join('；'))
        + '。仅检查 EPUB 3 包内目录目标，不实测阅读器，不构成发布批准。';
    } catch { if (fresh()) status.textContent = unavailable; }
    finally { if (fresh()) button.disabled = false; }
  });
  return {node,reset};
}

function pageNavigationControls(artifactJob,current,getReceipt) {
  const node = document.createElement('section');
  node.dataset.epubPageNavigation = '';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'chip';
  button.textContent = '检查 EPUB 页列表';
  const status = document.createElement('p');
  status.setAttribute('role','status');
  node.append(button,status);
  const reset = () => {button.disabled = false; status.textContent = '';};
  const labels = Object.freeze({
    duplicate_page_list:'页列表重复', unsupported_list_shape:'结构不受支持',
    missing_label:'缺少页标签', unsupported_target:'目标不受支持',
    duplicate_destination:'目标重复', ambiguous_target:'目标不唯一',
    missing_target:'目标不存在', hidden_target:'目标被隐藏',
    unmarked_target:'目标未标记为分页点', reading_order:'分页顺序不一致',
  });
  button.addEventListener('click',async () => {
    const receipt = getReceipt();
    if (!current() || !receipt) return;
    const fresh = () => current() && getReceipt() === receipt;
    const unavailable = '无法核对页列表。';
    button.disabled = true;
    status.textContent = '正在核对页列表。';
    try {
      const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob)
        + '/artifact-page-navigation?sha256=' + receipt.sha256,{cache:'no-store'});
      const report = await response.json();
      if (!fresh()) return;
      const {findings,checked,finding_count:count,state} = report ?? {};
      if (!response.ok || report?.schema !== 'autobookforge.epub-page-navigation.v1'
          || report.job_id !== artifactJob || report.sha256 !== receipt.sha256 || report.bytes !== receipt.bytes
          || report.accessibility_certified !== false || !Number.isInteger(checked) || checked < 0 || checked > 2048
          || !Number.isInteger(count) || count < 0 || count > 6144
          || !Array.isArray(findings) || findings.length !== Math.min(count,32)
          || report.findings_truncated !== (count > 32)
          || !findings.every(row => row && typeof row.code === 'string' && Object.hasOwn(labels,row.code)
            && (row.entry === undefined || (Number.isInteger(row.entry) && row.entry >= 1 && row.entry <= 2048)))
          || (state === 'not_declared' ? checked !== 0 || count !== 0
            : state === 'pass' ? checked === 0 || count !== 0 : state !== 'hold' || count === 0)) {
        status.textContent = unavailable;
        return;
      }
      status.textContent = (state === 'not_declared' ? '未声明页列表，未核验分页目标'
        : state === 'pass' ? '已核对分页目标：' + checked
        : '页列表待核对：' + findings.map(row =>
          (row.entry === undefined ? '' : '#' + row.entry + ' ') + labels[row.code]).join('；'))
        + '。仅检查静态导航，未验证阅读器或无障碍合规。';
    } catch { if (fresh()) status.textContent = unavailable; }
    finally { if (fresh()) button.disabled = false; }
  });
  return {node,reset};
}

function spineLanguageControls(artifactJob,current,getReceipt) {
  const node = document.createElement('section');
  node.dataset.spineLanguage = '';
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'chip';
  button.textContent = '检查阅读顺序文档语言';
  const status = document.createElement('p');
  status.setAttribute('role','status');
  const reset = () => {button.disabled = false; status.textContent = '';};
  node.append(button,status);
  button.addEventListener('click',async () => {
    const receipt = getReceipt();
    if (!current() || !receipt) return;
    const fresh = () => current() && getReceipt() === receipt;
    const unavailable = '无法核对当前 EPUB 的文档语言。请重新核对文件指纹。';
    button.disabled = true;
    status.textContent = '正在核对当前 EPUB 的 XHTML 根语言声明。';
    try {
      const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob)
        + '/artifact-spine-language?sha256=' + receipt.sha256,{cache:'no-store'});
      const report = await response.json();
      if (!fresh()) return;
      const documents = report?.spine_documents;
      const check = Array.isArray(report?.checks) && report.checks.length === 1 ? report.checks[0] : null;
      const count = check?.findings;
      const places = check?.locations;
      const expectedState = count === 0 ? 'pass' : 'hold';
      if (!response.ok || report?.schema !== 'autobookforge.epub-spine-language-advisory.v1'
          || report.job_id !== artifactJob || report.sha256 !== receipt.sha256 || report.bytes !== receipt.bytes
          || report.accessibility_certified !== false || !Number.isInteger(documents) || documents < 1 || documents > 256
          || check?.id !== 'spine_document_language' || check.examined !== documents || check.not_checked !== 0
          || !Number.isInteger(count) || count < 0 || count > documents
          || report.state !== expectedState || check.state !== expectedState
          || !Array.isArray(places) || places.length !== Math.min(count,8) || check.locations_truncated !== (count > 8)
          || !places.every((place,index) => place?.scope === 'spine' && place.tag === 'html' && place.tag_ordinal === 1
            && Number.isInteger(place.spine_ordinal) && place.spine_ordinal > (index ? places[index-1].spine_ordinal : 0)
            && place.spine_ordinal <= documents)) {
        status.textContent = unavailable;
        return;
      }
      const summary = count === 0 ? '未发现问题' : '有 ' + count + ' 项待核对';
      const locations = places.length ? '。位置：' + places.map(place => '阅读顺序第 ' + place.spine_ordinal + ' 项').join('、')
        + (check.locations_truncated ? '（仅显示前 8 项）' : '') : '';
      status.textContent = '已检查 ' + documents + ' 份 XHTML：' + summary + locations
        + '。仅检查根节点 lang / xml:lang 是否存在、格式一致；不识别正文语言，不构成无障碍认证。';
    } catch { if (fresh()) status.textContent = unavailable; }
    finally { if (fresh()) button.disabled = false; }
  });
  return {node,reset};
}

function deliveryPreflightControls(job, current, readReceipt) {
  const node = document.createElement('li');
  node.dataset.epubReceipt = '';
  const label = document.createElement('label');
  label.textContent = '交付总预检 ISBN-13（可选） ';
  const expected = document.createElement('input');
  expected.type = 'text';
  expected.inputMode = 'numeric';
  expected.maxLength = 36;
  label.append(expected);
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'chip';
  button.textContent = '运行交付总预检';
  const status = document.createElement('p');
  status.setAttribute('role','status');
  const rows = document.createElement('ul');
  node.append(label,button,status,rows);
  let revision = 0;
  const invalidate = () => {
    revision++;
    button.disabled = false;
    status.textContent = '';
    rows.replaceChildren();
  };
  expected.addEventListener('input',invalidate);
  const reset = () => {
    invalidate();
    node.hidden = true;
    node.style.display = 'none';
    expected.value = '';
  };
  reset();
  const show = () => {node.hidden = false;node.style.display = 'block';};
  button.addEventListener('click', async () => {
    const receipt = readReceipt();
    if (!current() || !receipt) return;
    invalidate();
    const raw = expected.value;
    const isbn = raw.trim() ? normalizeEnteredIsbn(raw) : '';
    if (isbn === null) {
      status.textContent = '可留空；如填写，请只输入一个有效的 ISBN-13。';
      return;
    }
    const generation = revision;
    const fresh = () => current() && readReceipt() === receipt && revision === generation && expected.value === raw;
    button.disabled = true;
    status.textContent = '正在核对同一份 EPUB 的本地交付项目…';
    try {
      const body = new FormData();
      body.append('sha256',receipt.sha256);
      if (isbn) body.append('expected_isbn13',isbn);
      const result = await fetch('/api/jobs/'+encodeURIComponent(job)+'/artifact-delivery-preflight',
        {method:'POST',cache:'no-store',body});
      const data = await result.json();
      if (!fresh()) return;
      const stages = {pass:'通过',hold:'暂缓',unavailable:'无法检查'};
      const isbnStates = {skipped:'未填写，未检查',match:'元数据一致',missing:'缺少明确的 ISBN 声明',
        mismatch:'元数据不一致',ambiguous:'存在多个或歧义声明',unavailable:'无法检查'};
      const count = value => Number.isSafeInteger(value) && value >= 0 && value <= 100000;
      const ready = data?.channel?.state==='pass' && data?.accessibility?.state==='pass'
        && ['match','skipped'].includes(data?.isbn?.state);
      if (!result.ok || data?.schema !== 'autobookforge.epub-delivery-preflight.v1'
          || data.job_id !== job || data.sha256 !== receipt.sha256 || data.bytes !== receipt.bytes
          || data.state !== (ready?'pass':'hold') || data.receipt?.state !== 'pass'
          || data.channel?.preset !== 'local-editorial-epub' || !['pass','hold'].includes(data.channel.state)
          || !Object.hasOwn(stages,data.accessibility?.state) || !Object.hasOwn(isbnStates,data.isbn?.state)
          || (data.accessibility.state !== 'unavailable' && (!count(data.accessibility.findings) || !count(data.accessibility.not_checked)))
          || (isbn ? (data.isbn.state === 'skipped' || data.isbn.expected_isbn13 !== isbn)
            : (data.isbn.state !== 'skipped' || Object.hasOwn(data.isbn,'expected_isbn13')))) {
        status.textContent = '无法核对当前 EPUB。请重新核对指纹。';
        return;
      }
      status.textContent = (ready?'已查范围内通过':'本地交付预检暂缓')
        + '。不会自动修复、上传或发布；不代表 EPUBCheck、WCAG 或平台验收。';
      const a11y = data.accessibility;
      const texts = ['文件指纹：一致（'+receipt.bytes+' 字节）',
        '本地审阅交付预设：'+stages[data.channel.state],
        '静态无障碍线索：'+stages[a11y.state]+(a11y.state==='unavailable'?'':'；待核对 '+a11y.findings+'，未检查 '+a11y.not_checked),
        'ISBN：'+isbnStates[data.isbn.state]];
      for (const text of texts) {
        const item = document.createElement('li');
        item.style.display = 'list-item';
        item.textContent = text;
        rows.append(item);
      }
    } catch {if (fresh()) status.textContent = '无法完成当前 EPUB 的交付总预检。';}
    finally {if (fresh()) button.disabled = false;}
  });
  return {node,reset,show};
}
function inertEpubFrame(page) {
  const frame = document.createElement('iframe');
  frame.setAttribute('sandbox', '');
  frame.setAttribute('referrerpolicy', 'no-referrer');
  frame.title = page.title || 'EPUB 文字结构';
  frame.style.width = '100%';
  frame.style.height = '18rem';
  frame.srcdoc = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; base-uri 'none'; form-action 'none'">` + page.html;
  return frame;
}

function metadataReviewControls(job, current, readReceipt) {
  const row = document.createElement('li');
  row.dataset.epubReceipt = '';
  row.dataset.metadataReview = '';
  const details = document.createElement('details');
  const summary = document.createElement('summary');
  summary.textContent = '核对交付书目信息';
  const guide = document.createElement('p');
  guide.textContent = '填你希望成书包含的字段。区分大小写，保留首尾空格；留空不查。核对只发送摘要，不判断出版或版权状态。';
  const labels = {title:'书名',creator:'署名',publisher:'出版方',rights:'权利声明'};
  const fields = new Map();
  const button = document.createElement('button');
  button.type = 'button';
  button.textContent = '核对所填字段';
  const status = document.createElement('p');
  status.setAttribute('role','status');
  const results = document.createElement('ul');
  let generation = 0;
  const clear = () => {
    generation++;
    button.disabled = false;
    status.textContent = '';
    results.replaceChildren();
  };
  details.append(summary,guide);
  for (const field of Object.keys(labels)) {
    const input = document.createElement('input');
    input.type = 'text';
    input.maxLength = 1024;
    input.dataset.metadataField = field;
    input.addEventListener('input',clear);
    const label = document.createElement('label');
    label.append(labels[field] + '（可选）', input);
    fields.set(field,input);
    details.append(label);
  }
  details.append(button,status,results);
  row.append(details);
  const reset = () => {
    row.hidden = true;
    row.style.display = 'none';
    details.open = false;
    for (const input of fields.values()) input.value = '';
    clear();
  };
  reset();
  button.addEventListener('click',async () => {
    const receipt = readReceipt();
    if (!current() || !receipt || row.hidden || button.disabled) return;
    clear();
    const issued = generation;
    const fresh = () => current() && readReceipt() === receipt && generation === issued;
    const encoder = new TextEncoder();
    const selected = [...fields].filter(([,input])=>input.value.length)
      .map(([field,input])=>[field,encoder.encode(input.value)]);
    if (!selected.length || selected.some(([,bytes])=>bytes.length > 1024) || !globalThis.crypto?.subtle) {
      status.textContent = '请填写至少一项，每项不超过 1 KiB，并确认浏览器可计算 SHA-256。';
      return;
    }
    button.disabled = true;
    status.textContent = '正在核对当前 EPUB 的已选书目信息…';
    try {
      const form = new FormData();
      form.set('sha256',receipt.sha256);
      for (const [field,data] of selected) {
        const bytes = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256',data));
        if (!fresh()) return;
        form.set(field + '_sha256',Array.from(bytes,x=>x.toString(16).padStart(2,'0')).join(''));
      }
      const response = await fetch('/api/jobs/' + encodeURIComponent(job) + '/artifact-metadata-review',
        {method:'POST',body:form,cache:'no-store'});
      const report = await response.json();
      if (!fresh()) return;
      const states = {match:'一致',mismatch:'不一致',missing:'包内缺少此字段',ambiguous:'包内有多个声明，未判定',
        unsupported:'包内不是可核对的单行文字'};
      if (!response.ok || report?.schema !== 'autobookforge.epub-metadata-review.v1'
          || report.job_id !== job || report.sha256 !== receipt.sha256 || report.bytes !== receipt.bytes
          || report.publication_approved !== false || !Array.isArray(report.checks)
          || report.checks.length !== selected.length
          || !selected.every(([field],i)=>report.checks[i]?.field===field && Object.hasOwn(states,report.checks[i].state))
          || report.state !== (report.checks.every(check=>check.state==='match')?'match':'hold')) {
        status.textContent = '无法核对这份 EPUB 的书目信息。请重新核对文件指纹。';
        return;
      }
      status.textContent = (report.state==='match'?'所填字段一致。':'所填字段需复核。') + '未填写的字段没有检查。';
      for (const check of report.checks) {
        const line = document.createElement('li');
        line.textContent = labels[check.field] + '：' + states[check.state];
        results.append(line);
      }
    } catch { if (fresh()) status.textContent = '无法核对书目信息。'; }
    finally { if (fresh()) button.disabled = false; }
  });
  return {node:row,reset,show:()=>{row.hidden=false;row.style.display='block';}};
}

function renderFiles(result, emptyMessage = '无产出文件') {
  const ul = $('#fileList');
  const files = result.output_files || {};
  const keys = Object.keys(files);
  if (!keys.length) {
    ul.innerHTML = '<li><span class="fname">' + escapeHtml(emptyMessage) + '</span></li>';
    return;
  }
  ul.innerHTML = keys.map(fmt => `
    <li>
      <span class="fmt">${fmt.toUpperCase()}</span>
      <span class="fname">${escapeHtml(files[fmt].split(/[\\/]/).pop())}</span>
      <a href="/api/jobs/${state.jobId}/download?fmt=${encodeURIComponent(fmt)}">下载</a>
    </li>`).join('');
  if (keys.includes('epub')) {
    const index = keys.indexOf('epub');
    const row = ul.children[index];
    const artifactJob = state.jobId;
    const operation = jobOperation;
    const current = () => row.isConnected && artifactJob && state.jobId === artifactJob && jobOperation === operation;
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'chip';
    button.dataset.epubReceipt = '';
    button.textContent = '核对 EPUB 指纹';
    const status = document.createElement('span');
    status.setAttribute('role', 'status');
    status.dataset.epubReceipt = '';
    status.style.overflowWrap = 'anywhere';
    const inspect = document.createElement('button');
    inspect.type = 'button';
    inspect.className = 'chip';
    inspect.hidden = true;
    inspect.dataset.epubReceipt = '';
    inspect.textContent = '查看 EPUB 阅读顺序';
    const details = document.createElement('li');
    details.hidden = true;
    details.dataset.epubReceipt = '';
    details.style.display = 'none';
    const heading = document.createElement('p');
    heading.setAttribute('role', 'status');
    const chapters = document.createElement('ol');
    const chapterStatus = document.createElement('p');
    chapterStatus.setAttribute('role', 'status');
    const chapterView = document.createElement('div');
    details.append(heading, chapters, chapterStatus, chapterView);
    let activeReceipt = null;
    let verifiedDownload = null;
    const authorReview = authorReviewControls(artifactJob,current,() => activeReceipt);
    const roleReview = roleReviewControls(artifactJob,current,() => activeReceipt);
    const delivery = deliveryPreflightControls(artifactJob,current,() => activeReceipt);
    const metadataReview = metadataReviewControls(artifactJob,current,() => activeReceipt);
    const channel = document.createElement('li');
    channel.dataset.epubReceipt = '';
    channel.hidden = true;
    channel.style.display = 'none';
    const channelButton = document.createElement('button');
    channelButton.type = 'button';
    channelButton.className = 'chip';
    channelButton.textContent = '检查本地审阅交付';
    const channelStatus = document.createElement('p');
    channelStatus.setAttribute('role', 'status');
    const channelChecks = document.createElement('ul');
    channel.append(channelButton, channelStatus, channelChecks);
    let channelExport = null;
    const resetChannelExport = () => {
      channelExport?.remove();
      channelExport = null;
    };
    const runChannelCheck = async (save = null) => {
      const receipt = activeReceipt;
      if (!current() || !receipt || channelButton.disabled
          || (save && (channelExport !== save || !save.isConnected))) return;
      const fresh = () => current() && activeReceipt === receipt && (!save || channelExport === save);
      if (!save) resetChannelExport();
      channelButton.disabled = true;
      if (save) save.disabled = true;
      channelStatus.textContent = save ? '正在重新核对 EPUB 并检查…' : '正在按本地审阅预设检查…';
      channelChecks.replaceChildren();
      try {
        const preset = 'local-editorial-epub';
        const url = '/api/jobs/' + encodeURIComponent(artifactJob)
          + '/artifact-channel-preflight?sha256=' + receipt.sha256 + '&preset=' + preset;
        const response = await fetch(url, {cache: 'no-store'});
        const check = await response.json();
        if (!fresh()) return;
        const rules = {size_at_most_16_mib: '文件不超过 16 MiB',
          first_stored_mimetype: '首个条目为未压缩 EPUB 类型标记',
          local_xhtml_spine: '本地 XHTML 阅读顺序可核对'};
        if (!response.ok || check?.schema !== 'autobookforge.epub-channel-preflight.v1'
            || check.job_id !== artifactJob || check.preset !== preset
            || check.sha256 !== receipt.sha256 || check.bytes !== receipt.bytes
            || !Array.isArray(check.checks) || check.checks.length !== 3
            || !Object.keys(rules).every(id => check.checks.filter(rule => rule?.id === id
              && ['pass', 'hold'].includes(rule.state)).length === 1)
            || check.state !== (check.checks.every(rule => rule.state === 'pass') ? 'pass' : 'hold')) {
          resetChannelExport();
          channelStatus.textContent = '无法检查当前 EPUB。请重新核对指纹。';
          return;
        }
        channelStatus.textContent = (check.state === 'pass' ? '本地审阅预设通过。' : '本地审阅预设暂缓。')
          + '这不是 EPUBCheck 或平台审核；没有上传或发布文件。';
        for (const rule of check.checks) {
          const line = document.createElement('li');
          line.style.display = 'list-item';
          line.textContent = (rule.state === 'pass' ? '通过：' : '暂缓：') + rules[rule.id];
          channelChecks.append(line);
        }
        if (save) {
          downloadReviewCard({schema:'autobookforge.epub-channel-preflight.v1',preset,sha256:receipt.sha256,
            bytes:receipt.bytes,state:check.state,
            checks:Object.keys(rules).map(id => ({id,state:check.checks.find(row => row.id === id).state})),
            publication_approved:false,epubcheck_run:false}, 'epub-channel-preflight-' + receipt.sha256.slice(0,12) + '.json');
          channelStatus.textContent += ' 已下载本地预检 JSON。';
        } else {
          const button = document.createElement('button');
          button.type = 'button';
          button.className = 'chip';
          button.dataset.channelReportDownload = '';
          button.textContent = '下载本地交付预检 JSON';
          button.addEventListener('click', () => runChannelCheck(button));
          channelExport = button;
          channel.append(button);
        }
      } catch {
        if (fresh()) channelStatus.textContent = '无法检查当前 EPUB 的本地审阅交付。';
      } finally {
        if (current() && activeReceipt === receipt) channelButton.disabled = false;
        if (save && fresh()) save.disabled = false;
      }
    };
    channelButton.addEventListener('click', () => runChannelCheck());
    const spineLanguage = spineLanguageControls(artifactJob,current,() => activeReceipt);
    const tocPreflight = tocPreflightControls(artifactJob,current,() => activeReceipt);
    const pageNavigation = pageNavigationControls(artifactJob,current,() => activeReceipt);
    const accessibility = document.createElement('li');
    accessibility.dataset.epubReceipt = '';
    accessibility.hidden = true;
    accessibility.style.display = 'none';
    const accessibilityButton = document.createElement('button');
    accessibilityButton.type = 'button';
    accessibilityButton.className = 'chip';
    accessibilityButton.textContent = '检查包内无障碍线索';
    const accessibilityStatus = document.createElement('p');
    accessibilityStatus.setAttribute('role','status');
    const accessibilityFindings = document.createElement('ul');
    const accessibilityExport = document.createElement('button');
    accessibilityExport.type = 'button';
    accessibilityExport.className = 'chip';
    accessibilityExport.hidden = true;
    accessibilityExport.dataset.accessibilityHandoff = '';
    accessibilityExport.textContent = '下载静态建议 JSON';
    const accessibilityExportStatus = document.createElement('p');
    accessibilityExportStatus.setAttribute('role','status');
    accessibility.append(accessibilityButton,accessibilityStatus,accessibilityFindings,accessibilityExport,accessibilityExportStatus,spineLanguage.node,tocPreflight.node,pageNavigation.node);
    let currentAccessibilityExport = null;
    const resetAccessibilityExport = () => {
      currentAccessibilityExport = null;
      accessibilityExport.hidden = true;
      accessibilityExport.disabled = false;
      accessibilityExportStatus.textContent = '';
    };
    accessibilityExport.addEventListener('click', async () => {
      const selected = currentAccessibilityExport;
      if (!current() || !selected || activeReceipt !== selected.receipt) return;
      const fresh = () => current() && currentAccessibilityExport === selected && activeReceipt === selected.receipt;
      accessibilityExport.disabled = true;
      accessibilityExportStatus.textContent = '正在重新核对报告对应的 EPUB…';
      try {
        const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-receipt', {cache:'no-store'});
        const now = await response.json();
        if (!fresh()) return;
        if (!response.ok || now?.schema !== 'autobookforge.epub-byte-receipt.v1' || now.job_id !== artifactJob
            || now.format !== 'epub' || now.sha256 !== selected.receipt.sha256 || now.bytes !== selected.receipt.bytes) {
          resetAccessibilityExport();
          accessibilityExportStatus.textContent = '当前文件与建议报告不匹配。请重新核对 EPUB 并运行静态检查。';
          return;
        }
        downloadReviewCard(selected.report, 'epub-accessibility-' + now.sha256.slice(0,12) + '.json');
        accessibilityExportStatus.textContent = '已生成本地建议文件。未发送，也不构成无障碍认证。';
      } catch {
        if (fresh()) accessibilityExportStatus.textContent = '无法重新核对 EPUB，未下载建议文件。';
      } finally {
        if (fresh()) accessibilityExport.disabled = false;
      }
    });
    accessibilityButton.addEventListener('click', async () => {
      const receipt = activeReceipt;
      if (!current() || !receipt) return;
      const fresh = () => current() && activeReceipt === receipt;
      accessibilityButton.disabled = true;
      resetAccessibilityExport();
      accessibilityStatus.textContent = '正在核对当前 EPUB 的已知静态线索…';
      accessibilityFindings.replaceChildren();
      try {
        const url = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-accessibility?sha256=' + receipt.sha256;
        const response = await fetch(url,{cache:'no-store'});
        const report = await response.json();
        if (!fresh()) return;
        const labels = {package_primary_language:'主语言声明',meaningful_image_alt:'非装饰图片的替代文字',
          heading_level_steps:'页内标题层级跳级',local_fragment_targets:'本地片段链接目标',
          actionable_link_label:'可操作链接的静态标签',semantic_table_structure:'明确数据表的表题和表头'};
        const count = value => Number.isSafeInteger(value) && value >= 0 && value <= 100000;
        const safeCheck = rule => rule && Object.hasOwn(labels,rule.id) && count(rule.examined) && count(rule.findings)
          && rule.findings <= rule.examined && count(rule.not_checked)
          && rule.state === (rule.findings || rule.not_checked ? 'hold' : 'pass');
        if (!response.ok || report?.schema !== 'autobookforge.epub-accessibility-advisory.v1'
            || report.job_id !== artifactJob || report.sha256 !== receipt.sha256 || report.bytes !== receipt.bytes
            || !count(report.spine_documents) || !report.spine_documents || report.spine_documents > 256
            || !Array.isArray(report.checks) || report.checks.length !== Object.keys(labels).length || !report.checks.every(safeCheck)
            || new Set(report.checks.map(rule=>rule.id)).size !== Object.keys(labels).length
            || report.state !== (report.checks.every(x=>x.state==='pass') ? 'pass' : 'hold')) {
          accessibilityStatus.textContent = '无法核对当前 EPUB 的静态线索。请重新核对指纹。';
          return;
        }
        const status = report.state === 'hold' ? '有线索待核对' : '已查范围内未见问题';
        accessibilityStatus.textContent = status + '；检查 ' + report.spine_documents
          + ' 个包内条目。仅为静态线索，不代表 WCAG、EPUBCheck 或出版验收。';
        const allowedTag = {meaningful_image_alt:['img'],heading_level_steps:['h1','h2','h3','h4','h5','h6'],
          local_fragment_targets:['a'],actionable_link_label:['a'],semantic_table_structure:['table']};
        const validLocation = (rule, at) => at && (
          rule.id === 'package_primary_language' ? at.scope === 'package_metadata'
          : at.scope === 'spine' && count(at.spine_ordinal) && at.spine_ordinal > 0
            && at.spine_ordinal <= report.spine_documents && count(at.tag_ordinal) && at.tag_ordinal > 0
            && allowedTag[rule.id]?.includes(at.tag));
        const checks = report.checks.map(rule => {
          const locations = Array.isArray(rule.locations) && rule.locations.length <= 8
            && rule.locations.length <= rule.findings && rule.locations.every(at => validLocation(rule,at))
            ? rule.locations.map(at => at.scope === 'package_metadata' ? {scope:'package_metadata'}
              : {scope:'spine',spine_ordinal:at.spine_ordinal,tag:at.tag,tag_ordinal:at.tag_ordinal}) : [];
          return {id:rule.id,state:rule.state,examined:rule.examined,findings:rule.findings,not_checked:rule.not_checked,
            locations,locations_incomplete:locations.length < rule.findings};
        });
        currentAccessibilityExport = {receipt,report:{schema:'autobookforge.epub-accessibility-handoff.v1',
          scope:'bounded_static_advisory',artifact_sha256:receipt.sha256,artifact_bytes:receipt.bytes,
          spine_documents:report.spine_documents,state:report.state,checks,accessibility_certified:false}};
        accessibilityExport.hidden = false;
        for (const rule of checks) {
          const row = document.createElement('li');
          row.style.display = 'list-item';
          row.textContent = labels[rule.id] + '：检查 ' + rule.examined + '，待核对 ' + rule.findings
            + (rule.not_checked ? '，未检查 ' + rule.not_checked : '') + '。';
          if (rule.locations.length) {
            const places = document.createElement('ul');
            for (const at of rule.locations) {
              const entry = document.createElement('li');
              entry.style.display = 'list-item';
              if (at.scope === 'package_metadata') {
                entry.textContent = '位置：EPUB 包元数据。';
              } else {
                entry.textContent = '阅读顺序第 ' + at.spine_ordinal + ' 项，原正文第 ' + at.tag_ordinal + ' 个 ' + at.tag + ' 元素。';
                const view = document.createElement('button');
                view.type = 'button';
                view.className = 'chip';
                view.textContent = '查看此阅读条目';
                view.addEventListener('click', () => {
                  if (!fresh()) return;
                  details.hidden = false;
                  details.style.display = 'block';
                  heading.textContent = '仅打开同一阅读条目的文字结构，不高亮原元素。';
                  showChapter(receipt, at.spine_ordinal);
                });
                entry.append(' ',view);
              }
              places.append(entry);
            }
            if (rule.locations_incomplete) {
              const note = document.createElement('li');
              note.style.display = 'list-item';
              note.textContent = '仅列出前 ' + rule.locations.length + ' 个位置。';
              places.append(note);
            }
            row.append(places);
          }
          accessibilityFindings.append(row);
        }
      } catch {if (fresh()) accessibilityStatus.textContent = '无法读取此 EPUB 的静态线索。';}
      finally {if (fresh()) accessibilityButton.disabled = false;}
    });
    const isbn = document.createElement('li');
    isbn.dataset.epubReceipt = '';
    isbn.hidden = true;
    isbn.style.display = 'none';
    const isbnLabel = document.createElement('label');
    isbnLabel.textContent = '要核对的 ISBN-13 ';
    const isbnInput = document.createElement('input');
    isbnInput.type = 'text';
    isbnInput.inputMode = 'numeric';
    isbnInput.maxLength = 36;
    isbnLabel.append(isbnInput);
    const isbnButton = document.createElement('button');
    isbnButton.type = 'button';
    isbnButton.className = 'chip';
    isbnButton.textContent = '核对包内 ISBN';
    const isbnStatus = document.createElement('p');
    isbnStatus.setAttribute('role', 'status');
    isbn.append(isbnLabel, isbnButton, isbnStatus);
    let isbnRevision = 0;
    const resetIsbn = () => {
      isbnRevision++;
      isbnButton.disabled = false;
      isbnStatus.textContent = '';
    };
    isbnInput.addEventListener('input', resetIsbn);
    isbnButton.addEventListener('click', async () => {
      const receipt = activeReceipt;
      if (!current() || !receipt) return;
      resetIsbn();
      const raw = isbnInput.value;
      const digits = normalizeEnteredIsbn(raw);
      if (!digits) {
        isbnStatus.textContent = '请输入校验位正确的 ISBN-13。';
        return;
      }
      const revision = isbnRevision;
      const fresh = () => current() && activeReceipt === receipt && isbnRevision === revision && isbnInput.value === raw;
      isbnButton.disabled = true;
      isbnStatus.textContent = '正在读取这份 EPUB 的 ISBN 声明…';
      try {
        const body = new FormData();
        body.append('sha256', receipt.sha256);
        body.append('expected_isbn13', digits);
        const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-isbn-review',
          {method:'POST', cache:'no-store', body});
        const result = await response.json();
        if (!fresh()) return;
        const labels = {match:'与包内 ISBN 声明一致', missing:'包内没有明确的 ISBN 声明',
          mismatch:'与包内 ISBN 声明不一致，或声明不是可核对的 ISBN-13',
          ambiguous:'包内 ISBN 声明存在歧义，无法确认唯一值'};
        if (!response.ok || result?.schema !== 'autobookforge.epub-isbn-review.v1' || result.job_id !== artifactJob
            || result.sha256 !== receipt.sha256 || result.bytes !== receipt.bytes || result.expected_isbn13 !== digits
            || !Object.hasOwn(labels, result.state)) {
          isbnStatus.textContent = '无法核对当前 EPUB 的 ISBN。请重新核对指纹。';
          return;
        }
        isbnStatus.textContent = digits + '：' + labels[result.state] + '。仅核对文件元数据，不分配书号或查询登记。';
      } catch { if (fresh()) isbnStatus.textContent = '无法读取当前 EPUB 的 ISBN 声明。'; }
      finally { if (fresh()) isbnButton.disabled = false; }
    });
    const comparison = document.createElement('li');
    comparison.dataset.epubReceipt = '';
    comparison.hidden = true;
    comparison.style.display = 'none';
    const baselineLabel = document.createElement('label');
    baselineLabel.textContent = '旧版 EPUB（由你选择） ';
    const baselineFile = document.createElement('input');
    baselineFile.type = 'file';
    baselineFile.accept = '.epub,application/epub+zip';
    baselineLabel.append(baselineFile);
    const compare = document.createElement('button');
    compare.type = 'button';
    compare.className = 'chip';
    compare.textContent = '对比旧版和当前 EPUB';
    const compareStatus = document.createElement('p');
    compareStatus.setAttribute('role', 'status');
    compareStatus.style.overflowWrap = 'anywhere';
    const differences = document.createElement('ol');
    comparison.append(baselineLabel, compare, compareStatus, differences);
    const pair = document.createElement('section');
    pair.hidden = true;
    const loadPair = document.createElement('button');
    loadPair.type = 'button';
    loadPair.className = 'chip';
    loadPair.textContent = '选择两版的条目';
    const pairStatus = document.createElement('p');
    pairStatus.setAttribute('role', 'status');
    const pairControls = document.createElement('div');
    pairControls.hidden = true;
    const selector = label => {
      const container = document.createElement('label');
      container.textContent = label + ' ';
      const control = document.createElement('select');
      container.append(control);
      pairControls.append(container);
      return control;
    };
    const priorOrdinal = selector('旧版阅读顺序');
    const currentOrdinal = selector('当前版阅读顺序');
    const showPair = document.createElement('button');
    showPair.type = 'button';
    showPair.className = 'chip';
    showPair.textContent = '并排查看文字结构';
    pairControls.append(showPair);
    const pairView = document.createElement('div');
    pairView.style.display = 'grid';
    pairView.style.gridTemplateColumns = 'repeat(auto-fit,minmax(min(100%, 300px),1fr))';
    pairView.style.gap = '12px';
    const anchorForm = document.createElement('section');
    anchorForm.dataset.pairAnchor = '';
    const anchorLabel = document.createElement('label');
    anchorLabel.textContent = '对齐同一段：粘贴两版都独有且原文相同的一段普通正文。只提交段落摘要。';
    const anchorInput = document.createElement('textarea');
    anchorInput.rows = 3;
    anchorInput.maxLength = 4096;
    anchorLabel.append(anchorInput);
    const anchorButton = document.createElement('button');
    anchorButton.type = 'button';
    anchorButton.className = 'chip';
    anchorButton.textContent = '对齐同一段';
    const anchorStatus = document.createElement('p');
    anchorStatus.setAttribute('role','status');
    const anchorView = document.createElement('div');
    anchorView.dataset.pairAnchorView = '';
    anchorView.style.display = 'grid';
    anchorView.style.gridTemplateColumns = pairView.style.gridTemplateColumns;
    anchorView.style.gap = '12px';
    anchorForm.append(anchorLabel,anchorButton,anchorStatus,anchorView);
    pairControls.append(anchorForm);
    pair.append(loadPair, pairStatus, pairControls, pairView);
    comparison.append(pair);
    let comparisonGeneration = 0;
    let comparisonEvidence = null;
    let pairGeneration = 0;
    let anchorGeneration = 0;
    const clearAnchor = () => {
      anchorGeneration++;
      anchorView.replaceChildren();
      anchorStatus.textContent = '';
      anchorButton.disabled = false;
    };
    anchorInput.addEventListener('input',clearAnchor);
    const clearPairView = () => {
      clearAnchor();
      pairGeneration++;
      pairView.replaceChildren();
      pairStatus.textContent = '';
      showPair.disabled = false;
    };
    for (const select of [priorOrdinal, currentOrdinal]) select.addEventListener('change', clearPairView);
    const pairRequest = async isPreview => {
      const evidence = comparisonEvidence;
      const baseline = baselineFile.files[0];
      const receipt = activeReceipt;
      if (!current() || !evidence || !receipt || !baseline) return;
      const chosen = [Number(priorOrdinal.value), Number(currentOrdinal.value)];
      clearPairView();
      if (isPreview && chosen.some(n => !Number.isInteger(n) || n < 1 || n > 256)) {
        pairStatus.textContent = '请分别选择旧版和当前版的条目。';
        return;
      }
      if (!isPreview) pairControls.hidden = true;
      const generation = pairGeneration;
      const fresh = () => current() && activeReceipt === receipt && comparisonEvidence === evidence
        && baselineFile.files[0] === baseline && pairGeneration === generation;
      const action = isPreview ? showPair : loadPair;
      action.disabled = true;
      pairStatus.textContent = isPreview ? '正在读取两份包内文字结构…' : '正在读取两份 EPUB 的阅读顺序…';
      const body = new FormData();
      body.append('baseline', baseline);
      body.append('sha256', receipt.sha256);
      body.append('prior_sha256', evidence.baseline_sha256);
      if (isPreview) {
        body.append('prior_ordinal', String(chosen[0]));
        body.append('current_ordinal', String(chosen[1]));
      }
      try {
        const suffix = isPreview ? '/artifact-compare-chapters' : '/artifact-compare-spines';
        const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob) + suffix,
          {method: 'POST', cache: 'no-store', body});
        const result = await response.json();
        if (!fresh()) return;
        const expected = isPreview ? 'autobookforge.epub-pair-preview.v1' : 'autobookforge.epub-pair-spines.v1';
        if (!response.ok || result?.schema !== expected || result.job_id !== artifactJob
            || result.prior?.sha256 !== evidence.baseline_sha256 || result.prior.bytes !== evidence.baseline_bytes
            || result.current?.sha256 !== receipt.sha256 || result.current.bytes !== receipt.bytes) {
          pairStatus.textContent = '无法核对两份 EPUB 的当前字节。请重新执行对比。';
          return;
        }
        const sides = [result.prior, result.current];
        if (!isPreview) {
          if (sides.some(index => index.schema !== 'autobookforge.epub-spine-index.v1' || !Array.isArray(index.spine)
              || !index.spine.length || index.spine.length > 256 || !index.spine.every((row, i) => row?.ordinal === i + 1
                && typeof row.title === 'string' && row.title.length <= 320))) {
            pairStatus.textContent = '无法核对两份 EPUB 的阅读顺序。';
            return;
          }
          [priorOrdinal, currentOrdinal].forEach((select, i) => {
            select.replaceChildren(new Option('请选择', ''));
            for (const row of sides[i].spine) select.add(new Option(row.ordinal + ' · ' + (row.title || '无标题'), String(row.ordinal)));
          });
          pairControls.hidden = false;
          pairStatus.textContent = '请分别选择条目。相同顺序编号不等于同一章节。';
        } else {
          if (sides.some((page, i) => page.schema !== 'autobookforge.epub-text-preview.v1'
              || page.ordinal !== chosen[i] || typeof page.title !== 'string' || page.title.length > 320
              || typeof page.html !== 'string' || page.html.length > 1024 * 1024)) {
            pairStatus.textContent = '无法核对所选条目的文字结构。';
            return;
          }
          sides.forEach((page, i) => {
            const column = document.createElement('section');
            const title = document.createElement('h4');
            title.textContent = (i === 0 ? '旧版' : '当前版') + ' · 第 ' + page.ordinal + ' 项：' + (page.title || '无标题');
            column.append(title, inertEpubFrame(page));
            pairView.append(column);
          });
          pairStatus.textContent = '仅对照包内文字结构，不载入原样式或图像，也不等同于阅读器或印样效果。';
        }
      } catch { if (fresh()) pairStatus.textContent = '无法读取选定的 EPUB 条目。'; }
      finally { if (fresh()) action.disabled = false; }
    };
    loadPair.addEventListener('click', () => pairRequest(false));
    showPair.addEventListener('click', () => pairRequest(true));
    anchorButton.addEventListener('click',async () => {
      const evidence = comparisonEvidence, baseline = baselineFile.files[0], receipt = activeReceipt;
      if (!current() || !evidence || !baseline || !receipt || pairControls.hidden) return;
      clearAnchor();
      const chosen = [Number(priorOrdinal.value),Number(currentOrdinal.value)];
      const literal = anchorInput.value, encoded = new TextEncoder().encode(literal), issued = anchorGeneration;
      const fresh = () => current() && activeReceipt===receipt && comparisonEvidence===evidence
        && baselineFile.files[0]===baseline && anchorGeneration===issued && anchorInput.value===literal;
      if (chosen.some(n=>!Number.isInteger(n)||n<1||n>256) || !literal.trim()
          || encoded.length>4096 || !globalThis.crypto?.subtle?.digest) {
        anchorStatus.textContent = '请分别选条目，再粘贴 4 KiB 以内的确切普通正文段。';
        return;
      }
      anchorButton.disabled = true;
      anchorStatus.textContent = '正在两份已核对的 EPUB 中定位同一段…';
      try {
        const hashed = new Uint8Array(await crypto.subtle.digest('SHA-256',encoded));
        if (!fresh()) return;
        const digest = Array.from(hashed,n=>n.toString(16).padStart(2,'0')).join('');
        const body = new FormData();
        for (const [key,value] of Object.entries({
          baseline,sha256:receipt.sha256,prior_sha256:evidence.baseline_sha256,
          prior_ordinal:String(chosen[0]),current_ordinal:String(chosen[1]),paragraph_sha256:digest,
        })) body.set(key,value);
        const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-compare-anchor',
          {method:'POST',body,cache:'no-store'});
        const report = await response.json();
        if (!fresh()) return;
        const validContext = row => row===null || (row && typeof row.text==='string'
          && row.text.length>0 && row.text.length<=480 && [...row.text].length<=240 && typeof row.truncated==='boolean');
        const sides = [
          [report?.prior,evidence.baseline_sha256,evidence.baseline_bytes],
          [report?.current,receipt.sha256,receipt.bytes],
        ];
        if (!response.ok || report?.schema!=='autobookforge.epub-pair-anchor.v1' || report.job_id!==artifactJob
            || report.paragraph_sha256!==digest || report.visual_equivalence_verified!==false
            || !sides.every(([row,pin,bytes],i)=>row && row.sha256===pin && row.bytes===bytes
              && row.ordinal===chosen[i] && Number.isInteger(row.paragraph_ordinal)
              && row.paragraph_ordinal>=1 && row.paragraph_ordinal<=256 && validContext(row.before)&&validContext(row.after))) {
          anchorStatus.textContent='两版没有各自唯一的相同普通段落，或文件指纹已变化。未对齐。';
          return;
        }
        const columns = [];
        for (const [i,[row]] of sides.entries()) {
          const column = document.createElement('section');
          const heading = document.createElement('h4');
          heading.textContent=(i===0?'旧版':'当前版')+' · 条目 '+row.ordinal+'，段落节点 '+row.paragraph_ordinal;
          const before = document.createElement('p'), marked = document.createElement('p'), after = document.createElement('p');
          before.textContent = row.before ? (row.before.truncated?'…':'')+row.before.text : '无可显示的相邻前段';
          after.textContent = row.after ? row.after.text+(row.after.truncated?'…':'') : '无可显示的相邻后段';
          const mark = document.createElement('mark');
          mark.textContent=literal;
          marked.append(mark);
          column.append(heading,before,marked,after);
          columns.push(column);
        }
        anchorView.replaceChildren(...columns);
        anchorStatus.textContent='已按两版各自唯一的同文段落对齐。只展示相邻普通段落，不判断视觉效果。';
      } catch { if(fresh()) anchorStatus.textContent='无法核对两份 EPUB 的共同段落。'; }
      finally {if(fresh()) anchorButton.disabled=false;}
    });
    const clearComparison = () => {
      comparisonGeneration++;
      compareStatus.textContent = '';
      differences.replaceChildren();
      compare.disabled = false;
      comparisonEvidence = null;
      pair.hidden = true;
      pairControls.hidden = true;
      loadPair.disabled = false;
      anchorInput.value = '';
      clearPairView();
    };
    baselineFile.addEventListener('change', clearComparison);
    compare.addEventListener('click', async () => {
      if (!current() || !activeReceipt) return;
      clearComparison();
      const baseline = baselineFile.files[0];
      if (!baseline || !/\.epub$/i.test(baseline.name) || !baseline.size || baseline.size > 32 * 1024 * 1024) {
        compareStatus.textContent = '请选择不超过 32 MiB 的旧版 EPUB。';
        return;
      }
      const receipt = activeReceipt;
      const generation = comparisonGeneration;
      const fresh = () => current() && activeReceipt === receipt && comparisonGeneration === generation
        && baselineFile.files[0] === baseline;
      compare.disabled = true;
      compareStatus.textContent = '正在比对两个实际 EPUB…';
      const form = new FormData();
      form.append('baseline', baseline);
      form.append('sha256', receipt.sha256);
      try {
        const url = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-compare';
        const response = await fetch(url, {method: 'POST', body: form, cache: 'no-store'});
        const result = await response.json();
        if (!fresh()) return;
        const states = {matched_scope: '核对范围内一致', changed: '核对范围内发现差异', unverifiable: '无法完整核对'};
        if (!response.ok || result?.schema !== 'autobookforge.epub-baseline-comparison.v1' || result.job_id !== artifactJob
            || result.candidate_sha256 !== receipt.sha256 || result.candidate_bytes !== receipt.bytes
            || result.baseline_bytes !== baseline.size || !/^[a-f0-9]{64}$/.test(result.baseline_sha256)
            || !Object.hasOwn(states, result.state) || !Array.isArray(result.findings) || result.findings.length > 50) {
          compareStatus.textContent = '无法核对这两份文件；请重新核对当前 EPUB 指纹。';
          return;
        }
        if (result.state !== 'unverifiable') {
          comparisonEvidence = result;
          pair.hidden = false;
        }
        compareStatus.textContent = states[result.state] + '。旧版 SHA-256：' + result.baseline_sha256
          + '；当前 SHA-256：' + result.candidate_sha256
          + '。仅对比包内文字、选定结构和图像字节；顺序编号不等于同一章节，不代表视觉或出版验收。'
          + (result.truncated ? '仅显示前 50 条差异。' : '');
        const labels = {spine_count:'阅读顺序条目总数改变',spine_linearity:'阅读顺序的线性属性改变',
          body_text:'包内正文改变',checked_structure:'已核对的结构或链接改变',
          referenced_images:'受支持的引用图像改变',unverifiable:'有内容超出检查范围'};
        for (const issue of result.findings) {
          if (!issue || !Object.hasOwn(labels, issue.code)) continue;
          const row = document.createElement('li');
          row.style.display = 'list-item';
          row.textContent = (Number.isSafeInteger(issue.spine_ordinal) && issue.spine_ordinal > 0
            ? '阅读顺序第 ' + issue.spine_ordinal + ' 项：' : '') + labels[issue.code];
          differences.append(row);
        }
      } catch { if (fresh()) compareStatus.textContent = 'EPUB 对比失败。'; }
      finally { if (fresh()) compare.disabled = false; }
    });
    const selectionPanel = document.createElement('section');
    selectionPanel.dataset.reviewSelectionPanel = '';
    selectionPanel.hidden = true;
    const selectionTitle = document.createElement('h3');
    selectionTitle.textContent = '本地审阅包选段';
    const selectionList = document.createElement('ol');
    const selectionHelp = document.createElement('p');
    selectionHelp.textContent = 'JSON 含所选标题和正文，不是审阅包。只下载到本地，再按使用指南用对应 EPUB 预览和打包。';
    const selectionDownload = document.createElement('button');
    selectionDownload.type = 'button';
    selectionDownload.textContent = '下载本地审阅选段 JSON';
    const selectionStatus = document.createElement('p');
    selectionStatus.setAttribute('role','status');
    selectionPanel.append(selectionTitle, selectionList, selectionHelp, selectionDownload, selectionStatus);
    details.append(selectionPanel);

    let excerptDraft = [];
    let selectionGeneration = 0;
    const samplePanel = document.createElement('details');
    samplePanel.dataset.publicSample = '';
    const sampleTitle = document.createElement('summary');
    sampleTitle.textContent = '从已选段落制作试读 EPUB';
    const sampleHelp = document.createElement('p');
    sampleHelp.textContent = '只用已选标题和正文，公开元数据由你填写。不复制整书、图片或私有信息，也不会发布。';
    const fields = {};
    function sampleInput(key, text, max) {
      const label = document.createElement('label');
      const field = document.createElement('input');
      field.type = 'text';
      field.maxLength = max;
      label.append(text, field);
      fields[key] = field;
      return label;
    }
    const samplePreview = document.createElement('button');
    samplePreview.type = 'button';
    samplePreview.textContent = '核对试读范围';
    const sampleStatus = document.createElement('p');
    sampleStatus.setAttribute('role','status');
    const sampleConsent = document.createElement('input');
    sampleConsent.type = 'checkbox';
    const sampleConsentLabel = document.createElement('label');
    sampleConsentLabel.append(sampleConsent, ' 我确认这些选段、标题和上述元数据可作为试读。');
    const sampleDownload = document.createElement('button');
    sampleDownload.type = 'button';
    sampleDownload.textContent = '生成并下载试读 EPUB';
    samplePanel.append(sampleTitle,sampleHelp,
      sampleInput('title','公开书名',160),sampleInput('author','公开署名',160),
      sampleInput('language','语言（如 zh-Hans 或 en）',24),sampleInput('notice','试读说明',400),
      sampleInput('sampleLabel','试读标记（可选）',64),sampleInput('ctaLabel','公开链接标签（可选）',160),
      sampleInput('ctaUrl','公开 HTTPS 链接（可选）',512),
      samplePreview,sampleStatus,sampleConsentLabel,sampleDownload);
    selectionPanel.append(samplePanel);

    let samplePlan = null;
    let sampleGeneration = 0;
    let sampleConsentGeneration = 0;
    sampleConsent.addEventListener('change', () => { sampleConsentGeneration++; });
    function resetSamplePlan() {
      sampleGeneration++;
      samplePlan = null;
      sampleConsent.checked = false;
      sampleConsentLabel.hidden = sampleDownload.hidden = true;
      samplePreview.disabled = sampleDownload.disabled = false;
      sampleStatus.textContent = '';
    }
    resetSamplePlan();
    for (const field of Object.values(fields)) field.addEventListener('input', resetSamplePlan);

    function sampleChoices(receipt) {
      const chapters = [];
      for (const item of excerptDraft) {
        if (chapters.at(-1)?.ordinal !== item.ordinal) chapters.push({
          ordinal:item.ordinal,title_sha256:item.titlePin,paragraph_sha256:[],
        });
        chapters.at(-1).paragraph_sha256.push(item.paragraphPin);
      }
      const info = {schema:'autobookforge.epub-public-sample.v1',title:fields.title.value,author:fields.author.value,
        language:fields.language.value,notice:fields.notice.value};
      if (fields.sampleLabel.value) info.presentation = {style:'editorial',sample_label:fields.sampleLabel.value};
      if (fields.ctaLabel.value || fields.ctaUrl.value) info.cta = {label:fields.ctaLabel.value,url:fields.ctaUrl.value};
      return {sha256:receipt.sha256,chapters,public:info};
    }
    const samplePath = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-public-sample';
    samplePreview.addEventListener('click', async () => {
      const receipt = activeReceipt;
      if (!current() || !receipt || !excerptDraft.length) return;
      resetSamplePlan();
      const generation = sampleGeneration;
      const fresh = () => current() && activeReceipt === receipt && generation === sampleGeneration;
      const chosen = sampleChoices(receipt);
      samplePreview.disabled = true;
      sampleStatus.textContent = '正在核对试读的公开范围…';
      try {
        const response = await fetch(samplePath,{method:'POST',cache:'no-store',
          headers:{'Content-Type':'application/json'},body:JSON.stringify(chosen)});
        const plan = await response.json();
        if (!fresh()) return;
        if (!response.ok || plan?.schema !== 'autobookforge.epub-public-sample-web.v1' || plan.job_id !== artifactJob
            || plan.state !== 'preview' || plan.source_sha256 !== receipt.sha256 || plan.source_bytes !== receipt.bytes
            || plan.chapters !== chosen.chapters.length || plan.paragraphs !== excerptDraft.length
            || plan.publication_approved !== false || !/^[a-f0-9]{64}$/.test(plan.accept)) {
          sampleStatus.textContent = '无法核对试读。请检查公开字段或重新核对 EPUB。';
          return;
        }
        samplePlan = {accept:plan.accept, chosen};
        sampleConsentLabel.hidden = sampleDownload.hidden = false;
        sampleStatus.textContent = '已核对 ' + plan.chapters + ' 个阅读条目、' + plan.paragraphs + ' 段。请确认公开范围。';
      } catch { if (fresh()) sampleStatus.textContent = '无法核对试读。'; }
      finally { if (fresh()) samplePreview.disabled = false; }
    });
    sampleDownload.addEventListener('click', async () => {
      const receipt = activeReceipt, plan = samplePlan;
      if (!current() || !receipt || !plan || !sampleConsent.checked || sampleDownload.disabled) return;
      const generation = sampleGeneration;
      const consentGeneration = sampleConsentGeneration;
      const fresh = () => current() && activeReceipt === receipt && samplePlan === plan
        && generation === sampleGeneration && consentGeneration === sampleConsentGeneration && sampleConsent.checked;
      sampleDownload.disabled = true;
      sampleStatus.textContent = '正在生成独立试读 EPUB…';
      try {
        const response = await fetch(samplePath,{method:'POST',cache:'no-store',
          headers:{'Content-Type':'application/json'},body:JSON.stringify({...plan.chosen,accept:plan.accept,consent:true})});
        if (!fresh()) return;
        const digest = response.headers.get('X-ABF-Output-SHA256');
        const length = Number(response.headers.get('Content-Length'));
        if (!response.ok || response.headers.get('Content-Type') !== 'application/epub+zip'
            || response.headers.get('X-ABF-Source-SHA256') !== receipt.sha256
            || response.headers.get('X-ABF-Sample-Plan') !== plan.accept || !/^[a-f0-9]{64}$/.test(digest || '')
            || !Number.isSafeInteger(length) || length <= 0 || length > 1024*1024 || !globalThis.crypto?.subtle) {
          resetSamplePlan();
          sampleStatus.textContent = '未生成。请重新核对试读范围和 EPUB。';
          return;
        }
        const bytes = await response.arrayBuffer();
        const checked = Array.from(new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256',bytes)),
          n => n.toString(16).padStart(2,'0')).join('');
        if (!fresh()) return;
        if (bytes.byteLength !== length || checked !== digest) {
          resetSamplePlan();
          sampleStatus.textContent = '下载未通过试读文件指纹检查。';
          return;
        }
        const url = URL.createObjectURL(new Blob([bytes],{type:'application/epub+zip'}));
        const link = document.createElement('a');
        link.href = url;
        link.download = 'public-sample.epub';
        link.click();
        setTimeout(() => URL.revokeObjectURL(url),0);
        sampleStatus.textContent = '已下载独立试读 EPUB，未发布。';
      } catch { if (fresh()) sampleStatus.textContent = '未能生成试读 EPUB。'; }
      finally {
        if (current() && activeReceipt === receipt && samplePlan === plan && generation === sampleGeneration)
          sampleDownload.disabled = false;
      }
    });
    const refreshSelection = () => {
      selectionGeneration++;
      resetSamplePlan();
      selectionStatus.textContent = '';
      selectionDownload.disabled = false;
      selectionPanel.hidden = excerptDraft.length === 0;
      selectionList.replaceChildren();
      for (const item of excerptDraft) {
        const row = document.createElement('li');
        const remove = document.createElement('button');
        remove.type = 'button';
        remove.textContent = '移除';
        const position = '阅读顺序第 ' + item.ordinal + ' 项 · 第 ' + item.paragraphOrdinal + ' 个段落节点';
        remove.setAttribute('aria-label', '移除' + position);
        remove.addEventListener('click', () => {
          if (!current() || !excerptDraft.includes(item)) return;
          excerptDraft = excerptDraft.filter(entry => entry !== item);
          refreshSelection();
          (selectionList.querySelector('button') || (excerptDraft.length ? selectionDownload
            : chapterView.querySelector('[data-review-selection-add]')))?.focus();
        });
        row.append(position + '  ', remove);
        selectionList.append(row);
      }
    };

    const addPublicSelection = item => {
      const chapter = excerptDraft.filter(entry => entry.ordinal === item.ordinal);
      if (chapter.some(entry => entry.paragraphOrdinal === item.paragraphOrdinal)) return '该段已加入。';
      if (chapter.length >= 8 || (!chapter.length && new Set(excerptDraft.map(entry => entry.ordinal)).size >= 3))
        return '每次最多选 3 个阅读条目，每项 8 段。';
      excerptDraft = [...excerptDraft,item].sort((a,b) => a.ordinal-b.ordinal || a.paragraphOrdinal-b.paragraphOrdinal);
      refreshSelection();
      return '已加入本地选段。未下载或分享。';
    };
    selectionDownload.addEventListener('click', async () => {
      const receipt = activeReceipt;
      if (!current() || !receipt || !excerptDraft.length) return;
      const generation = selectionGeneration;
      const fresh = () => current() && activeReceipt === receipt && generation === selectionGeneration;
      selectionDownload.disabled = true;
      selectionStatus.textContent = '正在复核选段对应的 EPUB…';
      try {
        const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-receipt',{cache:'no-store'});
        const now = await response.json();
        if (!fresh()) return;
        if (!response.ok || now?.schema !== 'autobookforge.epub-byte-receipt.v1' || now.job_id !== artifactJob
            || now.format !== 'epub' || now.sha256 !== receipt.sha256 || now.bytes !== receipt.bytes) {
          excerptDraft = [];
          refreshSelection();
          chapterStatus.textContent = 'EPUB 已改变或无法核对，选段已清空。请重新核对 EPUB。';
          return;
        }
        const chapters = [];
        for (const item of excerptDraft) {
          if (chapters.at(-1)?.ordinal !== item.ordinal) chapters.push({ordinal:item.ordinal,title:item.title,paragraphs:[]});
          chapters.at(-1).paragraphs.push(item.text);
        }
        const selection = {schema:'autobookforge.epub-public-excerpt-selection.v1',chapters};
        if (new TextEncoder().encode(JSON.stringify(selection,null,2)+'\n').length > 64*1024) {
          selectionStatus.textContent = '选段文件超过 64 KiB。请移除一些段落后重试。';
          return;
        }
        downloadReviewCard(selection, 'public-selection-' + receipt.sha256.slice(0,12) + '.json');
        selectionStatus.textContent = '已下载本地选段，未分享。离线打包须使用 SHA-256：' + receipt.sha256;
      } catch { if (fresh()) selectionStatus.textContent = '无法复核 EPUB，未下载。'; }
      finally { if (fresh()) selectionDownload.disabled = false; }
    });

    function publicExcerptControls(receipt, ordinal, title, isCurrent) {
      const area = document.createElement('section');
      area.dataset.publicReviewExcerpt = '';
      const prompt = document.createElement('label');
      prompt.textContent = '仅供审阅：粘贴一段要公开审阅的准确正文。';
      const text = document.createElement('textarea');
      text.rows = 3;
      text.maxLength = 4096;
      prompt.append(text);
      const consentLabel = document.createElement('label');
      const consent = document.createElement('input');
      consent.type = 'checkbox';
      consentLabel.append(consent, document.createTextNode(' 我确认这段正文可用于审阅。'));
      const submit = document.createElement('button');
      submit.type = 'button';
      submit.className = 'chip';
      submit.textContent = '下载单段审阅 HTML';
      const feedback = document.createElement('p');
      feedback.setAttribute('role', 'status');
      const add = document.createElement('button');
      add.type = 'button';
      add.className = 'chip';
      add.dataset.reviewSelectionAdd = '';
      add.textContent = '加入本地审阅选段';
      area.append(prompt, consentLabel, submit, add, feedback);
      let publicSelectionGeneration = 0;
      text.addEventListener('input', () => { publicSelectionGeneration++; consent.checked = false; feedback.textContent = ''; });
      consent.addEventListener('change', () => { publicSelectionGeneration++; });
      const checkParagraph = async forSelection => {
        if (!isCurrent() || !consent.checked || !text.value.trim()) {
          feedback.textContent = '请粘贴一个准确段落并确认其审阅范围。';
          return;
        }
        const selected = text.value;
        const generation = publicSelectionGeneration;
        const fresh = () => isCurrent() && generation === publicSelectionGeneration && text.value === selected && consent.checked;
        try {
          const data = new TextEncoder().encode(selected);
          if (data.length > 4096 || !globalThis.crypto?.subtle) {
            feedback.textContent = '该段超过 4 KiB，或浏览器无法计算本地指纹。';
            return;
          }
          if (forSelection && (selected.trim() !== selected || !title)) {
            feedback.textContent = '选段须包含准确的首尾文字，不加前后空格；所属条目也须有标题。';
            return;
          }
          submit.disabled = true;
          add.disabled = true;
          feedback.textContent = '正在核对所选段落…';
          const hashHex = async value => Array.from(new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256',value)),
            x => x.toString(16).padStart(2,'0')).join('');
          const paragraph = await hashHex(data);
          const titlePin = forSelection ? await hashHex(new TextEncoder().encode(title)) : '';
          if (!fresh()) return;
          const path = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-review-excerpt?sha256='
            + receipt.sha256 + '&ordinal=' + ordinal + '&paragraph_sha256=' + paragraph
            + (forSelection ? '&purpose=selection' : '');
          const response = await fetch(path, {cache:'no-store'});
          const review = await response.json();
          if (!fresh()) return;
          if (forSelection) {
            if (!response.ok || review?.schema !== 'autobookforge.epub-review-selection-proof.v1'
                || review.job_id !== artifactJob || review.sha256 !== receipt.sha256 || review.bytes !== receipt.bytes
                || review.ordinal !== ordinal || review.paragraph_sha256 !== paragraph || review.title_sha256 !== titlePin
                || !Number.isSafeInteger(review.paragraph_ordinal) || review.paragraph_ordinal < 1
                || review.paragraph_ordinal > 256) {
              feedback.textContent = '未能核对标题或该条目中唯一的普通正文段落。';
              return;
            }
            feedback.textContent = addPublicSelection({ordinal,title,text:selected,titlePin,paragraphPin:paragraph,
              paragraphOrdinal:review.paragraph_ordinal});
            return;
          }
          if (!response.ok || review?.schema !== 'autobookforge.epub-review-excerpt-html.v1'
              || review.job_id !== artifactJob || review.sha256 !== receipt.sha256 || review.bytes !== receipt.bytes
              || review.ordinal !== ordinal || review.paragraph_sha256 !== paragraph
              || typeof review.html !== 'string' || review.html.length <= 0 || review.html.length > 28000) {
            feedback.textContent = '无法核对：仅支持此章节唯一的普通正文段落。';
            return;
          }
          const url = URL.createObjectURL(new Blob([review.html], {type:'text/html;charset=utf-8'}));
          const link = document.createElement('a');
          link.href = url;
          link.download = 'paragraph-review.html';
          link.click();
          setTimeout(() => URL.revokeObjectURL(url), 0);
          feedback.textContent = '已生成单段审阅文件。请先检查内容，再自行分享。';
        } catch {
          if (fresh()) feedback.textContent = '无法生成单段审阅文件。';
        } finally {
          if (isCurrent()) submit.disabled = add.disabled = false;
        }
      };
      submit.addEventListener('click', () => checkParagraph(false));
      add.addEventListener('click', () => checkParagraph(true));
      return area;
    }
    let chapterGeneration = 0;
    const clearChapter = () => {
      chapterGeneration++;
      chapterStatus.textContent = '';
      chapterView.replaceChildren();
    };
    const showChapter = async (receipt, ordinal) => {
      if (!current() || activeReceipt !== receipt) return;
      clearChapter();
      const generation = chapterGeneration;
      const fresh = () => current() && activeReceipt === receipt && generation === chapterGeneration;
      chapterStatus.textContent = '正在读取所选条目的文字结构…';
      try {
        const url = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-chapter?sha256='
          + receipt.sha256 + '&ordinal=' + ordinal;
        const res = await fetch(url, {cache: 'no-store'});
        const page = await res.json();
        if (!fresh()) return;
        if (!res.ok || page?.schema !== 'autobookforge.epub-text-preview.v1' || page.job_id !== artifactJob
            || page.sha256 !== receipt.sha256 || page.bytes !== receipt.bytes || page.ordinal !== ordinal
            || typeof page.title !== 'string' || page.title.length > 320
            || typeof page.html !== 'string' || page.html.length > 1024 * 1024) {
          chapterStatus.textContent = '无法读取所选条目的文字结构。';
          return;
        }
        chapterView.append(inertEpubFrame(page), publicExcerptControls(receipt, ordinal, page.title, fresh));
        chapterStatus.textContent = '仅显示包内文字结构，不载入样式、图片或链接；不代表实际阅读器效果。';
      } catch { if (fresh()) chapterStatus.textContent = '无法读取所选条目的文字结构。'; }
    };
    inspect.addEventListener('click', async () => {
      if (!current() || !activeReceipt) return;
      const receipt = activeReceipt;
      const fresh = () => current() && activeReceipt === receipt;
      inspect.disabled = true;
      details.hidden = false;
      details.style.display = 'block';
      chapters.replaceChildren();
      clearChapter();
      heading.textContent = '正在读取这份 EPUB 的阅读顺序…';
      try {
        const url = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-spine?sha256=' + receipt.sha256;
        const response = await fetch(url, {cache: 'no-store'});
        const index = await response.json();
        if (!fresh()) return;
        if (!response.ok || index?.schema !== 'autobookforge.epub-spine-index.v1' || index.job_id !== artifactJob
            || index.sha256 !== receipt.sha256 || index.bytes !== receipt.bytes || !Array.isArray(index.spine)
            || !index.spine.length || index.spine.length > 256
            || !index.spine.every((item, n) => item?.ordinal === n + 1 && typeof item.title === 'string' && item.title.length <= 320)) {
          heading.textContent = '无法核对当前阅读顺序。请重新核对 EPUB 指纹。';
          return;
        }
        heading.textContent = '包内阅读顺序：含导航页等条目；不是章节渲染或阅读器验收。';
        for (const item of index.spine) {
          const line = document.createElement('li');
          line.style.display = 'list-item';
          line.textContent = item.title || '无标题条目';
          const view = document.createElement('button');
          view.type = 'button';
          view.className = 'chip';
          view.textContent = '查看文字结构';
          view.setAttribute('aria-label', '查看第 ' + item.ordinal + ' 项的文字结构');
          view.addEventListener('click', () => showChapter(receipt, item.ordinal));
          line.append(' ', view);
          chapters.append(line);
        }
      } catch { if (fresh()) heading.textContent = '无法读取当前 EPUB 的阅读顺序。'; }
      finally { if (fresh()) inspect.disabled = false; }
    });
    button.addEventListener('click', async () => {
      if (!current()) return;
      button.disabled = true;
      activeReceipt = null;
      excerptDraft = [];
      refreshSelection();
      if (verifiedDownload) {
        verifiedDownload.removeAttribute('href');
        verifiedDownload.remove();
        verifiedDownload = null;
      }
      authorReview.reset();
      roleReview.reset();
      roleReview.node.hidden = true;
      roleReview.node.style.display = 'none';
      delivery.reset();
      metadataReview.reset();
      channel.hidden = true;
      channel.style.display = 'none';
      channelButton.disabled = false;
      resetChannelExport();
      channelStatus.textContent = '';
      channelChecks.replaceChildren();
      accessibility.hidden = true;
      accessibility.style.display = 'none';
      accessibilityStatus.textContent = '';
      accessibilityButton.disabled = false;
      accessibilityFindings.replaceChildren();
      resetAccessibilityExport();
      spineLanguage.reset();
      tocPreflight.reset();
      pageNavigation.reset();
      isbn.hidden = true;
      isbn.style.display = 'none';
      isbnInput.value = '';
      resetIsbn();
      comparison.hidden = true;
      comparison.style.display = 'none';
      baselineFile.value = '';
      clearComparison();
      inspect.hidden = true;
      inspect.disabled = false;
      details.hidden = true;
      details.style.display = 'none';
      chapters.replaceChildren();
      clearChapter();
      status.textContent = '正在读取文件…';
      try {
        const response = await fetch('/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-receipt', {cache: 'no-store'});
        const receipt = await response.json();
        if (!current()) return;
        if (!response.ok || receipt.schema !== 'autobookforge.epub-byte-receipt.v1'
            || receipt.job_id !== artifactJob || receipt.format !== 'epub'
            || !Number.isSafeInteger(receipt.bytes) || receipt.bytes <= 0 || !/^[a-f0-9]{64}$/.test(receipt.sha256)) {
          status.textContent = response.ok ? '未收到当前 EPUB 的有效指纹。' : '无法核对当前 EPUB（上限 32 MiB）。';
          return;
        }
        activeReceipt = receipt;
        const link = document.createElement('a');
        link.dataset.epubReceipt = '';
        link.dataset.verifiedEpubDownload = '';
        link.textContent = '下载已核对的 EPUB';
        link.target = '_blank';
        link.rel = 'noopener noreferrer';
        link.href = '/api/jobs/' + encodeURIComponent(artifactJob) + '/artifact-download?sha256=' + receipt.sha256;
        link.addEventListener('click', event => {
          if (!current() || activeReceipt !== receipt || verifiedDownload !== link || !link.isConnected)
            event.preventDefault();
        });
        verifiedDownload = link;
        row.append(link);
        authorReview.show();
        roleReview.show();
        delivery.show();
        metadataReview.show();
        channel.hidden = false;
        channel.style.display = 'block';
        accessibility.hidden = false;
        accessibility.style.display = 'block';
        isbn.hidden = false;
        isbn.style.display = 'block';
        comparison.hidden = false;
        comparison.style.display = 'block';
        inspect.hidden = false;
        status.textContent = receipt.bytes + ' 字节 · SHA-256：' + receipt.sha256
          + '。请与下载副本比较；不代表出版验收，也不保证之后的下载未改变。';
      } catch { if (current()) status.textContent = '无法读取 EPUB 指纹。'; }
      finally { if (current()) button.disabled = false; }
    });
    row.append(button, status, inspect);
    ul.append(details, channel, comparison, isbn, accessibility, authorReview.node, roleReview.node, delivery.node, metadataReview.node);
  }
}

/* ---------------- Tabs ---------------- */
function switchTab(name) {
  $$('.tab').forEach(t => t.classList.toggle('on', t.dataset.tab === name));
  ['chapters', 'diff', 'cover', 'files', 'llm'].forEach(k => {
    const p = $('#panel' + k.charAt(0).toUpperCase() + k.slice(1));
    if (p) p.classList.toggle('hidden', k !== name);
  });
}

/* ---------------- 预览纠错（无需上传文件） ---------------- */
const DEMO_TEXT =
  '这一章的内容做为铺垫，按耐不住的心情写在字里行间。\n' +
  '他迫不急待地想要出发，却又一如继往地犹豫。\n' +
  '他想要题高自己的武功境界，却始终不得其法。\n' +
  '张三丰站在山巅，俯瞰着脚下\n的云海。';

async function previewCorrect(text) {
  if (!text || !text.trim()) { toast('文本为空'); return; }
  const operation = ++previewOperation;
  renderPunctuationAdvice(null);
  try {
    const res = await fetch('/api/preview-correct', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ text, level: parseInt(segValue('#segCorrect') || '2', 10) }),
    });
    if (operation !== previewOperation) return;
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const report = await res.json();
    if (operation !== previewOperation) return;
    $('#viewUpload').classList.add('hidden');
    $('#viewResult').classList.remove('hidden');
    $('#metaTitle').textContent = '文本纠错预览';
    $('#metaAuthor').textContent = '规则层 + 统计层';
    const s = report.summary || {};
    $('#metaChars').textContent = (s.corrected_chars || 0) + ' 字';
    const bs = (s.by_source) || {};
    $('#stChapters').textContent = '—';
    $('#stRule').textContent = bs.rule || 0;
    $('#stNgram').textContent = bs.ngram || 0;
    $('#stTime').textContent = '0.00';
    renderMeta({}, {}, {});
    renderChapters([]);
    invalidateJob();
    renderPunctuationAdvice(report.paired_punctuation_advice, 'preview_request_text');
    $('#progressWrap').hidden = true;
    setSteps(-1);
    renderCorrectionEvidenceNotice(s);
    if (correctionEvidenceIncomplete(s)) {
      const rows = exactChangedSegments(report.segments);
      $('#diffOriginal').innerHTML = partialDiffHtml(rows,segsToOriginal);
      $('#diffCorrected').innerHTML = partialDiffHtml(rows,segsToCorrected);
      $('#diffSummary').textContent = '校订明细不完整 · 已定位 ' + rows.length + ' 处';
    } else {
      $('#diffOriginal').innerHTML = segsToOriginal(report.segments || []);
      $('#diffCorrected').innerHTML = segsToCorrected(report.segments || []);
      $('#diffSummary').textContent = `共 ${s.total_corrections || 0} 处修正`;
    }
    renderFiles({}, '预览模式不产出文件');
    $('#tabLlm').hidden = true;
    renderCover({}, '预览模式不生成封面');
    switchTab('diff');
    setStatus('预览完成', false);
  } catch (e) {
    if (operation !== previewOperation) return;
    toast('预览失败：' + e.message);
  }
}

/* ---------------- 报告导出 ---------------- */
function downloadReport(kind) {
  if (!state.jobId || $('#reportActions').hidden) { toast('请先完成一次完整处理'); return; }
  const jobId = state.jobId;
  const operation = jobOperation;
  const current = () => operation === jobOperation && jobId === state.jobId;
  const url = `/api/jobs/${encodeURIComponent(jobId)}/report?format=${kind}`;
  if (kind === 'md') {
    window.open(url, '_blank');
    return;
  }
  fetch(url).then(response => {
    if (!current()) return;
    if (!response.ok) throw new Error('Report download failed');
    return response.json();
  }).then(data => {
    if (!current()) return;
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = 'autobookforge_report.json';
    a.click();
    URL.revokeObjectURL(a.href);
  }).catch(() => {
    if (current()) toast('导出失败');
  });
}

/* ---------------- 事件绑定 ---------------- */
const GOLD_REVIEW_CHECKS = Object.freeze([
  ['punctuation', '成对标点'], ['numbering', '结构编号'], ['chapter_balance', '章节均衡'],
  ['rule', '规则校对'], ['cleaner_fidelity', '正文清洗保真'],
  ['repetition', '段落重复'], ['terminology', '术语变体'],
]);
const GOLD_REVIEW_STATES = new Map([
  ['collected','已收集证据'], ['not_assessed','未评估'], ['not_requested','未请求'],
]);

function readGoldReviewSummary(raw) {
  const packet = JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(raw));
  const record = obj => obj !== null && typeof obj === 'object' && !Array.isArray(obj);
  if (!record(packet) || packet.schema !== 'autobookforge.gold-review-packet.v1'
      || typeof packet.source_sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(packet.source_sha256)
      || !Number.isSafeInteger(packet.source_bytes) || packet.source_bytes < 1 || packet.source_bytes > 4 * 1024 * 1024
      || packet.source_basis !== 'utf8_input_after_optional_bom' || packet.llm_used !== false
      || packet.source_edited !== false || packet.publication_approved !== false
      || packet.disposition !== 'human_review_required' || !record(packet.checks)
      || Object.keys(packet.checks).length !== GOLD_REVIEW_CHECKS.length || !Array.isArray(packet.coverage_holds)
      || packet.coverage_holds.length > GOLD_REVIEW_CHECKS.length) throw new Error('Invalid review packet');
  const holds = new Set(packet.coverage_holds);
  const known = new Set(GOLD_REVIEW_CHECKS.map(([key])=>key));
  if (holds.size !== packet.coverage_holds.length || [...holds].some(key=>!known.has(key))) {
    throw new Error('Invalid coverage');
  }
  const checks = GOLD_REVIEW_CHECKS.map(([key,label])=>{
    const check = packet.checks[key];
    if (!record(check) || !GOLD_REVIEW_STATES.has(check.state)
        || (check.state === 'not_assessed' && !holds.has(key))
        || (check.state === 'not_requested' && holds.has(key))) throw new Error('Invalid check');
    return [key,label,GOLD_REVIEW_STATES.get(check.state),holds.has(key) ? '覆盖待核'
      : check.state === 'not_requested' ? '不适用' : '报告未标记覆盖缺口'];
  });
  return {sha256:packet.source_sha256, bytes:packet.source_bytes, checks};
}

function bindGoldReviewPacket() {
  const input = $('#goldReviewPacketFile');
  const result = $('#goldReviewPacketResult');
  const status = $('#goldReviewPacketStatus');
  const rows = $('#goldReviewPacketChecks');
  const digest = $('#goldReviewSourceSha');
  const size = $('#goldReviewSourceBytes');
  let generation = 0;
  input.addEventListener('change',async()=>{
    const current = ++generation;
    const file = input.files[0];
    const fresh = () => current === generation && input.files[0] === file;
    result.hidden = true;
    rows.replaceChildren();
    digest.textContent = '';
    size.textContent = '';
    status.textContent = '';
    if (!file) return;
    const limit = 2 * 1024 * 1024;
    if (!/\.json$/i.test(file.name) || !file.size || file.size > limit) {
      status.textContent = '请选择 2 MiB 以内的非空 JSON 文件。';
      return;
    }
    try {
      const raw = await file.arrayBuffer();
      if (!fresh()) return;
      if (raw.byteLength !== file.size || raw.byteLength > limit) throw new Error('Invalid size');
      const summary = readGoldReviewSummary(raw);
      const body = summary.checks.map(([key,...cells])=>{
        const row = document.createElement('tr');
        row.dataset.goldCheck = key;
        cells.forEach((value, i)=>{
          const cell = document.createElement(i ? 'td' : 'th');
          if (!i) cell.scope = 'row';
          cell.textContent = value;
          row.append(cell);
        });
        return row;
      });
      rows.replaceChildren(...body);
      digest.textContent = summary.sha256;
      size.textContent = String(summary.bytes);
      result.hidden = false;
      status.textContent = '已读取本地报告；未核验原稿。';
    } catch {
      if (fresh()) status.textContent = '无法读取：文件不是有效的金牌精校报告，或检查状态有冲突。';
    }
  });
}

function bindFixedLayoutCheck() {
  const node = $('#fixedLayoutCheck');
  const plan = $('#fixedLayoutManifest');
  const pictures = $('#fixedLayoutPngs');
  const button = $('#btnFixedLayoutCheck');
  const status = $('#fixedLayoutStatus');
  const cli = $('#fixedLayoutCli');
  const code = $('code', cli);
  let revision = 0;
  function clear() {
    ++revision;
    status.textContent = '';
    code.textContent = '';
    cli.hidden = true;
    button.disabled = false;
  }
  plan.addEventListener('change',clear);
  pictures.addEventListener('change',clear);
  button.addEventListener('click',async () => {
    clear();
    const chosen = plan.files[0];
    const pngs = [...pictures.files];
    const isPortable = (name,suffix) => /^[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.(json|png)$/i.test(name)
      && name.toLowerCase().endsWith(suffix) && !/^(con|prn|aux|nul|(com|lpt)[0-9])\./i.test(name);
    if (!chosen || !isPortable(chosen.name,'.json') || !chosen.size || chosen.size > 24 * 1024
        || pngs.length < 1 || pngs.length > 4 || pngs.some(pic=>!isPortable(pic.name,'.png') || !pic.size || pic.size > 4*1024*1024)
        || pngs.reduce((n,pic)=>n+pic.size,0) > 12*1024*1024
        || new Set(pngs.map(pic=>pic.name.toLowerCase())).size !== pngs.length) {
      status.textContent = '请选择大小合规的 JSON 和 1–4 张文件名互不重复的 PNG。';
      return;
    }
    const request = revision;
    const fresh = () => node.isConnected && request === revision && plan.files[0] === chosen
      && pictures.files.length === pngs.length && pngs.every((file,i)=>pictures.files[i]===file);
    const form = new FormData();
    form.append('manifest',chosen);
    for (const image of pngs) form.append('images',image);
    button.disabled = true;
    status.textContent = '正在核对固定页清单和 PNG…';
    try {
      const reply = await fetch('/api/fixed-layout-preflight',{method:'POST',body:form});
      const check = await reply.json();
      if (!fresh()) return;
      const within = (n, min, max) => Number.isSafeInteger(n) && n>=min && n<=max;
      if (!reply.ok || check?.schema !== 'autobookforge.web-fixed-layout-preflight.v1'
          || typeof check.manifest_sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(check.manifest_sha256)
          || !within(check.page_count,1,4) || check.png_count !== pngs.length || check.png_count > check.page_count
          || !within(check.pixels,1,8000000) || !within(check.pages_with_zones,0,check.page_count)
          || !within(check.ruby_spans,0,8*check.pages_with_zones) || check.export_created !== false
          || check.reader_verified !== false || check.publication_approved !== false) {
        status.textContent = '固定版式输入未通过检查；请核对清单、PNG 指纹和坐标。';
        return;
      }
      status.textContent = '输入已核对：' + check.page_count + ' 页，' + check.pages_with_zones + ' 页含亲子阅读区，'
        + check.ruby_spans + ' 条儿童注音。清单 SHA-256：' + check.manifest_sha256
        + '。未生成 EPUB，未预览画面或验证阅读器。';
      code.textContent = 'autobookforge fixed-layout-edition "' + chosen.name + '" -o "fixed-proof.epub"';
      cli.hidden = false;
    } catch { if (fresh()) status.textContent = '固定版式检查未完成；没有导出。'; }
    finally { if (fresh()) button.disabled = false; }
  });
}

function bind() {
  const dz = $('#dropzone');
  const input = $('#fileInput');

  dz.addEventListener('click', () => input.click());
  dz.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') input.click(); });
  input.addEventListener('change', () => acceptFile(input.files[0]));

  ['dragenter', 'dragover'].forEach(ev => dz.addEventListener(ev, e => {
    e.preventDefault(); dz.classList.add('dragover');
  }));
  ['dragleave', 'drop'].forEach(ev => dz.addEventListener(ev, e => {
    e.preventDefault(); dz.classList.remove('dragover');
  }));
  dz.addEventListener('drop', e => {
    const f = e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files[0];
    acceptFile(f);
  });
  window.addEventListener('dragover', e => e.preventDefault());
  window.addEventListener('drop', e => e.preventDefault());

  $('#btnStart').addEventListener('click', () => startConvert());
  $('#btnAuthoredPreflight').addEventListener('click', () => startConvert(true));
  $('#layoutPickManifest').addEventListener('click', () => {
    const setup = LAYOUT_STRUCTURES[segValue('#segStyle')];
    if (setup?.input) $(setup.input).click();
    else if (setup?.composition) {
      $('#compositionUpload').open = true;
      $('#authoredCompositionFile').focus();
    }
  });
  $('#layoutPickComposition').addEventListener('click', () => {
    if (!LAYOUT_STRUCTURES[segValue('#segStyle')]?.alsoComposition) return;
    $('#compositionUpload').open = true;
    $('#authoredCompositionFile').focus();
  });
  $('#layoutPickSupport').addEventListener('click', () => {
    const support = LAYOUT_STRUCTURES[segValue('#segStyle')]?.support;
    if (support) $(support).click();
  });
  $('#layoutPickAsset').addEventListener('click', () => {
    const asset = LAYOUT_STRUCTURES[segValue('#segStyle')]?.asset;
    if (asset) $(asset).click();
  });
  $('#figureCollectionPreflight').addEventListener('click', () => {
    if (!$('#figureCollectionFile').files[0]) { toast('请先选择插图集合 JSON。'); return; }
    startConvert(true);
    if ($('#authoredPreflightStatus').textContent) $('#authoredPreflightStatus').focus();
  });
  $('#layoutCheckManifest').addEventListener('click', () => {
    const setup = LAYOUT_STRUCTURES[segValue('#segStyle')];
    if (!setup?.input || !$(setup.input).files[0] || (setup.asset && !$(setup.asset).files[0])
        || (setup.support && !$(setup.support).files[0])) return;
    startConvert(true);
    if ($('#authoredPreflightStatus').textContent) $('#authoredPreflightStatus').focus();
  });
  for (const id of ['#dramaticScriptFile', '#authoredVerseFile', '#scholarlyNoteFile', '#referenceTableFile', '#systemPanelFile', '#authoredChatFile', '#authoredGlossaryFile', '#authoredSelfCheckFile', '#authoredTimelineFile', '#illustratedLessonFile', '#illustratedLessonPng', '#annalRecordFile', '#authoredLetterFile', '#authoredEpigraphFile', '#authoredBibliographyFile', '#authoredProcedureFile', '#authoredSidenoteFile', '#inlineFigureFile', '#inlineFigurePng', '#parallelTextFile', '#authoredWitnessFile', '#authoredCodeExampleFile', '#authoredResearchFile', '#authoredMapPlateFile']) {
    $(id).addEventListener('change', refreshLayoutStructure);
  }
  refreshLayoutStructure();
  $('#publicHistoryFile').addEventListener('change', () => {
    $('#publicHistoryConfirm').checked = false;
    $('#publicHistoryConfirmLabel').hidden = !$('#publicHistoryFile').files[0];
    refreshLayoutStructure();
    invalidateAuthoredPreflight();
  });
  for (const event of ['input', 'change']) document.addEventListener(event, e => {
    if (e.target.id !== 'compositionApprovalCheck' && e.target.closest('.side, #viewUpload')) invalidateAuthoredPreflight();
  });
  document.addEventListener('click', e => {
    if (e.target.closest('.side .seg button, #llmToggle')) invalidateAuthoredPreflight();
  });
  $('#btnReset').addEventListener('click', () => {
    invalidateAuthoredPreflight();
    ++previewOperation;
    invalidateJob();
    state.file = null;
    resetProtectedCleanerPreview(true);
    state.result = null;
    resetCleanerPreview();
    $('#uploadHint').textContent = '尚未选择文件';
    $('#viewUpload').classList.remove('hidden');
    $('#viewResult').classList.add('hidden');
    input.value = '';
    $('#dramaticScriptFile').value = '';
    $('#authoredVerseFile').value = '';
    $('#scholarlyNoteFile').value = '';
    $('#referenceTableFile').value = '';
    $('#systemPanelFile').value = '';
    $('#authoredChatFile').value = '';
    $('#authoredGlossaryFile').value = '';
    $('#authoredSelfCheckFile').value = '';
    $('#authoredWitnessFile').value = '';
    $('#authoredCodeExampleFile').value = '';
    $('#authoredResearchFile').value = '';
    $('#authoredMapPlateFile').value = '';
    $('#authoredTimelineFile').value = '';
    $('#illustratedLessonFile').value = '';
    $('#illustratedLessonPng').value = '';
    $('#authoredBibliographyFile').value = '';
    $('#authoredProcedureFile').value = '';
    $('#authoredSidenoteFile').value = '';
    $('#inlineFigureFile').value = '';
    $('#inlineFigurePng').value = '';
    $('#figureCollectionFile').value = '';
    $('#figureCollectionPngs').value = '';
    $('#figureIndexFile').value = '';
    $('#parallelTextFile').value = '';
    $('#authoredEpigraphFile').value = '';
    $('#authoredLetterFile').value = '';
    $('#annalRecordFile').value = '';
    $('#publicHistoryFile').value = '';
    $('#publicHistoryConfirm').checked = false;
    $('#publicHistoryConfirmLabel').hidden = true;
    $('#authoredCompositionFile').value = '';
    $('#authoredCompositionChildren').value = '';
    refreshLayoutStructure();
    setSteps(0, -1); setProgress(0, '就绪'); setStatus('等待任务', false);
  });

  $('#btnDemo').addEventListener('click', () => previewCorrect(DEMO_TEXT));
  $('#btnPaste').addEventListener('click', () => {
    const t = window.prompt('粘贴需要纠错的文本：');
    if (t) previewCorrect(t);
  });

  $('#btnReportJson').addEventListener('click', () => downloadReport('json'));
  $('#btnReportMd').addEventListener('click', () => downloadReport('md'));

  $$('.tab').forEach(t => t.addEventListener('click', () => switchTab(t.dataset.tab)));

  $$('.seg').forEach(seg => seg.addEventListener('click', e => {
    const btn = e.target.closest('button');
    if (!btn) return;
    const stylePicker = seg.closest('#segStyle');
    if (stylePicker) {
      $$('button', stylePicker).forEach(button => {
        const picked = button === btn;
        button.classList.toggle('on', picked);
        button.setAttribute('aria-pressed', String(picked));
      });
      const label = (btn.querySelector('span') || btn).textContent;
      const candidate = btn.hasAttribute('data-layout-candidate') ? '（候选）' : '';
      $('#layoutSelection').textContent = '当前版式：' + label + candidate;
      refreshLayoutStructure();
    } else {
      $$('button', seg).forEach(b => b.classList.remove('on'));
      btn.classList.add('on');
    }
  }));

  bindCleanerPreview();
  bindTypography();
  bindFixedLayoutCheck();
  bindGoldReviewPacket();
  bindOfflineReviewer();
  bindLlm();
  loadFonts();

  setSteps(0, -1);
  setStatus('等待任务', false);
}

/* ---------------- 精排与字体 ---------------- */
const INDENT_HINTS = {
  space: '全角空格：所有阅读器表现一致，但不随字号缩放',
  css: 'CSS 2em：随字号缩放（更正确），老 Kindle 可能丢失缩进',
  spacing: '段间距：零缩进 + 段间留白，西式排版',
};

const ORNAMENT_HINTS = {
  none: '不添加装饰符号',
  chapter: '每章开头一个装饰符号',
  segment: '按字数切出逻辑页，每页顶部一个纹样（与阅读器真实分页不重合）',
};

function valOf(sel) {
  const el = $(sel);
  return el ? el.value : '';
}

function bindTypography() {
  document.addEventListener('click', (e) => {
    const b = e.target.closest('#segIndent button, #segOrnament button');
    if (!b) return;
    const box = b.parentElement;
    if (!box) return;
    if (box.id === 'segIndent') {
      const h = $('#hintIndent');
      if (h) h.textContent = INDENT_HINTS[b.dataset.value] || '';
    } else if (box.id === 'segOrnament') {
      const h = $('#hintOrnament');
      if (h) h.textContent = ORNAMENT_HINTS[b.dataset.value] || '';
    }
  });
}

async function loadFonts() {
  try {
    const res = await fetch('/api/fonts');
    if (!res.ok) return;
    fillFontSelects(await res.json());
  } catch (e) { /* 离线打开时忽略 */ }
}

let FONT_LIST = [];
const FONT_ROLE_ORDER = ['正文', '章题', '引文'];

function fillFontSelects(data) {
  const list = (data && data.fonts) || [];
  FONT_LIST = list.filter(f => f.role !== 'unused');
  const groups = new Map();
  FONT_LIST.forEach((f) => {
    const k = f.role_label || '其他';
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k).push(f);
  });
  const keys = [...groups.keys()].sort((a, b) => {
    const ia = FONT_ROLE_ORDER.indexOf(a), ib = FONT_ROLE_ORDER.indexOf(b);
    return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib);
  });
  let html = '<option value="">随风格自动选择</option>';
  keys.forEach((k) => {
    html += '<optgroup label="' + escapeHtml(k) + '">' +
      groups.get(k).map(f => '<option value="' + f.id + '">' + escapeHtml(f.label) + '</option>').join('') +
      '</optgroup>';
  });
  const pairs = [
    ['#selFontBody', (data && data.roles && data.roles.body) || ''],
    ['#selFontTitle', (data && data.roles && data.roles.title) || ''],
  ];
  pairs.forEach((p) => {
    const el = $(p[0]);
    if (!el) return;
    el.innerHTML = html;
    if (p[1] && FONT_LIST.some(f => f.id === p[1])) el.value = p[1];
    el.addEventListener('change', updateFontHint);
  });
  updateFontHint();
}

function updateFontHint() {
  const el = $('#hintFont');
  if (!el) return;
  const pick = (sel) => FONT_LIST.find(f => f.id === (($(sel) || {}).value || ''));
  const b = pick('#selFontBody');
  const t = pick('#selFontTitle');
  const bits = [];
  if (b) bits.push('正文 ' + b.label + ' ' + b.size_mb + 'MB');
  if (t) bits.push('章题 ' + t.label + ' ' + t.size_mb + 'MB');
  el.textContent = bits.length
    ? bits.join('　') + '　子集化后嵌入，按本书用字裁剪'
    : '随风格自动选择：由排版风格决定字体体系，按本书用字子集化后嵌入';
}

function renderTypo(typo) {
  const ml = $('#metaLine');
  if (!ml || !typo || !Object.keys(typo).length) return;
  const f = typo.fonts || {};
  const faces = f.faces || [];
  const bits = [
    '精排 <b>' + escapeHtml(typo.style || '-') + '</b>',
    '缩进 <b>' + escapeHtml(typo.indent_mode || '-') + '</b>',
    '纹样 <b>' + escapeHtml(typo.page_ornament || '-') + '</b>',
  ];
  if (faces.length) {
    bits.push('内嵌字体 <b>' + faces.map(x => escapeHtml(x.family)).join('、') + '</b>');
    bits.push('增量 <b>' + (f.total_out_mb || 0).toFixed(2) + ' MB</b>');
  } else {
    bits.push('内嵌字体 <b>无（系统回退）</b>');
  }
  if (typo.vertical) bits.push('<b>竖排</b>');
  const span = document.createElement('span');
  span.className = 'typo-line';
  span.innerHTML = bits.join('　');
  ml.appendChild(document.createElement('br'));
  ml.appendChild(span);
  ml.hidden = false;
}

/* ==================== LLM 增强 ==================== */
const LLM_TASK_ORDER = ['chapter_titles', 'blank_titles', 'cover_params', 'proofread', 'ad_filter', 'toc', 'spelling', 'grammar'];

function llmSetState(data) {
  state.llm = data || {};
  state.llmEnabled = !!(data && data.enabled);
  const configured = !!(data && data.configured);
  const el = $('#llmState');
  el.textContent = configured ? (data.active ? '已启用' : '已配置未启用') : '未配置';
  el.classList.toggle('on', !!(data && data.active));
  el.classList.toggle('err', !configured);
  const meta = $('#llmMeta');
  meta.textContent = configured
    ? `${data.model || '未指定模型'}　·　${data.base_url || ''}　·　密钥 ${data.api_key || '未设置'}`
    : '未填写 API 地址与密钥，LLM 增强会自动跳过';
  const sw = $('#llmToggle');
  sw.setAttribute('aria-checked', configured && data && data.enabled ? 'true' : 'false');
  if (data && data.budget) {
    $$('#segBudget button').forEach(b => b.classList.toggle('on', b.dataset.value === data.budget));
  }
}

async function loadLlmSettings() {
  try {
    const res = await fetch('/api/llm/settings');
    if (!res.ok) return;
    const data = await res.json();
    llmSetState(data);
    fillLlmModal(data);
  } catch (e) { /* 静默 */ }
}

function fillLlmModal(data) {
  if (!data) return;
  $('#inpBaseUrl').value = data.base_url || '';
  $('#inpApiKey').value = data.api_key || '';
  $('#inpModel').value = data.model || '';
  $('#inpTemp').value = data.temperature != null ? data.temperature : 0.3;
  $('#inpMaxTokens').value = data.max_tokens || 2048;
  $('#inpTimeout').value = data.timeout || 60;
  $('#inpRetries').value = data.retries != null ? data.retries : 2;
  $('#chkJsonMode').checked = data.json_mode !== false;
  $('#chkPrefix').checked = data.prefix_cache !== false;
  $('#chkLocalCache').checked = data.use_cache !== false;
  fillThinkingSelect(data);
  $('#llmSavedPath').textContent = data.saved_path ? ('配置写入：' + data.saved_path) : '';
  renderLlmTasks(data);
  renderLlmStrategies(data.strategies || []);
}

function fillThinkingSelect(data) {
  const sel = $('#selThinking');
  if (!sel) return;
  const modes = data.thinking_modes || [];
  state.thinkingModes = modes.map(m => m.id);
  sel.innerHTML = modes.map(m =>
    `<option value="${escapeHtml(m.id)}">${escapeHtml(m.name)}</option>`).join('');
  sel.value = data.thinking && modes.some(m => m.id === data.thinking) ? data.thinking : 'auto';
  const hint = $('#thinkingHint');
  if (hint) hint.textContent = data.thinking_hint || '';
}

function renderLlmTasks(data) {
  const labels = data.task_labels || {};
  const descs = data.task_descriptions || {};
  const tasks = data.tasks || {};
  const ids = data.task_ids || LLM_TASK_ORDER;
  $('#llmTaskGrid').innerHTML = ids.map(id => `
    <div class="task-item">
      <label class="check"><input type="checkbox" data-task="${escapeHtml(id)}" ${tasks[id] ? 'checked' : ''}><i></i><span class="t-name">${escapeHtml(labels[id] || id)}</span></label>
      <span class="t-desc">${escapeHtml(descs[id] || '')}</span>
    </div>`).join('');
}

function renderLlmStrategies(list) {
  $('#llmStrategyGrid').innerHTML = (list || []).map(s =>
    `<div class="strategy"><b>${escapeHtml(s.name)}</b><span>${escapeHtml(s.effect || '')}</span></div>`).join('');
}

function collectLlmPayload() {
  const tasks = {};
  $$('#llmTaskGrid input[data-task]').forEach(i => { tasks[i.dataset.task] = i.checked; });
  return {
    enabled: $('#llmToggle').getAttribute('aria-checked') === 'true',
    base_url: $('#inpBaseUrl').value.trim(),
    api_key: $('#inpApiKey').value.trim(),
    model: $('#inpModel').value.trim(),
    temperature: parseFloat($('#inpTemp').value || '0.3'),
    max_tokens: parseInt($('#inpMaxTokens').value || '2048', 10),
    timeout: parseInt($('#inpTimeout').value || '60', 10),
    retries: parseInt($('#inpRetries').value || '2', 10),
    concurrency: (state.llm && state.llm.concurrency) || 4,
    budget: segValue('#segBudget') || 'standard',
    json_mode: $('#chkJsonMode').checked,
    prefix_cache: $('#chkPrefix').checked,
    use_cache: $('#chkLocalCache').checked,
    thinking: ($('#selThinking') && $('#selThinking').value) || 'auto',
    tasks,
  };
}

async function saveLlmSettings() {
  const btn = $('#btnSaveLlm');
  btn.disabled = true;
  try {
    const res = await fetch('/api/llm/settings', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(collectLlmPayload()),
    });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const data = await res.json();
    llmSetState(data);
    fillLlmModal(data);
    toast('设置已保存');
  } catch (e) {
    toast('保存失败：' + e.message);
  } finally {
    btn.disabled = false;
  }
}

function llmTestPayload() {
  return {
    base_url: $('#inpBaseUrl').value.trim(),
    api_key: $('#inpApiKey').value.trim(),
    model: $('#inpModel').value.trim(),
    timeout: parseInt($('#inpTimeout').value || '60', 10),
    thinking: ($('#selThinking') && $('#selThinking').value) || 'auto',
  };
}

async function testLlm() {
  const box = $('#llmTestResult');
  box.hidden = false;
  box.className = 'test-result';
  box.textContent = '正在测试连通性…';
  try {
    const res = await fetch('/api/llm/test', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(llmTestPayload()),
    });
    const data = await res.json();
    box.className = 'test-result ' + (data.ok ? 'ok' : 'bad');
    box.textContent = (data.ok ? '连通正常' : '连接失败') + '　' + (data.detail || '') + '　' + (data.latency_ms || 0) + ' ms';
  } catch (e) {
    box.className = 'test-result bad';
    box.textContent = '测试失败：' + e.message;
  }
}

async function fetchModels() {
  const box = $('#llmTestResult');
  box.hidden = false;
  box.className = 'test-result';
  box.textContent = '正在拉取模型列表…';
  try {
    const res = await fetch('/api/llm/models', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(llmTestPayload()),
    });
    const data = await res.json();
    const models = data.models || [];
    $('#modelOptions').innerHTML = models.map(m => `<option value="${escapeHtml(m)}"></option>`).join('');
    box.className = 'test-result ' + (data.ok ? 'ok' : 'bad');
    box.textContent = data.ok ? `共 ${models.length} 个模型，可在「模型名称」输入框下拉选择` : ('拉取失败：' + (data.detail || ''));
  } catch (e) {
    box.className = 'test-result bad';
    box.textContent = '拉取失败：' + e.message;
  }
}

function openLlmModal() { $('#llmModal').hidden = false; }
function closeLlmModal() { $('#llmModal').hidden = true; }

function llmDeepLink() {
  try {
    if (new URLSearchParams(location.search).get('settings') === '1') openLlmModal();
  } catch (e) { /* 忽略 */ }
}

const COST_LABELS = {
  batch_merge: '批量合并', rules_first: '规则前置', digest_input: '摘要输入',
  patch_output: '修改点输出', prefix_cache: '前缀缓存',
  schema_retry: '结构化输出（一次通过率）', local_cache: '本地缓存',
};

function renderLlmReport(rep) {
  const tasks = rep.tasks || {};
  const usage = rep.usage || {};
  const cost = rep.cost || {};
  const active = !!rep.active;

  $('#llmReportMeta').textContent = active
    ? `${rep.model || ''}　预算档位 ${rep.budget_label || ''}　调用 ${usage.calls || 0} 次`
    : (rep.enabled ? '未启用：缺少 API 地址 / 密钥 / 模型名' : '本次运行未启用');
  const tokens = (usage.prompt_tokens || 0) + (usage.completion_tokens || 0);
  $('#llmReportTokens').textContent = tokens.toLocaleString() + ' token';

  const labelMap = (state.llm && state.llm.task_labels) || {};
  const rows = Object.keys(tasks).map(id => {
    const t = tasks[id] || {};
    const status = t.skipped
      ? `<span class="skipped">${escapeHtml(t.skipped)}</span>`
      : `调用 ${t.calls || 0} 次　送检 ${t.items_sent || 0} / ${t.items_total || 0}　生效 ${t.applied || 0}`;
    return `<tr><td>${escapeHtml(labelMap[id] || id)}</td><td>${status}</td></tr>`;
  });
  $('#llmTaskTable').innerHTML = rows.length
    ? `<tr><th>任务</th><th>执行情况</th></tr>${rows.join('')}`
    : '<tr><td>本次运行没有产生 LLM 任务记录</td></tr>';

  const costRows = Object.keys(cost).map(k => {
    const c = cost[k] || {};
    let main = '';
    let ratio = null;
    if (k === 'prefix_cache') { ratio = c.hit_ratio; main = `命中 ${c.cached_tokens || 0} / 输入 ${c.prompt_tokens || 0}`; }
    else if (k === 'schema_retry') { ratio = 1 - (c.retry_ratio || 0); main = `重试 ${c.retries || 0} / 调用 ${c.calls || 0}`; }
    else if (k === 'local_cache') { main = `命中 ${c.hits || 0} 次`; }
    else if (k === 'rules_first') { ratio = c.saved_ratio; main = `规则消化 ${c.handled_by_rules || 0} / ${c.total || 0}`; }
    else if (k === 'batch_merge') { ratio = c.saved_ratio; main = `请求 ${c.calls || 0} / 逐条 ${c.sequential_baseline || 0}`; }
    else { ratio = c.saved_ratio; main = `基线 ${c.baseline_tokens || 0} / 实际 ${c.actual_prompt_tokens || c.actual_completion_tokens || 0}`; }
    const pct = ratio != null ? Math.round(ratio * 100) + '%' : '—';
    const barW = ratio != null ? Math.max(2, Math.round(ratio * 88)) : 0;
    const cell = ratio != null ? `<span class="bar" style="width:${barW}px"></span> ${pct}` : pct;
    return `<tr><td>${COST_LABELS[k] || k}<div class="llm-note">${escapeHtml(c.note || '')}</div></td><td>${main}</td><td class="num">${cell}</td></tr>`;
  });
  $('#llmCostTable').innerHTML = costRows.length
    ? `<tr><th>降本机制</th><th>核算口径</th><th class="num">指标</th></tr>${costRows.join('')}`
    : '<tr><td>未采集到降本数据</td></tr>';

  const notes = rep.notes || [];
  $('#llmNotes').innerHTML = notes.length
    ? notes.map(n => `<li>${escapeHtml(n)}</li>`).join('')
    : '<li>无</li>';
}

function bindLlm() {
  $('#btnLlmSettings').addEventListener('click', openLlmModal);
  $$('#llmModal [data-close]').forEach(el => el.addEventListener('click', closeLlmModal));
  document.addEventListener('keydown', e => { if (e.key === 'Escape') closeLlmModal(); });
  $('#btnSaveLlm').addEventListener('click', saveLlmSettings);
  $('#btnTestLlm').addEventListener('click', testLlm);
  $('#btnFetchModels').addEventListener('click', fetchModels);
  $('#llmToggle').addEventListener('click', () => {
    const el = $('#llmToggle');
    const on = el.getAttribute('aria-checked') === 'true';
    el.setAttribute('aria-checked', on ? 'false' : 'true');
    state.llmEnabled = !on;
  });
  loadLlmSettings();
  llmDeepLink();
}

document.addEventListener('DOMContentLoaded', bind);
