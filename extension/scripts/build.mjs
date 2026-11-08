// Bundles the extension once per browser into dist/<target>.
import { build } from "esbuild";
import { cp, mkdir, readFile, rm, writeFile } from "node:fs/promises";

const pkg = JSON.parse(await readFile(new URL("../package.json", import.meta.url), "utf8"));
const { manifest } = await import("./manifest-loader.mjs");

for (const target of ["chromium", "firefox"]) {
  const out = `dist/${target}`;
  await rm(out, { recursive: true, force: true });
  await mkdir(out, { recursive: true });
  // The background is a module; content scripts and pages are classic scripts.
  await build({
    entryPoints: { background: "src/background.ts" },
    bundle: true,
    format: "esm",
    target: "es2022",
    outdir: out,
    logLevel: "warning",
  });
  await build({
    entryPoints: {
      content: "src/content/content.ts",
      menu: "src/ui/menu.ts",
      save: "src/ui/save.ts",
      confirm: "src/ui/confirm.ts",
      popup: "src/ui/popup.ts",
      passkey: "src/ui/passkey.ts",
      webauthn: "src/webauthn/shim.ts",
    },
    bundle: true,
    format: "iife",
    target: "es2022",
    outdir: out,
    logLevel: "warning",
  });
  await cp("static", out, { recursive: true });
  await cp("_locales", `${out}/_locales`, { recursive: true });
  await writeFile(`${out}/manifest.json`, JSON.stringify(manifest(target, pkg.version), null, 2) + "\n");
  console.log(`built ${out}`);
}
