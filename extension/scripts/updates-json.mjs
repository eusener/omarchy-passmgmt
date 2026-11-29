// Writes the updates.json that Firefox reads through update_url, for the
// version in package.json. Usage: node scripts/updates-json.mjs <out-file>
import { readFile, writeFile } from "node:fs/promises";

const out = process.argv[2];
if (!out) {
  console.error("usage: node scripts/updates-json.mjs <out-file>");
  process.exit(1);
}
const pkg = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8"));
const { updatesJson } = await import("./manifest-loader.mjs");
await writeFile(out, JSON.stringify(updatesJson(pkg.version), null, 2) + "\n");
console.log(`wrote ${out} for ${pkg.version}`);
