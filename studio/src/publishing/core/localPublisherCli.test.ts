// @ts-nocheck - Opt-in Node fixture; the Studio config does not include Node types.
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, rmdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, isAbsolute, join } from 'node:path';
import { expect, it } from 'vitest';
import { comparePublisherReceipts } from './localPublisherReview';

const exe = process.env.ABF_PUBLISHER_FIXTURE_EXE;
it.skipIf(!exe)('compares actual native CLI snapshots and rejects another local project with identical bytes', () => {
  if (!exe || !isAbsolute(exe) || basename(exe).toLowerCase() !== 'abf.exe') throw new Error('Expected the approved absolute abf.exe');
  const temp = mkdtempSync(join(tmpdir(), 'abf-receipt-parity-'));
  try {
    for (const name of ['alpha', 'beta']) {
      const dir = join(temp, name);
      mkdirSync(dir);
      writeFileSync(join(dir, 'Bookfile.toml'), "[book]\ntitle='Offline fixture'\n", { flag: 'wx' });
      writeFileSync(join(dir, 'proof.html'), '<html>Identical local fixture.</html>', { flag: 'wx' });
      writeFileSync(join(temp, name + '.json'), JSON.stringify({ schema_version: 1, project_id: name,
        actors: { writer: 'author', reviewer: 'editor' } }), { flag: 'wx' });
    }
    const run = (name, ...args) => execFileSync(exe, [
      'publisher', name, '--project-id', name, '--roster', name + '.json', ...args,
    ], { cwd: temp, encoding: 'utf8', timeout: 5000, windowsHide: true, maxBuffer: 64_000 });
    const alpha = run('alpha', 'handoff', '--edition-id', 'proof-1', '--package', 'proof.html');
    const beta = run('beta', 'handoff', '--edition-id', 'proof-1', '--package', 'proof.html');
    const digest = JSON.parse(alpha).blake3;
    expect(JSON.parse(beta).blake3).toBe(digest);
    run('alpha', 'init');
    run('alpha', 'act', 'submit-draft', '--actor', 'writer', '--expected-revision', '0',
      '--edition-id', 'proof-1', '--package', 'proof.html', '--handoff-blake3', digest);
    const next = run('alpha', 'next', '--actor', 'reviewer');
    expect(comparePublisherReceipts(next, alpha)).toMatchObject({
      status: 'match_active_package', revision: 1, role: 'editor', actor: 'reviewer',
    });
    expect(comparePublisherReceipts(next, beta)).toEqual({ status: 'hold', reason: 'project' });
    run('alpha', 'act', 'approve-editorial', '--actor', 'reviewer', '--expected-revision', '1',
      '--edition-id', 'proof-1', '--package', 'proof.html', '--handoff-blake3', digest);
    // Comparison does not call the CLI, so old pasted text still compares against
    // itself. A fresh native snapshot no longer lists an editorial action.
    expect(comparePublisherReceipts(next, alpha)).toMatchObject({ status: 'match_active_package' });
    expect(comparePublisherReceipts(run('alpha', 'next', '--actor', 'reviewer'), alpha))
      .toEqual({ status: 'hold', reason: 'no_actions' });
  } finally {
    for (const name of ['alpha', 'beta']) {
      const dir = join(temp, name);
      for (const file of ['Bookfile.toml', 'proof.html', '.abf-publisher-workflow.json']) rmSync(join(dir, file), { force: true });
      rmSync(join(temp, name + '.json'), { force: true });
      try { rmdirSync(dir); } catch { /* Never recursively delete unexpected files. */ }
    }
    try { rmdirSync(temp); } catch { /* Only known fixture members are removed. */ }
  }
}, 25_000);
