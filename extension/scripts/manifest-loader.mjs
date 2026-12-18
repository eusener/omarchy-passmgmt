// Lets the plain-JS build script reuse src/manifest.ts by bundling it on the fly.
import { build } from "esbuild";
import { fileURLToPath } from "node:url";

const result = await build({
  // Relative to this file, so the scripts also run from outside extension/.
  entryPoints: [fileURLToPath(new URL("../src/manifest.ts", import.meta.url))],
  bundle: true,
  format: "esm",
  write: false,
  platform: "node",
});
const url = "data:text/javascript;base64," + Buffer.from(result.outputFiles[0].text).toString("base64");
export const { manifest, updatesJson, xpiName, CHROMIUM_KEY, CHROMIUM_ID } = await import(url);
