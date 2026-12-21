import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { lstat, open, readFile, realpath } from "node:fs/promises";
import path from "node:path";
import { pathToFileURL } from "node:url";

const CATALOG = new URL("./catalog.json", import.meta.url);
const EMPTY = new URL("./local-manifest.example.json", import.meta.url);
const SHA = /^[a-f0-9]{64}$/i;
const MAX_BYTES = { font: 512 * 1024 * 1024, license: 2 * 1024 * 1024 };
const FONT_TYPES = new Map([
  [".ttf", ["00010000", "74727565"]],
  [".otf", ["4f54544f", "00010000"]],
  [".ttc", ["74746366"]],
  [".otc", ["74746366"]],
  [".woff", ["774f4646"]],
  [".woff2", ["774f4632"]],
]);

function checkRootPath(root, candidate) {
  const rel = path.relative(root, candidate);
  return rel !== ".." && !rel.startsWith(".." + path.sep) && !path.isAbsolute(rel) && rel !== "";
}

function cleanParts(p) {
  if (typeof p !== "string" || p.length > 360 || /[\\:\x00-\x1f\"<>|?*]/.test(p)) return null;
  const parts = p.split("/");
  return parts.every(s => s && s !== "." && s !== ".." && !/[. ]$/.test(s) &&
    !/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(s)) ? parts : null;
}

function https(url) {
  if (typeof url !== "string" || !url.startsWith("https://")) return false;
  try {
    const u = new URL(url);
    return !!u.hostname && !u.username && !u.password && !u.hash;
  } catch { return false; }
}

function pinned(revision) {
  return typeof revision === "string" && /^[a-z\d][a-z\d._-]{1,127}$/i.test(revision) &&
    !/^(?:head|latest|main|master|stable|nightly|develop)$/i.test(revision);
}

async function fileEvidence(root, descriptor, kind) {
  const rel = descriptor?.path;
  const parts = cleanParts(rel);
  const requested = typeof rel === "string" && !!parts ? rel : null;
  const report = { path: requested, state: "invalid" };
  if (!parts || typeof descriptor.sha256 !== "string" || !SHA.test(descriptor.sha256)) {
    return { ...report, reason: "invalid_relative_path_or_sha256" };
  }
  const ext = path.extname(rel).toLowerCase();
  if (kind === "font" && !FONT_TYPES.has(ext)) return { ...report, reason: "unsupported_font_extension" };
  if (!root) return { ...report, state: "missing", reason: "staging_root_missing" };
  let full = root;
  try {
    for (const part of parts) {
      full = path.join(full, part);
      const stat = await lstat(full);
      if (stat.isSymbolicLink()) return { ...report, reason: "links_not_allowed" };
    }
    if (!checkRootPath(root, await realpath(full))) return { ...report, reason: "outside_staging_root" };
    const stat = await lstat(full);
    if (!stat.isFile() || stat.size < (kind === "font" ? 12 : 1) || stat.size > MAX_BYTES[kind]) {
      return { ...report, reason: "file_type_or_size_invalid" };
    }

    if (kind === "font") {
      const handle = await open(full, "r");
      let header;
      try {
        header = Buffer.alloc(4);
        const { bytesRead } = await handle.read(header, 0, 4, 0);
        if (bytesRead !== 4 || !FONT_TYPES.get(ext).includes(header.toString("hex"))) {
          return { ...report, sizeBytes: stat.size, reason: "unexpected_font_header" };
        }
      } finally { await handle.close(); }
    }

    const hasher = createHash("sha256");
    let count = 0;
    for await (const chunk of createReadStream(full)) {
      count += chunk.length;
      if (count > MAX_BYTES[kind]) return { ...report, reason: "file_changed_during_check" };
      hasher.update(chunk);
    }
    const after = await lstat(full);
    if (count !== stat.size || after.size !== stat.size || after.mtimeMs !== stat.mtimeMs) {
      return { ...report, reason: "file_changed_during_check" };
    }
    const sha256 = hasher.digest("hex");
    const result = { ...report, sizeBytes: count, sha256 };
    if (sha256 !== descriptor.sha256.toLowerCase()) return { ...result, reason: "checksum_mismatch" };
    return { ...result, state: "verified_bytes" };
  } catch (error) {
    return error.code === "ENOENT" || error.code === "ENOTDIR"
      ? { ...report, state: "missing", reason: "file_missing" }
      : { ...report, reason: "file_unreadable" };
  }
}

function manifestMap(manifest, known) {
  if (manifest?.schema !== 1 || !Array.isArray(manifest.fonts) || manifest.fonts.length > known.size) {
    throw Error("manifest schema must be 1 with an array of known font families");
  }
  const map = new Map();
  for (const r of manifest.fonts) {
    if (!known.has(r?.id) || map.has(r.id)) throw Error("manifest contains unknown or duplicate font family id");
    map.set(r.id, r);
  }
  return map;
}

export async function verifyRegistry({ root, manifest, requirement = "staged" }) {
  if (!["staged", "builtin", "all"].includes(requirement)) throw Error("require staged, builtin, or all");
  const catalog = JSON.parse(await readFile(CATALOG, "utf8")).fonts;
  const records = manifestMap(manifest, new Set(catalog.map(x => x.id)));
  let directory;
  try {
    const stat = await lstat(root);
    if (!stat.isDirectory() || stat.isSymbolicLink()) throw Error("staging root must be a real directory");
    directory = await realpath(root);
  } catch (error) {
    if (error.code !== "ENOENT") throw error;
  }
  const families = [];
  for (const plan of catalog) {
    const record = records.get(plan.id);
    const common = { id: plan.id, family: plan.family, plannedMode: plan.plan, sourceHint: plan.sourceHint };
    if (!record) { families.push({ ...common, state: "not_staged" }); continue; }

    const ids = new Set();
    const filesValid = Array.isArray(record.files) && record.files.length > 0 && record.files.length <= 32 &&
      record.files.every(f => {
        if (typeof f?.path !== "string") return false;
        const key = f.path.toLowerCase();
        if (ids.has(key)) return false;
        ids.add(key);
        return true;
      });
    if (!https(record.source) || !pinned(record.revision) || !/^[A-Za-z0-9][A-Za-z0-9.+-]{1,79}$/.test(record.license?.identifier ?? "") ||
      !filesValid || (typeof record.license?.path === "string" && ids.has(record.license.path.toLowerCase()))) {
      families.push({ ...common, state: "invalid_manifest", reason: "missing_or_invalid_provenance_license_or_files" });
      continue;
    }
    const files = [];
    for (const file of [...record.files].sort((a,b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0)) {
      files.push(await fileEvidence(directory, file, "font"));
    }
    const license = { identifier: record.license.identifier, ...(await fileEvidence(directory, record.license, "license")) };
    const state = [license, ...files].every(part => part.state === "verified_bytes")
      ? "verified_local_bytes" : "invalid_staging";
    families.push({ ...common, state, source: record.source, revision: record.revision, files, license });
  }
  const expected = families.filter(f => requirement === "all" || (requirement === "builtin" && f.plannedMode === "builtin")
    || records.has(f.id));
  return {
    schema: 1, requirement, pass: expected.every(f => f.state === "verified_local_bytes"),
    stagingRootExists: !!directory,
    scope: "bytes and declared license evidence only; no licensing/embedding or upstream authenticity certification",
    summary: {
      planned: families.length, builtinPlanned: families.filter(f => f.plannedMode === "builtin").length,
      stagedClaims: records.size, verified: families.filter(f => f.state === "verified_local_bytes").length,
      notStaged: families.filter(f => f.state === "not_staged").length, required: expected.length,
    },
    families,
  };
}

async function main(args) {
  let manifestPath = EMPTY;
  let root = "assets/fonts";
  let requirement = "staged";
  for (let i=0;i<args.length;i++) {
    const name=args[i];
    if (name === "--help") {
      console.log("node tools/font-registry/verify.mjs [--root DIR] [--manifest FILE] [--require staged|builtin|all]");
      return;
    }
    if (!["--root","--manifest","--require"].includes(name) || !args[i+1] || args[i+1].startsWith("--")) {
      throw Error("unknown or incomplete flag (use --help)");
    }
    const v=args[++i];
    if(name==="--root") root=v; else if(name==="--manifest") manifestPath=v; else requirement=v;
  }
  const manifest = JSON.parse(await readFile(manifestPath,"utf8"));
  const report = await verifyRegistry({ root, manifest, requirement });
  console.log(JSON.stringify(report,null,2));
  if (!report.pass) process.exitCode=2;
}
if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try { await main(process.argv.slice(2)); }
  catch (error) { console.error(error.message); process.exitCode=1; }
}
