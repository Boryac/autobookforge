import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, mkdir, readFile, rmdir, unlink, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { verifyRegistry } from "./verify.mjs";

const staging = await mkdtemp(path.join(os.tmpdir(), "abf-font-fixture-"));
try {
  const catalog = JSON.parse(await readFile(new URL("./catalog.json", import.meta.url), "utf8"));
  assert.equal(catalog.fonts.length, 35);
  assert.equal(new Set(catalog.fonts.map(x=>x.id)).size, 35);
  assert.equal(catalog.fonts.filter(x => x.plan === "builtin").length, 8);
  const bytes = Buffer.from("00010000000000000000000000112233","hex");
  const license = Buffer.from("Synthetic test bytes only, not a real license or font");
  const hash = b => createHash("sha256").update(b).digest("hex");
  const id = "noto-serif-cjk-sc";
  await mkdir(path.join(staging, "fixture"));
  await writeFile(path.join(staging, "fixture", "font.ttf"), bytes);
  await writeFile(path.join(staging, "fixture", "LICENSE"), license);
  const base = { schema: 1, fonts: [{
    id, source: "https://publisher.example/releases/font", revision: "v1.2.3",
    license: { identifier: "OFL-1.1", path: "fixture/LICENSE", sha256: hash(license) },
    files: [{ path: "fixture/font.ttf", sha256: hash(bytes) }],
  }] };
  const run = changes => verifyRegistry({ root: staging, manifest: base, ...changes });
  const verified = await run({});
  assert(verified.pass);
  assert.equal(verified.summary.verified, 1);
  assert.equal(verified.summary.notStaged, 34);
  assert.deepEqual(await run({}), verified);
  assert.equal(await run({ requirement: "builtin" }).then(r=>r.pass), false);
  assert.equal(await run({ requirement: "all" }).then(r=>r.pass), false);

  const rejected = async (mutate, pick, reason) => {
    const manifest = structuredClone(base);
    mutate(manifest.fonts[0]);
    const result = await run({ manifest });
    assert(!result.pass);
    const entry = result.families.find(a => a.id === id);
    assert.equal(pick(entry), reason);
  };
  await rejected(a=>a.files[0].sha256="0".repeat(64),a=>a.files[0].reason,"checksum_mismatch");
  await rejected(a=>a.files[0].path="../private/font.ttf",a=>a.files[0].reason,"invalid_relative_path_or_sha256");
  await rejected(a=>a.files[0].path="C:\\Users\\personal.ttf",a=>a.files[0].reason,"invalid_relative_path_or_sha256");
  await rejected(a=>a.license.path="fixture/not-present",a=>a.license.reason,"file_missing");
  await rejected(a=>a.revision="main",a=>a.state,"invalid_manifest");
  await rejected(a=>a.source="https://name:secret@publisher.example/file",a=>a.state,"invalid_manifest");
  await rejected(a=>a.files[0].path="fixture/LICENSE.ttf",a=>a.files[0].reason,"file_missing");
  await writeFile(path.join(staging,"fixture","font.ttf"), Buffer.from("this is not a font binary"));
  await rejected(a=>a.files[0].sha256=hash(Buffer.from("this is not a font binary")),a=>a.files[0].reason,"unexpected_font_header");
  await assert.rejects(()=>run({manifest:{schema:1,fonts:[...base.fonts,...base.fonts]}}), /duplicate/);
  const missing=await verifyRegistry({root:path.join(staging,"does-not-exist"),manifest:base});
  assert.equal(missing.stagingRootExists,false);
  assert.equal(missing.families[0].files[0].reason,"staging_root_missing");
  console.log("PASS: 35-family catalog, deterministic byte evidence, absence, invalid font, bad hashes and unsafe paths");
} finally {
  await unlink(path.join(staging, "fixture", "font.ttf")).catch(() => {});
  await unlink(path.join(staging, "fixture", "LICENSE")).catch(() => {});
  await rmdir(path.join(staging, "fixture")).catch(() => {});
  await rmdir(staging);
}
