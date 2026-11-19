// Runs in the page's own JavaScript world (MAIN), before the page's scripts.
// It wraps navigator.credentials.create/get for public-key requests and
// passes them to the content script with window.postMessage. The answer is a
// credential from omapasswd, a refusal, or "use the browser's own flow", in
// which case the original functions are called exactly as the page asked.
//
// No secret ever passes here: only what the site would receive anyway.

(() => {
  const creds = navigator.credentials;
  if (!creds || (window as any).__omapasswdWebauthn) return;
  (window as any).__omapasswdWebauthn = true;
  const originalCreate = creds.create.bind(creds);
  const originalGet = creds.get.bind(creds);
  const REQ = "omapasswd-webauthn-request";
  const RES = "omapasswd-webauthn-response";
  const pending = new Map<string, (r: any) => void>();

  window.addEventListener("message", (e) => {
    if (e.source !== window || e.data?.type !== RES) return;
    const done = pending.get(e.data.id);
    if (done) {
      pending.delete(e.data.id);
      done(e.data);
    }
  });

  const b64 = (buf: BufferSource): string => {
    const bytes = buf instanceof ArrayBuffer ? new Uint8Array(buf) : new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
    let s = "";
    for (const b of bytes) s += String.fromCharCode(b);
    return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  };
  const buf = (text: string): ArrayBuffer => {
    const b = atob(text.replace(/-/g, "+").replace(/_/g, "/") + "===".slice((text.length + 3) % 4));
    return Uint8Array.from(b, (c) => c.charCodeAt(0)).buffer;
  };

  function serialize(kind: "create" | "get", pk: any): any {
    if (kind === "create") {
      return {
        rp: { id: pk.rp?.id, name: pk.rp?.name },
        user: { id: b64(pk.user.id), name: pk.user.name, displayName: pk.user.displayName },
        challenge: b64(pk.challenge),
        pubKeyCredParams: (pk.pubKeyCredParams ?? []).map((p: any) => ({ type: p.type, alg: p.alg })),
        excludeCredentials: (pk.excludeCredentials ?? []).map((c: any) => ({ type: c.type, id: b64(c.id) })),
        authenticatorSelection: pk.authenticatorSelection ?? {},
        attestation: pk.attestation,
      };
    }
    return {
      rpId: pk.rpId,
      challenge: b64(pk.challenge),
      allowCredentials: (pk.allowCredentials ?? []).map((c: any) => ({ type: c.type, id: b64(c.id) })),
      userVerification: pk.userVerification,
    };
  }

  /** A PublicKeyCredential the page can use like one from the browser. */
  function credential(kind: "create" | "get", j: any): PublicKeyCredential {
    const r = j.response;
    const response: any = Object.create(
      kind === "create" ? AuthenticatorAttestationResponse.prototype : AuthenticatorAssertionResponse.prototype,
    );
    // Data (id, rawId, response...) is read-only, as on the browser's own
    // credential. Methods stay writable like the native prototype methods:
    // libraries such as GitHub's webauthn-json assign `credential.toJSON`.
    const own = (o: any, values: Record<string, unknown>) => {
      for (const [k, v] of Object.entries(values)) {
        const method = typeof v === "function";
        Object.defineProperty(o, k, { value: v, enumerable: true, writable: method, configurable: method });
      }
    };
    if (kind === "create") {
      own(response, {
        clientDataJSON: buf(r.clientDataJSON),
        attestationObject: buf(r.attestationObject),
        getTransports: () => r.transports,
        getAuthenticatorData: () => buf(r.authenticatorData),
        getPublicKey: () => buf(r.publicKey),
        getPublicKeyAlgorithm: () => r.publicKeyAlgorithm,
      });
    } else {
      own(response, {
        clientDataJSON: buf(r.clientDataJSON),
        authenticatorData: buf(r.authenticatorData),
        signature: buf(r.signature),
        userHandle: r.userHandle ? buf(r.userHandle) : null,
      });
    }
    const c: any = Object.create(PublicKeyCredential.prototype);
    own(c, {
      id: j.id,
      rawId: buf(j.rawId),
      type: "public-key",
      authenticatorAttachment: j.authenticatorAttachment,
      response,
      getClientExtensionResults: () => j.clientExtensionResults ?? {},
      toJSON: () => j,
    });
    return c as PublicKeyCredential;
  }

  async function ask(kind: "create" | "get", options: any, original: (o: any) => Promise<Credential | null>) {
    const pk = options?.publicKey;
    if (!pk) return original(options);
    const signal: AbortSignal | undefined = options.signal;
    if (signal?.aborted) throw signal.reason ?? new DOMException("Aborted", "AbortError");
    const id = crypto.randomUUID();
    const answer = new Promise<any>((resolve) => pending.set(id, resolve));
    const onAbort = () => window.postMessage({ type: REQ, id, abort: true }, location.origin === "null" ? "*" : location.origin);
    signal?.addEventListener("abort", onAbort, { once: true });
    window.postMessage(
      { type: REQ, id, kind, mediation: options.mediation ?? "optional", options: serialize(kind, pk) },
      location.origin === "null" ? "*" : location.origin,
    );
    const r = await answer;
    signal?.removeEventListener("abort", onAbort);
    if (r.fallback) return original(options);
    if (r.error) throw new DOMException(r.error.message || "", r.error.name || "NotAllowedError");
    return credential(kind, r.credential);
  }

  creds.create = function (options?: CredentialCreationOptions) {
    return ask("create", options, originalCreate) as Promise<Credential | null>;
  };
  creds.get = function (options?: CredentialRequestOptions) {
    return ask("get", options, originalGet) as Promise<Credential | null>;
  };
  const PKC = (window as any).PublicKeyCredential;
  if (PKC) {
    PKC.isConditionalMediationAvailable = () => Promise.resolve(true);
    PKC.isUserVerifyingPlatformAuthenticatorAvailable = () => Promise.resolve(true);
  }
})();
