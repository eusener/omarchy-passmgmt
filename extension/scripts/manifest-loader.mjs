// Lets the plain-JS build script reuse src/manifest.ts by bundling it on the fly.
import { build } from "esbuild";

const result = await build({
  entryPoints: ["src/manifest.ts"],
  bundle: true,
  format: "esm",
  write: false,
  platform: "node",
});
const url = "data:text/javascript;base64," + Buffer.from(result.outputFiles[0].text).toString("base64");
export const { manifest } = await import(url);
