// Bundles the extension once per browser into dist/<target>.
import { build } from "esbuild";
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";

const pkg = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8"));
const { manifest } = await import("./manifest-loader.mjs");

for (const target of ["chromium", "firefox"]) {
  const out = `dist/${target}`;
  await rm(out, { recursive: true, force: true });
  await mkdir(out, { recursive: true });
  await build({
    entryPoints: { background: "src/background.ts" },
    bundle: true,
    format: "esm",
    target: "es2022",
    outdir: out,
    logLevel: "warning",
  });
  await writeFile(`${out}/manifest.json`, JSON.stringify(manifest(target, pkg.version), null, 2) + "\n");
  console.log(`built ${out}`);
}
