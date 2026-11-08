// Stand-in for `omapasswd native-host` in the Playwright tests: the same
// message format, answers from a state file, and every call logged so the
// tests can check what the extension asked for.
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
  if (kind === "card") return item.type === "card" && url.startsWith("https:");
  if (kind === "identity") return item.type === "identity" && url.startsWith("https:");
  if (item.type !== "login") return false;
  if (kind === "totp" && !item.totp) return false;
  const h = host(url);
  return h === item.site || h.endsWith(`.${item.site}`);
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
