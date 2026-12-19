// Relais entre la page (webauthn-page.js) et l'extension pour les clés d'accès.
(() => {
  if (window.top !== window) return;
  const pending = new Map(); // reqId de l'extension -> id de la page
  window.addEventListener("message", async (ev) => {
    const d = ev.data;
    if (ev.source !== window || !d || d.__coffre !== "req" || typeof d.id !== "string") return;
    window.postMessage({ __coffre: "ack", id: d.id }, "*");
    let res;
    try {
      res = await chrome.runtime.sendMessage({ type: "passkey", kind: d.kind, options: d.options });
    } catch {
      res = { fallback: true };
    }
    if (res?.pending) pending.set(res.reqId, d.id);
    else window.postMessage({ __coffre: "res", id: d.id, result: res || { fallback: true } }, "*");
  });
  chrome.runtime.onMessage.addListener((msg) => {
    if (msg?.type !== "passkey-result" || !pending.has(msg.reqId)) return;
    const id = pending.get(msg.reqId);
    pending.delete(msg.reqId);
    window.postMessage({ __coffre: "res", id, result: msg.result }, "*");
  });
})();
