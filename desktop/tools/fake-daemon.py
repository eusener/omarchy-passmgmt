#!/usr/bin/env python3
"""Daemon falso do omapasswd com dados inventados, para capturas de tela e
para olhar a interface sem um cofre de verdade.

Uso: fake-daemon.py <socket> [locked|unlocked|empty]

Fala o mesmo JSON-RPC (uma mensagem por linha) que o daemon real, com o
suficiente para a GUI: status, cofres, itens, item, cópia, gerador, prompts.
"""
import json
import os
import socket
import sys
import threading
import time

SOCKET = sys.argv[1]
STATE = {"locked": (sys.argv[2] if len(sys.argv) > 2 else "unlocked") != "unlocked",
         "accounts": 0 if (len(sys.argv) > 2 and sys.argv[2] == "empty") else 1}

VAULTS = [
    {"account_id": "a1", "email": "maria@exemplo.com", "vault_id": "v-pessoal", "name": "Pessoal"},
    {"account_id": "a1", "email": "maria@exemplo.com", "vault_id": "v-familia", "name": "Família"},
]

def login(i, title, user, url, vault, fav=False, totp=False, tags=()):
    return {"vault_id": vault, "vault": "Pessoal" if vault == "v-pessoal" else "Família", "id": i, "title": title,
            "kind": "login", "username": user, "urls": [url], "tags": list(tags), "favorite": fav, "has_totp": totp}

ITEMS = [
    login("i1", "GitHub", "maria.dev", "https://github.com", "v-pessoal", fav=True, totp=True, tags=["trabalho"]),
    login("i2", "Banco Exemplo", "maria", "https://banco.exemplo.com", "v-pessoal", totp=True),
    login("i3", "Streaming", "familia@exemplo.com", "https://stream.exemplo.com", "v-familia"),
    login("i4", "Roteador de casa", "admin", "http://192.168.0.1", "v-familia", tags=["casa"]),
    {"vault_id": "v-pessoal", "vault": "Pessoal", "id": "i5", "title": "Passaporte", "kind": "identity",
     "username": None, "urls": [], "tags": ["documentos"], "favorite": False, "has_totp": False},
    {"vault_id": "v-pessoal", "vault": "Pessoal", "id": "i6", "title": "Servidor VPS", "kind": "ssh_key",
     "username": None, "urls": [], "tags": [], "favorite": False, "has_totp": False},
]

def full(i, reveal):
    s = next(x for x in ITEMS if x["id"] == i)
    data = {"type": s["kind"]}
    if s["kind"] == "login":
        data.update({"username": s["username"], "password": "correto-cavalo-bateria-grampo" if reveal else "••••••",
                     "urls": [{"url": u, "exact_host": False, "allow_http": False} for u in s["urls"]],
                     "totp": ("otpauth://totp/x?secret=JBSWY3DPEHPK3PXP" if reveal else "••••••") if s["has_totp"] else None,
                     "recovery_codes": []})
    return {"vault_id": s["vault_id"], "item": {"schema": 1, "id": i, "title": s["title"], "tags": s["tags"],
            "favorite": s["favorite"], "notes": "Conta principal." if i == "i1" else "", "fields": [], "attachments": [],
            "created_at": 1700000000000, "updated_at": 1730000000000, "use_count": 3, "last_used_at": None,
            "conflict_resolved": False, "data": data}}

PROMPT = os.environ.get("FAKE_PROMPT")

def handle(method, params):
    if method == "hello":
        return {"role": "gui"}
    if method == "status":
        return {"locked": STATE["locked"], "accounts": STATE["accounts"], "swap_on_disk": False, "screen_lock_integration": True}
    if method == "prompt.pending":
        return [{"id": "p1", "kind": PROMPT, "details": {"terminal": "kitty", "host": "github.com", "key": "VPS"}}] if PROMPT else []
    if method == "unlock":
        if params.get("password") != "senha":
            raise ValueError("e-mail, senha ou Secret Key incorretos")
        STATE["locked"] = False
        return {"unlocked": ["a1"]}
    if method == "lock":
        STATE["locked"] = True
        return {"locked": True}
    if method == "vaults":
        return VAULTS
    if method == "list":
        v = params.get("vault")
        return [x for x in ITEMS if not v or x["vault_id"] == v]
    if method == "search":
        q = params.get("query", "").lower()
        return [x for x in ITEMS if q in x["title"].lower() or q in (x["username"] or "").lower()]
    if method == "get":
        return full(params["item"], params.get("reveal", False))
    if method == "totp":
        return {"code": "492 039".replace(" ", ""), "remaining": 30 - int(time.time()) % 30}
    if method == "copy":
        return {"copied": params.get("field"), "clear_after_secs": 90}
    if method == "generate":
        return "x7#Kp2!vQ9@mR4$tL8&n" if params.get("kind") != "passphrase" else "abacate-farol-nuvem-trilho-sopa"
    if method in ("history", "trash"):
        return []
    if method == "prompt.answer":
        return {"delivered": True}
    if method == "sync":
        return []
    if method == "integrity":
        return [{"account_id": "a1", "single_device": False, "lan": {"enabled": True}, "vaults": []}]
    return {}

def serve(conn):
    f = conn.makefile("rw")
    for line in f:
        req = json.loads(line)
        try:
            resp = {"jsonrpc": "2.0", "id": req["id"], "result": handle(req["method"], req.get("params") or {})}
        except Exception as e:  # noqa: BLE001
            resp = {"jsonrpc": "2.0", "id": req["id"], "error": {"code": -32005, "message": str(e)}}
        f.write(json.dumps(resp) + "\n")
        f.flush()

if os.path.exists(SOCKET):
    os.unlink(SOCKET)
os.makedirs(os.path.dirname(SOCKET), exist_ok=True)
srv = socket.socket(socket.AF_UNIX)
srv.bind(SOCKET)
srv.listen()
while True:
    c, _ = srv.accept()
    threading.Thread(target=serve, args=(c,), daemon=True).start()
