/* Local-only file fingerprint preview and manual private-edition CLI handoff. */
(() => {
  'use strict';
  const root = document.getElementById('privateEdition');
  if (!root) return;
  const $ = selector => root.querySelector(selector);
  const MiB = 1024 * 1024;
  const sourceLimit = 4 * MiB, configLimit = 256 * 1024, epubLimit = 32 * MiB;
  const zipLimit = sourceLimit + configLimit + epubLimit + 12288;
  const hex = /^[a-f0-9]{64}$/;
  const create = {
    files: [$('#privateSource'), $('#privateConfig'), $('#privateEpub')],
    expected: $('#privateEpubPin'), status: $('#privateCreateStatus'),
    button: $('#privatePrepareCreate'), command: $('#privateCreateCommand'), version: 0,
  };
  const restore = {
    files: [$('#privateArchive')],
    expected: $('#privateArchivePin'), status: $('#privateRestoreStatus'),
    button: $('#privatePrepareRestore'), command: $('#privateRestoreCommand'), version: 0,
  };
  let busy = false;

  function reset(panel) {
    panel.version++;
    panel.command.hidden = true;
    panel.command.value = '';
    panel.status.textContent = '';
  }

  for (const panel of [create, restore]) {
    for (const input of panel.files) input.addEventListener('change', () => reset(panel));
    panel.expected.addEventListener('input', () => reset(panel));
  }

  function restoreReceipt(value) {
    const text = value.trim();
    if (hex.test(text.toLowerCase())) return {pin:text.toLowerCase(),members:[]};
    if (!text || text.length > 4096) return null;
    const exact = (object, keys) => object && typeof object === 'object' && !Array.isArray(object)
      && Object.keys(object).length === keys.length && keys.every(key => Object.hasOwn(object,key));
    const reserved = /^(?:CON|PRN|AUX|NUL|CLOCK\$|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³])$/i;
    const roles = [
      ['source','原稿',sourceLimit,/\.(?:txt|md|markdown)$/i],
      ['configuration','配置',configLimit,/\.(?:toml|json|ya?ml)$/i],
      ['epub','EPUB',epubLimit,/\.epub$/i],
    ];
    try {
      const report = JSON.parse(text);
      // The CLI emits ordinary JSON; compacting only whitespace outside strings
      // rejects duplicate keys rather than silently trusting the final value.
      const compact = text.replace(/"(?:\\.|[^"\\])*"|\s+/g, part => part.startsWith('"') ? part : '');
      if (JSON.stringify(report) !== compact || !exact(report, [
        'schema','members','archive_sha256','state','source_export_lineage_verified','publication_approved',
      ]) || report.schema !== 'autobookforge.private-edition-snapshot.v1'
          || report.state !== 'archived_locally_only' || report.source_export_lineage_verified !== false
          || report.publication_approved !== false || typeof report.archive_sha256 !== 'string'
          || !hex.test(report.archive_sha256) || !exact(report.members, roles.map(role=>role[0]))) return null;
      const members = [];
      for (const [role,label,limit,extension] of roles) {
        const member = report.members[role];
        if (!exact(member,['name','bytes','sha256']) || typeof member.name !== 'string'
            || !extension.test(member.name) || member.name !== member.name.trim()
            || member.name !== member.name.normalize('NFC') || member.name.startsWith('.')
            || reserved.test(member.name.split('.')[0].trimEnd())
            || /[<>:"/\\|?*\p{C}]/u.test(member.name) || new TextEncoder().encode(member.name).length > 160
            || !Number.isSafeInteger(member.bytes) || member.bytes < 1 || member.bytes > limit
            || typeof member.sha256 !== 'string' || !hex.test(member.sha256)) return null;
        members.push({label,name:member.name,bytes:member.bytes});
      }
      return {pin:report.archive_sha256,members};
    } catch { return null; }
  }

  function admits(file, extension, limit) {
    return file && extension.test(file.name) && Number.isSafeInteger(file.size) && file.size > 0 && file.size <= limit;
  }

  async function fingerprint(file) {
    const bytes = await file.arrayBuffer();
    if (bytes.byteLength !== file.size) throw new Error('changed local file');
    const result = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
    if (result.length !== 32) throw new Error('invalid fingerprint');
    return Array.from(result, byte => byte.toString(16).padStart(2, '0')).join('');
  }

  async function review(panel, files, work) {
    if (busy) return;
    if (!globalThis.crypto?.subtle?.digest) {
      panel.status.textContent = '当前浏览器页面不支持本地指纹检查。请使用 HTTPS 或本机地址，或直接运行本地归档工具。';
      return;
    }
    const version = panel.version;
    const expected = panel.expected.value;
    const current = () => version === panel.version && panel.expected.value === expected
      && panel.files.every((input, index) => input.files[0] === files[index]);
    busy = create.button.disabled = restore.button.disabled = true;
    panel.status.textContent = '正在本机计算文件指纹，不上传文件。';
    try {
      await work(current);
    } catch {
      if (current()) panel.status.textContent = '无法读取当前文件。请重新选择原文件后再试。';
    } finally {
      busy = create.button.disabled = restore.button.disabled = false;
    }
  }

  function show(panel, text, command) {
    panel.status.textContent = text;
    panel.command.value = command;
    panel.command.hidden = false;
  }

  create.button.addEventListener('click', () => {
    if (busy) return;
    reset(create);
    const files = create.files.map(input => input.files[0]);
    if (!admits(files[0], /\.(?:txt|md|markdown)$/i, sourceLimit)
        || !admits(files[1], /\.(?:toml|json|ya?ml)$/i, configLimit)
        || !admits(files[2], /\.epub$/i, epubLimit)) {
      create.status.textContent = '请选择原稿（4 MiB）、配置（256 KiB）和 EPUB（32 MiB）以内的三个非空文件。';
      return;
    }
    const pin = create.expected.value.trim().toLowerCase();
    if (pin && !hex.test(pin)) {
      create.status.textContent = '可选 EPUB 指纹必须是 64 位十六进制字符。';
      return;
    }
    review(create, files, async current => {
      const hashes = [];
      for (const file of files) {
        hashes.push(await fingerprint(file));
        if (!current()) return;
      }
      if (pin && hashes[2] !== pin) {
        create.status.textContent = '本地 EPUB 与填写的核验指纹不一致；没有生成归档命令。';
        return;
      }
      const summary = files.map((file, i) => file.name + '（' + file.size + ' 字节）：' + hashes[i]).join('；');
      show(create, '本地文件指纹已核对。' + summary + '。请在项目根目录手动运行，保存输出中的 archive_sha256。',
        ['$abfSource = Read-Host "原稿路径"',
          '$abfConfig = Read-Host "配置或 Bookfile 路径"',
          '$abfEpub = Read-Host "导出 EPUB 路径"',
          '$abfZip = Read-Host "新 ZIP 路径"',
          'python tools/archive_private_edition.py create "$abfSource" "$abfConfig" "$abfEpub" "$abfZip"'
            + ' --source-sha256 ' + hashes[0] + ' --configuration-sha256 ' + hashes[1]
            + ' --epub-sha256 ' + hashes[2]].join('\n'));
    });
  });

  restore.button.addEventListener('click', () => {
    if (busy) return;
    reset(restore);
    const file = restore.files[0].files[0];
    const receipt = restoreReceipt(restore.expected.value);
    if (!admits(file, /\.zip$/i, zipLimit) || !receipt) {
      restore.status.textContent = '请选择大小合规的本地快照 ZIP，并粘贴创建时另存的完整 JSON 回执或 64 位 archive_sha256。';
      return;
    }
    review(restore, [file], async current => {
      const actual = await fingerprint(file);
      if (!current()) return;
      if (actual !== receipt.pin) {
        restore.status.textContent = '本地 ZIP 与保存的快照指纹不一致；没有生成恢复命令。';
        return;
      }
      const members = receipt.members.map(({label,name,bytes}) => label + '：' + name + '（' + bytes + ' 字节）');
      const summary = members.length ? ' 回执记录：' + members.join('；') + '。' : '';
      show(restore, '快照字节与保存的指纹一致。此处没有解包或恢复；本地工具运行时会重新检查 ZIP 内容及新目录。' + summary,
        ['$abfZip = Read-Host "快照 ZIP 路径"',
          '$abfTarget = Read-Host "不存在的新目录路径"',
          'python tools/archive_private_edition.py restore "$abfZip" "$abfTarget" --archive-sha256 ' + actual].join('\n'));
    });
  });
})();
