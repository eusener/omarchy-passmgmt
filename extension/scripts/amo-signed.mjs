// Downloads from AMO the signed .xpi of the version in <dist-dir>/manifest.json,
// when that version was already submitted (AMO refuses a second upload of the
// same version, so a release rerun has to reuse the first signature).
// Usage: node scripts/amo-signed.mjs <dist-dir> <out.xpi>
// Env: AMO_JWT_ISSUER, AMO_JWT_SECRET.
// Exit: 0 downloaded, 2 the version is not on AMO yet, 1 any other failure.
import { createHash, createHmac, randomUUID } from "node:crypto";
import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

const [dist, out] = process.argv.slice(2);
if (!dist || !out) {
  console.error("usage: node scripts/amo-signed.mjs <dist-dir> <out.xpi>");
  process.exit(1);
}
const { AMO_JWT_ISSUER: issuer, AMO_JWT_SECRET: secret } = process.env;
if (!issuer || !secret) {
  console.error("AMO_JWT_ISSUER and AMO_JWT_SECRET are required");
  process.exit(1);
}

const manifest = JSON.parse(await readFile(join(dist, "manifest.json"), "utf8"));
const id = manifest.browser_specific_settings?.gecko?.id;
const { version } = manifest;
if (!id) {
  console.error(`no browser_specific_settings.gecko.id in ${dist}/manifest.json`);
  process.exit(1);
}

// AMO's API authenticates each request with a short-lived HS256 JWT.
function auth() {
  const b64 = (s) => Buffer.from(s).toString("base64url");
  const now = Math.floor(Date.now() / 1000);
  const head = b64(JSON.stringify({ alg: "HS256", typ: "JWT" }));
  const body = b64(JSON.stringify({ iss: issuer, jti: randomUUID(), iat: now, exp: now + 60 }));
  const sig = createHmac("sha256", secret).update(`${head}.${body}`).digest("base64url");
  return { Authorization: `JWT ${head}.${body}.${sig}` };
}

const api = `https://addons.mozilla.org/api/v5/addons/addon/${encodeURIComponent(id)}/versions/${encodeURIComponent(version)}/`;
const res = await fetch(api, { headers: auth() });
if (res.status === 404) {
  console.log(`${id} ${version} is not on AMO yet`);
  process.exit(2);
}
if (!res.ok) {
  console.error(`AMO answered ${res.status} for ${id} ${version}: ${await res.text()}`);
  process.exit(1);
}
const { file } = await res.json();
if (file?.status !== "public") {
  console.error(`${id} ${version} is on AMO but not signed yet (file status: ${file?.status})`);
  process.exit(1);
}

const dl = await fetch(file.url, { headers: auth() });
if (!dl.ok) {
  console.error(`download of ${file.url} failed: ${dl.status}`);
  process.exit(1);
}
const data = Buffer.from(await dl.arrayBuffer());
const [algo, want] = file.hash.split(":");
const got = createHash(algo).update(data).digest("hex");
if (got !== want) {
  console.error(`hash mismatch for ${file.url}: expected ${want}, got ${got}`);
  process.exit(1);
}
await writeFile(out, data);
console.log(`downloaded the signed ${id} ${version} from AMO to ${out}`);
