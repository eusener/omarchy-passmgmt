import { createHash, createPublicKey, generateKeyPairSync, verify } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { inflateRawSync } from "node:zlib";
import { afterAll, describe, expect, it } from "vitest";
import { CHROMIUM_ID, CHROMIUM_KEY, chromiumIdFromKey } from "../src/manifest";
// @ts-expect-error plain JS module without types
import { packCrx, publicKeyOf } from "../scripts/pack-crx.mjs";

// Reads a protobuf message made only of length-delimited fields.
function fields(buf: Buffer): Map<number, Buffer[]> {
  const out = new Map<number, Buffer[]>();
  let i = 0;
  const varint = () => {
    let n = 0;
    let shift = 0;
    for (;;) {
      const b = buf[i++];
      n += (b & 0x7f) * 2 ** shift;
      shift += 7;
      if (!(b & 0x80)) return n;
    }
  };
  while (i < buf.length) {
    const tag = varint();
    expect(tag & 7).toBe(2);
    const len = varint();
    const number = Math.floor(tag / 8);
    out.set(number, [...(out.get(number) ?? []), buf.subarray(i, i + len)]);
    i += len;
  }
  return out;
}

// The files of a zip, through its central directory.
function unzip(buf: Buffer): Record<string, string> {
  const end = buf.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  const count = buf.readUInt16LE(end + 10);
  let p = buf.readUInt32LE(end + 16);
  const files: Record<string, string> = {};
  for (let n = 0; n < count; n++) {
    expect(buf.readUInt32LE(p)).toBe(0x02014b50);
    const size = buf.readUInt32LE(p + 20);
    const nameLen = buf.readUInt16LE(p + 28);
    const local = buf.readUInt32LE(p + 42);
    const name = buf.subarray(p + 46, p + 46 + nameLen).toString();
    const dataStart = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    files[name] = inflateRawSync(buf.subarray(dataStart, dataStart + size)).toString();
    p += 46 + nameLen;
  }
  return files;
}

// What Chromium checks when it opens a .crx: format, id and signature.
function readCrx(crx: Buffer) {
  expect(crx.subarray(0, 4).toString()).toBe("Cr24");
  expect(crx.readUInt32LE(4)).toBe(3);
  const headerSize = crx.readUInt32LE(8);
  const header = fields(crx.subarray(12, 12 + headerSize));
  const archive = crx.subarray(12 + headerSize);
  const proof = fields(header.get(2)![0]);
  const publicKey = proof.get(1)![0];
  const signature = proof.get(2)![0];
  const signedData = header.get(10000)![0];
  const crxId = fields(signedData).get(1)![0];
  const size = Buffer.alloc(4);
  size.writeUInt32LE(signedData.length, 0);
  const signed = Buffer.concat([Buffer.from("CRX3 SignedData\x00"), size, signedData, archive]);
  const valid = verify("sha256", signed, createPublicKey({ key: publicKey, format: "der", type: "spki" }), signature);
  return { publicKey: publicKey.toString("base64"), crxId, valid, files: unzip(archive) };
}

const dirs: string[] = [];
function extensionDir(): string {
  const dir = mkdtempSync(join(tmpdir(), "omapasswd-crx-"));
  dirs.push(dir);
  writeFileSync(join(dir, "manifest.json"), JSON.stringify({ manifest_version: 3, name: "Omapasswd", version: "1.2.3" }));
  mkdirSync(join(dir, "icons"));
  writeFileSync(join(dir, "icons", "a.txt"), "ícone");
  return dir;
}
afterAll(() => {
  for (const d of dirs) rmSync(d, { recursive: true, force: true });
});

function testKey(): string {
  return generateKeyPairSync("rsa", { modulusLength: 2048 }).privateKey.export({ type: "pkcs8", format: "pem" }).toString();
}

describe("pack-crx", () => {
  it("writes a CRX3 whose id and signature Chromium accepts", async () => {
    const pem = testKey();
    const key = publicKeyOf(pem);
    const crx = readCrx(packCrx(extensionDir(), pem, key));
    expect(crx.publicKey).toBe(key);
    expect(crx.valid).toBe(true);
    expect(crx.crxId).toEqual(createHash("sha256").update(Buffer.from(key, "base64")).digest().subarray(0, 16));
    expect(crx.files["manifest.json"]).toContain('"version":"1.2.3"');
    expect(crx.files["icons/a.txt"]).toBe("ícone");
    // The id in the header is the extension id Chromium shows (hex a–p).
    const id = [...crx.crxId.toString("hex")].map((c) => String.fromCharCode(97 + parseInt(c, 16))).join("");
    expect(id).toBe(await chromiumIdFromKey(key));
  });

  it("refuses a key other than the manifest's", () => {
    expect(() => packCrx(extensionDir(), testKey(), CHROMIUM_KEY)).toThrow(/does not match CHROMIUM_KEY/);
  });

  // The real key lives outside the repository (and in the CI secret).
  const realKey = process.env.OMAPASSWD_CRX_KEY ?? join(homedir(), ".config/omapasswd-release/chromium-extension.pem");
  it.skipIf(!existsSync(realKey))("signs with the real key to the extension's id", async () => {
    const crx = readCrx(packCrx(extensionDir(), readFileSync(realKey, "utf8"), CHROMIUM_KEY));
    expect(crx.valid).toBe(true);
    const id = [...crx.crxId.toString("hex")].map((c) => String.fromCharCode(97 + parseInt(c, 16))).join("");
    expect(id).toBe(CHROMIUM_ID);
  });
});
