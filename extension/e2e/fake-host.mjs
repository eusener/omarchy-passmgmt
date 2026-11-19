// Stand-in for `omapasswd native-host` in the Playwright tests: the same
// message format, answers from a state file, and every call logged so the
// tests can check what the extension asked for.
import { createHash, createPrivateKey, generateKeyPairSync, randomBytes, sign } from "node:crypto";
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const dir = process.env.OMAPASSWD_FAKE_DIR;
const statePath = join(dir, "state.json");
const load = () => JSON.parse(readFileSync(statePath, "utf8"));
const save = (s) => writeFileSync(statePath, JSON.stringify(s));

function host(url) {
  try {
    return new URL(url).hostname;
  } catch {
    return "";
  }
}

function matches(item, url, kind) {
  if (kind === "passkey") return false;
  if (kind === "card") return item.type === "card" && url.startsWith("https:");
  if (kind === "identity") return item.type === "identity" && url.startsWith("https:");
  if (item.type !== "login") return false;
  if (kind === "totp" && !item.totp) return false;
  const h = host(url);
  return h === item.site || h.endsWith(`.${item.site}`);
}

// Minimal CBOR for the attestation object.
function head(major, n) {
  if (n < 24) return Buffer.from([(major << 5) | n]);
  if (n < 256) return Buffer.from([(major << 5) | 24, n]);
  const b = Buffer.alloc(3);
  b[0] = (major << 5) | 25;
  b.writeUInt16BE(n, 1);
  return b;
}
const cbor = {
  int: (v) => (v >= 0 ? head(0, v) : head(1, -1 - v)),
  bytes: (b) => Buffer.concat([head(2, b.length), b]),
  text: (t) => Buffer.concat([head(3, Buffer.byteLength(t)), Buffer.from(t)]),
  map: (n) => head(5, n),
};
const b64u = (b) => Buffer.from(b).toString("base64url");

function passkeyCreate(s, p) {
  if (s.uvExpired && p.uv_required) throw { code: -32013, message: "o site exige verificação" };
  if ((s.passkeys ?? []).some((k) => k.rp_id === p.rp_id && (p.exclude ?? []).includes(k.credential_id))) {
    throw { code: -32014, message: "esta conta já tem uma passkey neste site" };
  }
  const { privateKey, publicKey } = generateKeyPairSync("ec", { namedCurve: "P-256" });
  const jwk = publicKey.export({ format: "jwk" });
  const id = randomBytes(32);
  const cose = Buffer.concat([
    cbor.map(5), cbor.int(1), cbor.int(2), cbor.int(3), cbor.int(-7), cbor.int(-1), cbor.int(1),
    cbor.int(-2), cbor.bytes(Buffer.from(jwk.x, "base64url")), cbor.int(-3), cbor.bytes(Buffer.from(jwk.y, "base64url")),
  ]);
  const authData = Buffer.concat([
    createHash("sha256").update(p.rp_id).digest(), Buffer.from([0x5d]), Buffer.alloc(4), Buffer.alloc(16),
    Buffer.from([0, 32]), id, cose,
  ]);
  const att = Buffer.concat([cbor.map(3), cbor.text("fmt"), cbor.text("none"), cbor.text("attStmt"), cbor.map(0), cbor.text("authData"), cbor.bytes(authData)]);
  s.passkeys = [...(s.passkeys ?? []), { id: `pk${(s.passkeys ?? []).length + 1}`, rp_id: p.rp_id, user_name: p.user.name,
    user_handle: p.user.id, credential_id: b64u(id), key: privateKey.export({ format: "pem", type: "pkcs8" }) }];
  save(s);
  return { vault_id: "v1", id: "pk", credential_id: b64u(id), auth_data: b64u(authData), attestation_object: b64u(att),
           public_key: b64u(publicKey.export({ format: "der", type: "spki" })), algorithm: -7, user_verified: true };
}

function passkeyGet(s, p) {
  if (s.uvExpired && p.uv_required) throw { code: -32013, message: "o site exige verificação" };
  const k = (s.passkeys ?? []).find((x) => x.id === p.item_id && x.rp_id === p.rp_id);
  if (!k) throw { code: -32006, message: "passkey não encontrada" };
  const authData = Buffer.concat([createHash("sha256").update(p.rp_id).digest(), Buffer.from([0x1d]), Buffer.alloc(4)]);
  const sig = sign("sha256", Buffer.concat([authData, Buffer.from(p.client_data_hash, "base64url")]), createPrivateKey(k.key));
  return { credential_id: k.credential_id, auth_data: b64u(authData), signature: b64u(sig), user_handle: k.user_handle, user_verified: true };
}

function answer(method, p) {
  const s = load();
  const locked = () => {
    if (s.locked) throw { code: -32002, message: "cofre travado" };
  };
  switch (method) {
    case "status":
      return { locked: s.locked };
    case "unlock.prompt":
      s.locked = false;
      save(s);
      return { locked: false };
    case "lock":
      s.locked = true;
      save(s);
      return null;
    case "suggest":
      locked();
      if (p.kind === "passkey") {
        const h = host(p.url);
        return (s.passkeys ?? [])
          .filter((k) => h === k.rp_id || h.endsWith(`.${k.rp_id}`))
          .map((k) => ({ id: k.id, vault_id: "v1", title: k.title ?? `${k.rp_id} (${k.user_name})`, username: k.user_name,
                         passkey: true, vault: { name: "Pessoal", shared: false }, insecure: false, frame_domain: null }));
      }
      return s.items
        .filter((i) => matches(i, p.url, p.kind ?? "login"))
        .map((i) => ({ id: i.id, vault_id: "v1", title: i.title, username: i.username, last4: i.last4, brand: i.brand,
                       vault: { name: "Pessoal", shared: false }, insecure: false, frame_domain: null }));
    case "fill": {
      locked();
      const i = s.items.find((x) => x.id === p.item_id);
      if (!i || !matches(i, p.url, p.kind ?? "login")) throw { code: -32004, message: "este item não é deste site" };
      if (p.kind === "totp") return { values: { code: "123456", remaining: 20 } };
      return { values: i.values };
    }
    case "generate":
      return "Gerada-Forte-123!xyzAB";
    case "check_login": {
      locked();
      const logins = s.items.filter((i) => matches(i, p.url, "login"));
      if (logins.some((i) => i.values.password === p.password)) return { status: "same" };
      const same = logins.find((i) => i.username === p.username || !p.username);
      if (same) return { status: "changed", vault_id: "v1", item_id: same.id, title: same.title, username: same.username, writable: true };
      return { status: "new" };
    }
    case "save_targets":
      return [{ vault_id: "v1", name: "Pessoal", shared: false }, { vault_id: "v2", name: "Família", shared: true }];
    case "passkey.create":
      locked();
      return passkeyCreate(s, p);
    case "passkey.list":
      locked();
      return (s.passkeys ?? []).filter((k) => k.rp_id === p.rp_id && (!(p.allow ?? []).length || p.allow.includes(k.credential_id)))
        .map((k) => ({ vault_id: "v1", id: k.id, title: k.rp_id, user_name: k.user_name, user_display_name: "", credential_id: k.credential_id,
                       vault: { name: "Pessoal", shared: false } }));
    case "passkey.get":
      locked();
      return passkeyGet(s, p);
    case "reverify":
      s.uvExpired = false;
      save(s);
      return { verified: true };
    case "save_login":
    case "update_login":
      locked();
      return { vault_id: "v1", id: "novo" };
  }
  throw { code: -32001, message: `não permitido: ${method}` };
}

let buffer = Buffer.alloc(0);
process.stdin.on("data", (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  while (buffer.length >= 4) {
    const len = buffer.readUInt32LE(0);
    if (buffer.length < 4 + len) break;
    const msg = JSON.parse(buffer.subarray(4, 4 + len).toString("utf8"));
    buffer = buffer.subarray(4 + len);
    appendFileSync(join(dir, "calls.jsonl"), JSON.stringify({ method: msg.method, params: msg.params }) + "\n");
    let reply;
    try {
      reply = { id: msg.id, result: answer(msg.method, msg.params ?? {}) };
    } catch (e) {
      reply = { id: msg.id, error: { code: e.code ?? -32603, message: e.message ?? String(e) } };
    }
    const out = Buffer.from(JSON.stringify(reply));
    const head = Buffer.alloc(4);
    head.writeUInt32LE(out.length, 0);
    process.stdout.write(Buffer.concat([head, out]));
  }
});
