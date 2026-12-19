// Exécuté dans la page (monde MAIN) : intercepte les demandes de clés d'accès
// (WebAuthn) pour les proposer à Coffre-fort. Si l'utilisateur choisit un autre
// appareil, ou si Coffre-fort n'est pas disponible, la demande d'origine du
// navigateur est utilisée telle quelle.
(() => {
  if (!window.isSecureContext || !navigator.credentials || !window.PublicKeyCredential || window.__coffreWebauthn) return;
  window.__coffreWebauthn = true;
  const creds = navigator.credentials;
  const orig = { create: creds.create.bind(creds), get: creds.get.bind(creds) };

  const bytes = (b) => (b instanceof ArrayBuffer ? new Uint8Array(b) : new Uint8Array(b.buffer, b.byteOffset, b.byteLength));
  const b64u = (b) => {
    let s = "";
    for (const x of bytes(b)) s += String.fromCharCode(x);
    return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
  };
  const unb64u = (s) => {
    s = s.replace(/-/g, "+").replace(/_/g, "/");
    while (s.length % 4) s += "=";
    const bin = atob(s);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out.buffer;
  };

  let seq = 0;
  const waiting = new Map();
  window.addEventListener("message", (ev) => {
    const d = ev.data;
    if (ev.source !== window || !d || typeof d !== "object") return;
    const w = waiting.get(d.id);
    if (!w) return;
    if (d.__coffre === "ack") w.ack();
    if (d.__coffre === "res") {
      waiting.delete(d.id);
      w.done(d.result);
    }
  });
  // Sans accusé de réception rapide (extension absente), on rend la main au navigateur.
  const ask = (kind, options) =>
    new Promise((resolve) => {
      const id = `coffre-${Date.now()}-${++seq}-${Math.random().toString(36).slice(2)}`;
      const timer = setTimeout(() => {
        waiting.delete(id);
        resolve({ fallback: true });
      }, 1500);
      waiting.set(id, { ack: () => clearTimeout(timer), done: resolve });
      window.postMessage({ __coffre: "req", id, kind, options }, "*");
    });

  const define = (proto, props) => {
    const o = Object.create(proto);
    for (const [k, v] of Object.entries(props)) Object.defineProperty(o, k, { value: v, enumerable: true });
    return o;
  };
  const fail = (r) => {
    throw new DOMException(r.error || "Opération annulée", r.name || "NotAllowedError");
  };
  const credential = (id, response, json, extensions) =>
    define(PublicKeyCredential.prototype, {
      id,
      rawId: unb64u(id),
      type: "public-key",
      authenticatorAttachment: "platform",
      response,
      getClientExtensionResults: () => extensions,
      toJSON: () => ({ id, rawId: id, type: "public-key", authenticatorAttachment: "platform", response: json, clientExtensionResults: extensions }),
    });

  creds.create = async function (opts) {
    const pk = opts?.publicKey;
    if (!pk || !pk.user || !pk.challenge) return orig.create(opts);
    const algs = (pk.pubKeyCredParams || []).map((p) => p.alg);
    if (algs.length && !algs.includes(-7)) return orig.create(opts);
    const r = await ask("create", {
      challenge: b64u(pk.challenge),
      rp: { id: pk.rp?.id || location.hostname, name: pk.rp?.name || "" },
      user: { id: b64u(pk.user.id), name: pk.user.name || "", displayName: pk.user.displayName || "" },
      exclude: (pk.excludeCredentials || []).map((c) => b64u(c.id)),
    });
    if (!r || r.fallback) return orig.create(opts);
    if (r.error) fail(r);
    const transports = ["internal", "hybrid"];
    const response = define(AuthenticatorAttestationResponse.prototype, {
      clientDataJSON: unb64u(r.clientDataJSON),
      attestationObject: unb64u(r.attestationObject),
      getTransports: () => transports,
      getAuthenticatorData: () => unb64u(r.authenticatorData),
      getPublicKey: () => unb64u(r.publicKey),
      getPublicKeyAlgorithm: () => -7,
    });
    const json = {
      clientDataJSON: r.clientDataJSON,
      attestationObject: r.attestationObject,
      authenticatorData: r.authenticatorData,
      publicKey: r.publicKey,
      publicKeyAlgorithm: -7,
      transports,
    };
    const ext = pk.extensions?.credProps ? { credProps: { rk: true } } : {};
    return credential(r.credentialId, response, json, ext);
  };

  creds.get = async function (opts) {
    const pk = opts?.publicKey;
    // Le remplissage « conditionnel » (menu du navigateur) reste au navigateur.
    if (!pk || !pk.challenge || opts.mediation === "conditional") return orig.get(opts);
    const r = await ask("get", {
      challenge: b64u(pk.challenge),
      rpId: pk.rpId || location.hostname,
      allow: (pk.allowCredentials || []).map((c) => b64u(c.id)),
    });
    if (!r || r.fallback) return orig.get(opts);
    if (r.error) fail(r);
    const response = define(AuthenticatorAssertionResponse.prototype, {
      clientDataJSON: unb64u(r.clientDataJSON),
      authenticatorData: unb64u(r.authenticatorData),
      signature: unb64u(r.signature),
      userHandle: r.userHandle ? unb64u(r.userHandle) : null,
    });
    const json = { clientDataJSON: r.clientDataJSON, authenticatorData: r.authenticatorData, signature: r.signature, userHandle: r.userHandle };
    return credential(r.credentialId, response, json, {});
  };
})();
