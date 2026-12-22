/* Prepare manual, offline commands for the exact authored link and EPUB. */
(() => {
  'use strict';
  const panel = document.getElementById('printLinkHandoff');
  if (!panel) return;
  const $ = id => panel.querySelector('#'+id);
  const manifest = $('printLinkManifest'), epub = $('printLinkEpub'), pin = $('printLinkEpubPin');
  const directory = $('printLinkDirectory'), size = $('printLinkMm');
  const action = $('btnPrintLinkHandoff'), status = $('printLinkHandoffStatus'), command = $('printLinkCommand');
  const hex = /^[a-f0-9]{64}$/;
  let version = 0;
  function clear() {
    version++;
    status.textContent = '';
    command.hidden = true;
    command.value = '';
  }
  for (const input of [manifest,epub,pin,directory,size]) {
    input.addEventListener('input',clear);
    input.addEventListener('change',clear);
  }
  function admissible(file,suffix,limit) {
    return file && suffix.test(file.name) && Number.isSafeInteger(file.size) && file.size > 0 && file.size <= limit;
  }
  async function digest(file) {
    const bytes = await file.arrayBuffer();
    if (bytes.byteLength !== file.size) throw new Error('changed file');
    return Array.from(new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256',bytes)),
      n=>n.toString(16).padStart(2,'0')).join('');
  }
  action.addEventListener('click',async () => {
    clear();
    const files = [manifest.files[0],epub.files[0]];
    const selected = [pin.value, directory.value, size.value];
    const [p,out,mm] = selected.map(value => value.trim());
    const saved = p.toLowerCase();
    const currentVersion = version;
    const current = () => currentVersion === version && files[0] === manifest.files[0] && files[1] === epub.files[0]
      && selected.every((value,i)=>value === [pin.value,directory.value,size.value][i]);
    if (!admissible(files[0],/\.json$/i,8*1024) || !admissible(files[1],/\.epub$/i,32*1024*1024)
        || (saved && !hex.test(saved)) || !/^[a-z0-9][a-z0-9_-]{0,63}$/i.test(out)
        || /^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/i.test(out)
        || !/^(?:[3-7][0-9]|80)$/.test(mm)) {
      status.textContent = '请选择 8 KiB 内的链接 JSON、32 MiB 内的 EPUB、30–80 mm 的整数尺寸和安全的新目录名。';
      return;
    }
    if (!globalThis.crypto?.subtle?.digest) {
      status.textContent = '当前页面无法计算文件指纹。请使用本机服务地址或 HTTPS。';
      return;
    }
    action.disabled = true;
    status.textContent = '正在本机计算两份文件的指纹。';
    try {
      const manifestSha = await digest(files[0]);
      if (!current()) return;
      const epubSha = await digest(files[1]);
      if (!current()) return;
      if (!hex.test(manifestSha) || !hex.test(epubSha) || (saved && saved !== epubSha)) {
        status.textContent = 'EPUB 与已核验的指纹不一致，没有准备命令。';
        return;
      }
      const tool = 'python tools/prepare_print_link.py --out ' + out + ' --manifest-sha256 ' + manifestSha;
      command.value = [
        '$abfManifest = Read-Host "链接 JSON 的本地路径"',
        '$abfEpub = Read-Host "对应 EPUB 的本地路径"',
        tool + ' --size-mm ' + mm + ' -- "$abfManifest"',
        'if ($LASTEXITCODE -eq 0) {',
        '  '+tool+' --verify-epub "$abfEpub" --epub-sha256 '+epubSha+' -- "$abfManifest"',
        '}',
      ].join('\n');
      command.hidden = false;
      status.textContent = '文件指纹已核对。只准备了手动命令，尚未生成二维码、访问目标或检查书内链接。';
    } catch {
      if (current()) status.textContent = '无法读取所选本地文件。';
    } finally {
      action.disabled = false;
    }
  });
})();
