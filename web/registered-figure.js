/* Prepare an ordinary figure manifest from explicitly selected local registry bytes. */
(() => {
  'use strict';
  const root = document.getElementById('registeredFigure');
  if (!root) return;
  const input = key => root.querySelector('[data-figure-input="' + key + '"]');
  const registry = input('registry'), asset = input('asset'), consent = input('consent');
  const image = input('image'), evidence = input('evidence'), chapter = input('chapter');
  const placement = input('placement'), location = input('location'), alt = input('alt'), caption = input('caption');
  const scope = root.querySelector('[data-figure-scope]'), status = root.querySelector('[data-figure-status]');
  const button = root.querySelector('[data-figure-download]');
  const hex = /^[a-f0-9]{64}$/;
  const leaf = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}\.[A-Za-z0-9]{1,8}$/;
  const png = /^[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.png$/i;
  const reserved = /^(?:con|prn|aux|nul|(?:com|lpt)[0-9])$/i;
  const header = [137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82];
  const available = () => typeof globalThis.crypto?.subtle?.digest === 'function';
  const exact = (object, keys) => object && typeof object === 'object' && !Array.isArray(object)
    && Object.keys(object).length === keys.length && keys.every(key => Object.hasOwn(object,key));
  const line = (value, limit) => typeof value === 'string' && value.length > 0 && value === value.trim()
    && [...value].length <= limit && !/[\u0000-\u001f\ud800-\udfff\ufffe\uffff]/u.test(value);
  const sized = (file, limit) => file && Number.isSafeInteger(file.size) && file.size > 0 && file.size <= limit;
  let rows = new Map(), registryGeneration = 0, generation = 0, busy = false;

  function parseRegistry(raw) {
    const data = JSON.parse(raw);
    // JSON.parse takes the last duplicate key; reject duplicates at every object level.
    const tokens = /"(?:\\.|[^"\\])*"|[{}\[\]]/gs;
    const colon = /\s*:/y;
    const stack = [];
    for (let match; (match = tokens.exec(raw)); ) {
      const token = match[0];
      if (token === '{' || token === '[') stack.push(token === '{' ? new Set() : null);
      else if (token === '}' || token === ']') stack.pop();
      else if (stack.at(-1)) {
        colon.lastIndex = tokens.lastIndex;
        if (!colon.test(raw)) continue;
        const key = JSON.parse(token), keys = stack.at(-1);
        if (keys.has(key)) throw new Error('duplicate');
        keys.add(key);
      }
    }
    if (!exact(data,['schema','assets']) || data.schema !== 'autobookforge.local-assets.v1'
        || !data.assets || typeof data.assets !== 'object' || Array.isArray(data.assets)) throw new Error('schema');
    const entries = Object.entries(data.assets);
    if (!entries.length || entries.length > 128 ||
        entries.some(([id])=>!/^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(id))) throw new Error('entries');
    return new Map(entries);
  }
  function entryFor(id) {
    const entry = rows.get(id);
    if (!exact(entry,['png','png_sha256','evidence','evidence_sha256','source_label','credit','human_use_scope'])
        || typeof entry.png !== 'string' || !png.test(entry.png) || reserved.test(entry.png.slice(0,-4))
        || typeof entry.evidence !== 'string' || !leaf.test(entry.evidence)
        || entry.evidence.toLowerCase() === entry.png.toLowerCase()
        || [entry.png_sha256,entry.evidence_sha256].some(pin=>typeof pin !== 'string' || !hex.test(pin))
        || ![entry.source_label,entry.credit,entry.human_use_scope].every(value=>line(value,512))) return null;
    return entry;
  }
  async function bytes(file) {
    const buffer = await file.arrayBuffer();
    if (buffer.byteLength !== file.size) throw new Error('changed local file');
    return buffer;
  }
  async function hash(buffer) {
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256',buffer));
    if (digest.length !== 32) throw new Error('invalid fingerprint');
    return Array.from(digest,byte=>byte.toString(16).padStart(2,'0')).join('');
  }
  function fileIsPng(buffer) {
    if (buffer.byteLength < 24) return false;
    const view = new DataView(buffer);
    if (!header.every((byte,i)=>view.getUint8(i)===byte)) return false;
    const width = view.getUint32(16), height = view.getUint32(20);
    return width >= 1 && height >= 1 && width <= 8192 && height <= 8192 && width*height <= 4000000;
  }
  const invalidate = () => {
    generation++;
    consent.checked = false;
    status.textContent = '';
  };
  consent.addEventListener('change',()=>{generation++;});
  for (const field of [image,evidence,chapter,placement,location,alt,caption]) {
    field.addEventListener('input',invalidate);
    field.addEventListener('change',invalidate);
  }
  asset.addEventListener('change',()=>{
    invalidate();
    const row = entryFor(asset.value);
    scope.textContent = row ? '来源：' + row.source_label + '；已登记用途：' + row.human_use_scope + '；原署名：' + row.credit
      + '。请选择 ' + row.png + ' 和 ' + row.evidence + '。'
      : (asset.value ? '这项登记不符合 Web 插图或证据要求。' : '');
  });
  registry.addEventListener('change',async ()=>{
    invalidate();
    rows = new Map();
    const issued = ++registryGeneration;
    const file = registry.files[0];
    asset.replaceChildren(new Option('选择素材编号',''));
    asset.disabled = true;
    scope.textContent = '';
    if (!sized(file,64*1024) || !/\.json$/i.test(file.name)) {
      status.textContent = '请选择不超过 64 KiB 的本地素材登记 JSON。';
      return;
    }
    try {
      const parsed = parseRegistry(new TextDecoder('utf-8',{fatal:true}).decode(await bytes(file)));
      if (issued !== registryGeneration || registry.files[0] !== file) return;
      rows = parsed;
      for (const id of rows.keys()) asset.append(new Option(id,id));
      asset.disabled = false;
      status.textContent = '登记已在本地打开。请选择要使用的素材。';
    } catch { if (issued === registryGeneration) status.textContent = '登记 JSON 无法核对或存在重名字段。'; }
  });
  button.addEventListener('click',async ()=>{
    if (busy) return;
    const record = entryFor(asset.value), imageFile = image.files[0], evidenceFile = evidence.files[0];
    const issued = generation, current = () => generation === issued && consent.checked
      && image.files[0] === imageFile && evidence.files[0] === evidenceFile;
    if (!record || !consent.checked || !available()
        || !sized(imageFile,2*1024*1024) || imageFile.name !== record.png
        || !sized(evidenceFile,1024*1024) || evidenceFile.name !== record.evidence) {
      status.textContent = '请选择登记表指定的有界原文件，并确认登记用途。';
      return;
    }
    const start = chapter.value, ordinal = Number(start), after = placement.value === 'paragraph';
    const credit = caption.value + ' | ' + record.credit;
    if (!/^(?:0|[1-9][0-9]{0,9})$/.test(start) || !Number.isSafeInteger(ordinal) || ordinal > 2147483647
        || !['paragraph','chapter'].includes(placement.value) || !line(location.value,after?16384:512)
        || !line(alt.value,512) || !line(caption.value,512) || !line(credit,512)) {
      status.textContent = '请输入确切章序号、位置、替代文字和图注；图注加原署名不得超过 512 字符。';
      return;
    }
    const declaration = {chapter_index:ordinal,
      ...(after ? {after_paragraph:location.value} : {placement:'chapter_opener',chapter_title:location.value}),
      png:record.png,sha256:record.png_sha256,alt:alt.value,caption:credit};
    const serialized = JSON.stringify(declaration,null,2)+'\n';
    if (new TextEncoder().encode(serialized).length > 16*1024) {
      status.textContent = '导出的清单超过 16 KiB。请选择较短的确切段落。';
      return;
    }
    busy = button.disabled = true;
    status.textContent = '正在本地核对原图和证据字节…';
    try {
      const imageBytes = await bytes(imageFile);
      if (!current()) return;
      if (!fileIsPng(imageBytes) || await hash(imageBytes) !== record.png_sha256) throw new Error('PNG mismatch');
      if (!current()) return;
      if (await hash(await bytes(evidenceFile)) !== record.evidence_sha256) throw new Error('evidence mismatch');
      if (!current()) return;
      const link = document.createElement('a');
      const url = URL.createObjectURL(new Blob([serialized],{type:'application/json'}));
      link.href = url;
      link.download = 'registered-figure.json';
      link.click();
      setTimeout(()=>URL.revokeObjectURL(url),0);
      status.textContent = '已下载普通插图清单。把清单与同一张 PNG 选到下方，并运行现有预检；登记和证据留在本机。';
    } catch { if (current()) status.textContent = '文件字节、PNG 尺寸或登记摘要不符，未生成清单。'; }
    finally { busy = button.disabled = false; }
  });
})();
