// Packs dist/chromium into a CRX3 signed with the extension's key, for the
// package to install in Chrome and Chromium.
// Usage: OMAPASSWD_CRX_KEY=<key.pem> node scripts/pack-crx.mjs <dir> <out.crx>
//
// CRX3 (see Chromium's components/crx_file/crx3.proto): "Cr24", version 3,
// the size of a CrxFileHeader protobuf, the header, then a zip of the files.
// The header carries the public key, an RSA-SHA256 signature and the signed
// data, whose crx_id is the first 16 bytes of the SHA-256 of the public key.
// The signature covers "CRX3 SignedData\0", the size of the signed data, the
// signed data and the zip.
import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

function varint(n) {
  const out = [];
  while (n > 0x7f) {
    out.push((n & 0x7f) | 0x80);
    n = Math.floor(n / 128);
  }
  out.push(n);
  return Buffer.from(out);
}

// A length-delimited protobuf field.
function field(number, bytes) {
  return Buffer.concat([varint(number * 8 + 2), varint(bytes.length), bytes]);
}

function filesUnder(dir) {
  const out = [];
  const walk = (d) => {
    for (const name of readdirSync(d).sort()) {
      const path = join(d, name);
      if (statSync(path).isDirectory()) walk(path);
      else out.push(path);
    }
  };
  walk(dir);
  return out;
}

// A plain zip (deflate, no extras), with a fixed date so the same files give
// the same bytes.
export function zip(dir) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const path of filesUnder(dir)) {
    const name = Buffer.from(relative(dir, path).split(sep).join("/"));
    const data = readFileSync(path);
    const packed = deflateRawSync(data, { level: 9 });
    const crc = crc32(data);
    const common = Buffer.alloc(26);
    common.writeUInt16LE(20, 0); // version needed
    common.writeUInt16LE(0, 2); // flags
    common.writeUInt16LE(8, 4); // deflate
    common.writeUInt16LE(0, 6); // time 00:00
    common.writeUInt16LE(0x21, 8); // date 1980-01-01
    common.writeUInt32LE(crc, 10);
    common.writeUInt32LE(packed.length, 14);
    common.writeUInt32LE(data.length, 18);
    common.writeUInt16LE(name.length, 22);
    common.writeUInt16LE(0, 24); // extra
    const local = Buffer.concat([Buffer.from([0x50, 0x4b, 0x03, 0x04]), common, name, packed]);
    const tail = Buffer.alloc(16);
    tail.writeUInt16LE(0, 0); // comment
    tail.writeUInt16LE(0, 2); // disk
    tail.writeUInt16LE(0, 4); // internal attributes
    tail.writeUInt32LE(0, 6); // external attributes
    tail.writeUInt32LE(offset, 10);
    const versionMade = Buffer.alloc(2);
    versionMade.writeUInt16LE(20, 0);
    centrals.push(Buffer.concat([Buffer.from([0x50, 0x4b, 0x01, 0x02]), versionMade, common, tail.subarray(0, 14), name]));
    locals.push(local);
    offset += local.length;
  }
  const central = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(centrals.length, 8);
  end.writeUInt16LE(centrals.length, 10);
  end.writeUInt32LE(central.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, central, end]);
}

/** The public key (DER, base64) of a private key in PEM. */
export function publicKeyOf(pem) {
  return createPublicKey(createPrivateKey(pem)).export({ type: "spki", format: "der" }).toString("base64");
}

/**
 * Packs `dir` signed with `pem`. `expectedKey` is the public key the
 * extension's manifest fixes (CHROMIUM_KEY): a different key would give the
 * .crx another id, which the native messaging manifest refuses.
 */
export function packCrx(dir, pem, expectedKey) {
  const publicKey = publicKeyOf(pem);
  if (publicKey !== expectedKey)
    throw new Error(
      "the private key does not match CHROMIUM_KEY in src/manifest.ts: the .crx would get another extension id",
    );
  const publicDer = Buffer.from(publicKey, "base64");
  const crxId = createHash("sha256").update(publicDer).digest().subarray(0, 16);
  const signedData = field(1, crxId);
  const archive = zip(dir);
  const size = Buffer.alloc(4);
  size.writeUInt32LE(signedData.length, 0);
  const signature = sign(
    "sha256",
    Buffer.concat([Buffer.from("CRX3 SignedData\x00"), size, signedData, archive]),
    createPrivateKey(pem),
  );
  const proof = Buffer.concat([field(1, publicDer), field(2, signature)]);
  const header = Buffer.concat([field(2, proof), field(10000, signedData)]);
  const prefix = Buffer.alloc(12);
  prefix.write("Cr24", 0, "ascii");
  prefix.writeUInt32LE(3, 4);
  prefix.writeUInt32LE(header.length, 8);
  return Buffer.concat([prefix, header, archive]);
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const [dir, out] = process.argv.slice(2);
  const keyPath = process.env.OMAPASSWD_CRX_KEY;
  if (!dir || !out || !keyPath) {
    console.error("usage: OMAPASSWD_CRX_KEY=<key.pem> node scripts/pack-crx.mjs <dir> <out.crx>");
    process.exit(1);
  }
  const { CHROMIUM_KEY, CHROMIUM_ID } = await import("./manifest-loader.mjs");
  try {
    writeFileSync(out, packCrx(dir, readFileSync(keyPath, "utf8"), CHROMIUM_KEY));
  } catch (e) {
    console.error(`pack-crx: ${e.message}`);
    process.exit(1);
  }
  console.log(`wrote ${out} (${CHROMIUM_ID})`);
}
