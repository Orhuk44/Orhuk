import { api } from "./api.js";

const main = document.getElementById("main");

function message(text, cls = "muted") {
  main.replaceChildren();
  const p = document.createElement("p");
  p.className = cls + " msg";
  p.textContent = text;
  main.append(p);
}

// Injecté dans la page : remplit identifiant + mot de passe (et code 2FA si champ trouvé).
function fillPage(creds) {
  const visible = (el) => el.offsetParent !== null && !el.disabled && !el.readOnly;
  const set = (el, value) => {
    if (!el || value == null) return;
    el.focus();
    const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    proto.set.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
  const inputs = [...document.querySelectorAll("input")].filter(visible);
  const pw = inputs.find((i) => i.type === "password");
  let user = null;
  if (pw) {
    const before = inputs.slice(0, inputs.indexOf(pw)).filter((i) => ["text", "email", "tel", ""].includes(i.type));
    user = before[before.length - 1];
  } else {
    user = inputs.find((i) => /user|mail|login|identifiant/i.test(i.name + i.id + (i.dataset.cfAc ?? i.autocomplete)) || i.type === "email");
  }
  set(user, creds.username);
  set(pw, creds.password);
  const otp = inputs.find((i) => (i.dataset.cfAc ?? i.autocomplete) === "one-time-code" || /otp|totp|2fa|mfa/i.test(i.name + i.id));
  if (otp && creds.totp) set(otp, creds.totp);
  return { user: !!user, password: !!pw };
}

// Injecté dans la page : remplit un formulaire (inscription, livraison…) avec une identité.
function fillIdentity(id) {
  const rules = [
    ["email", /e-?mail|courriel|\bmail\b/i, ["email"]],
    ["phone", /phone|t[ée]l[ée]phone|mobile|portable|\btel\b/i, ["tel", "tel-national"]],
    ["first_name", /first.?name|pr[ée]nom|given|fname/i, ["given-name"]],
    ["last_name", /last.?name|surname|family|\bnom\b|lname/i, ["family-name"]],
    ["company", /company|soci[ée]t[ée]|entreprise|organi[sz]ation/i, ["organization"]],
    ["address1", /address.?1|adresse|street|rue|address(?!.?2)/i, ["address-line1", "street-address"]],
    ["address2", /address.?2|compl[ée]ment|suite|apt/i, ["address-line2"]],
    ["postal_code", /zip|postal|code.?postal|cp\b/i, ["postal-code"]],
    ["city", /city|ville|town|locality/i, ["address-level2"]],
    ["region", /region|r[ée]gion|state|province|d[ée]partement/i, ["address-level1"]],
    ["country", /country|pays/i, ["country-name", "country"]],
    ["birth_date", /birth|naissance|dob/i, ["bday"]],
  ];
  const full = `${id.first_name} ${id.last_name}`.trim();
  const set = (el, value) => {
    if (!value) return false;
    if (el.tagName === "SELECT") {
      const opt = [...el.options].find((o) => o.text.trim().toLowerCase() === value.toLowerCase() || o.value.toLowerCase() === value.toLowerCase());
      if (!opt) return false;
      el.value = opt.value;
    } else {
      const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
      proto.set.call(el, value);
    }
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  };
  let n = 0;
  for (const el of document.querySelectorAll("input, select")) {
    if (el.disabled || el.readOnly || el.offsetParent === null || (el.tagName !== "SELECT" && el.value) || ["password", "hidden", "checkbox", "radio", "submit"].includes(el.type)) continue;
    const ac = (el.dataset.cfAc ?? el.autocomplete ?? "").toLowerCase();
    const label = el.labels?.[0]?.textContent || "";
    const hint = `${el.name} ${el.id} ${el.placeholder || ""} ${label}`;
    if (ac === "name" || /full.?name|nom.?complet/i.test(hint)) { if (set(el, full)) n++; continue; }
    const byType = el.type === "email" ? "email" : el.type === "tel" ? "phone" : null;
    const rule = rules.find(([k]) => k === byType) || rules.find(([, , acs]) => acs.includes(ac)) || rules.find(([, re]) => re.test(hint));
    if (rule && set(el, id[rule[0]])) n++;
  }
  return n;
}

// Injecté dans la page : remplit un formulaire de paiement avec une carte.
function fillCard(card) {
  const [mm, yy] = (card.exp || "").split(/[\/\-. ]+/);
  const set = (el, value) => {
    if (!value) return false;
    if (el.tagName === "SELECT") {
      const v = value.toLowerCase();
      const opt = [...el.options].find((o) => o.value.toLowerCase() === v || o.text.trim().toLowerCase() === v || Number(o.value) === Number(value) && value !== "");
      if (!opt) return false;
      el.value = opt.value;
    } else {
      const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
      proto.set.call(el, value);
    }
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  };
  const year4 = yy ? (yy.length === 2 ? "20" + yy : yy) : "";
  let n = 0;
  for (const el of document.querySelectorAll("input, select")) {
    if (el.disabled || el.readOnly || el.offsetParent === null || ["hidden", "checkbox", "radio", "submit"].includes(el.type)) continue;
    const ac = (el.dataset.cfAc ?? el.autocomplete ?? "").toLowerCase();
    const hint = `${el.name} ${el.id} ${el.placeholder || ""} ${el.labels?.[0]?.textContent || ""} ${el.getAttribute("aria-label") || ""}`.toLowerCase();
    let value = null;
    if (ac === "cc-number" || /card.?num|num[ée]ro.*carte|cardnumber|ccnum/.test(hint)) value = card.number;
    else if (ac === "cc-name" || /card.?holder|titulaire|name.?on.?card|ccname/.test(hint)) value = card.holder;
    else if (ac === "cc-csc" || /cvc|cvv|csc|cryptogramme|security.?code|code.?de.?s[ée]curit[ée]/.test(hint)) value = card.cvc;
    else if (ac === "cc-exp" || /expir|exp.?date|date.?d.?expiration|mm.?\/.?aa|mm.?\/.?yy/.test(hint) && !/month|mois|year|ann[ée]e/.test(hint)) value = mm && yy ? `${mm}/${yy.slice(-2)}` : null;
    else if (ac === "cc-exp-month" || /exp.*(month|mois)|(month|mois).*exp/.test(hint)) value = mm;
    else if (ac === "cc-exp-year" || /exp.*(year|ann[ée]e)|(year|ann[ée]e).*exp/.test(hint)) value = el.tagName === "SELECT" || (el.maxLength || 4) >= 4 ? year4 : (yy || "").slice(-2);
    if (value && set(el, value)) n++;
  }
  return n;
}

// Injecté dans la page : met un mot de passe généré dans les champs « nouveau mot de passe ».
function fillGenerated(password) {
  const visible = (el) => el.offsetParent !== null && !el.disabled && !el.readOnly;
  const active = document.activeElement;
  let targets = [...document.querySelectorAll('input[type="password"]')].filter(visible);
  if (active?.tagName === "INPUT" && active.type === "password") {
    const fresh = targets.filter((t) => (t.dataset.cfAc ?? t.autocomplete) === "new-password");
    targets = fresh.length ? fresh : [active];
  } else {
    const fresh = targets.filter((t) => (t.dataset.cfAc ?? t.autocomplete) === "new-password" || /new|nouveau|confirm/i.test(t.name + t.id));
    targets = fresh.length ? fresh : targets.slice(-2);
  }
  for (const el of targets) {
    const proto = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    proto.set.call(el, password);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }
  return targets.length;
}


// --- Interface ---------------------------------------------------------------
const $ = (tag, props = {}, ...kids) => {
  const el = Object.assign(document.createElement(tag), props);
  for (const k of kids) if (k != null) el.append(k);
  return el;
};
const status = document.getElementById("status");
const search = document.getElementById("q");
const tabs = document.querySelectorAll("[data-tab]");
let tab = null; // onglet du navigateur
let host = "";
let view = "site";

function flash(btn, text) {
  const old = btn.textContent;
  btn.textContent = text;
  btn.classList.add("ok");
  setTimeout(() => { btn.textContent = old; btn.classList.remove("ok"); }, 1400);
}

// Copie avec effacement automatique après 20 s.
async function copyValue(value, btn) {
  await navigator.clipboard.writeText(value);
  flash(btn, "Copié ✓");
  setTimeout(async () => {
    const cur = await navigator.clipboard.readText().catch(() => null);
    if (cur === value) await navigator.clipboard.writeText("");
  }, 20000);
}

function avatar(title) {
  const colors = ["#5b7cfa", "#e0605e", "#3fb27f", "#d9922e", "#a46ee0", "#2fa7c4", "#d65b9c"];
  let h = 0;
  for (const c of title.toLowerCase()) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return $("span", { className: "av", textContent: (title.replace(/^(https?:\/\/)?(www\.)?/i, "")[0] || "?").toUpperCase(), style: `background:${colors[h % colors.length]}` });
}

function accountRow(l, { onSite }) {
  const label = $("div", { className: "grow" }, $("b", { textContent: l.title }), $("div", { className: "muted", textContent: l.username || "(sans identifiant)" }));
  const acts = $("div", { className: "acts" });
  const cpUser = $("button", { className: "icon", title: "Copier l'identifiant", textContent: "👤" });
  cpUser.addEventListener("click", async () => {
    try { copyValue((await api("/secret", { id: l.id, field: "username" })).value, cpUser); } catch (e) { message(e.message, "error"); }
  });
  const cpPw = $("button", { className: "icon", title: "Copier le mot de passe (effacé après 20 s)", textContent: "🔑" });
  cpPw.addEventListener("click", async () => {
    try { copyValue((await api("/secret", { id: l.id, field: "password" })).value, cpPw); } catch (e) { message(e.message, "error"); }
  });
  acts.append(cpUser, cpPw);
  if (l.has_totp) {
    const cpOtp = $("button", { className: "icon", title: "Copier le code 2FA", textContent: "⏱️" });
    cpOtp.addEventListener("click", async () => {
      try { copyValue((await api("/secret", { id: l.id, field: "totp" })).value, cpOtp); } catch (e) { message(e.message, "error"); }
    });
    acts.append(cpOtp);
  }
  const row = $("div", { className: "item" }, avatar(l.title), label, acts);
  if (onSite) {
    const fill = $("button", { className: "primary", textContent: "Remplir" });
    fill.addEventListener("click", async () => {
      try {
        const creds = await api("/fill", { id: l.id, url: tab.url });
        await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillPage, args: [creds] });
        window.close();
      } catch (e) { message(e.message, "error"); }
    });
    row.append(fill);
  } else if (l.url) {
    const open = $("button", { className: "icon", title: "Ouvrir le site", textContent: "↗" });
    open.addEventListener("click", () => {
      const u = /^[a-z]+:\/\//i.test(l.url) ? l.url : `https://${l.url}`;
      if (/^https?:\/\//i.test(u)) chrome.tabs.create({ url: u });
    });
    acts.append(open);
  }
  return row;
}

function section(text) {
  main.append($("div", { className: "section muted", textContent: text }));
}

async function neverBanner() {
  const { neverSites = [] } = await chrome.storage.local.get("neverSites");
  const n = neverSites.find((s) => host === s || host.endsWith("." + s));
  if (!n) return;
  const b = $("button", { className: "link", textContent: "Réactiver" });
  b.addEventListener("click", async () => {
    await chrome.storage.local.set({ neverSites: neverSites.filter((s) => s !== n) });
    render();
  });
  main.append($("div", { className: "banner" }, $("span", { className: "grow", textContent: `Propositions désactivées sur ${n}.` }), b));
}

async function cards() {
  let res;
  try { res = await api("/cards"); } catch { return; }
  if (res.locked || !res.cards?.length) return;
  section("Cartes bancaires");
  for (const c of res.cards) {
    const b = $("button", { textContent: "Remplir" });
    b.addEventListener("click", async () => {
      if (!tab.url.startsWith("https://")) return message("Par sécurité, une carte n'est remplie que sur une page HTTPS.", "error");
      try {
        const card = await api("/card", { id: c.id });
        const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillCard, args: [card] });
        flash(b, r?.result ? `${r.result} champ(s) ✓` : "Aucun champ");
      } catch (e) { message(e.message, "error"); }
    });
    main.append($("div", { className: "item" }, $("span", { className: "av glyph", textContent: "💳" }),
      $("div", { className: "grow" }, $("b", { textContent: c.title }), $("div", { className: "muted", textContent: [c.holder, c.last4 && "•••• " + c.last4].filter(Boolean).join(" · ") })), b));
  }
}

async function identities() {
  let res;
  try { res = await api("/identities"); } catch { return; }
  if (res.locked || !res.identities?.length) return;
  section("Identités (formulaires)");
  for (const i of res.identities) {
    const b = $("button", { textContent: "Remplir" });
    b.addEventListener("click", async () => {
      try {
        const id = await api("/identity", { id: i.id });
        const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillIdentity, args: [id] });
        flash(b, r?.result ? `${r.result} champ(s) ✓` : "Aucun champ");
      } catch (e) { message(e.message, "error"); }
    });
    main.append($("div", { className: "item" }, $("span", { className: "av glyph", textContent: "🪪" }),
      $("div", { className: "grow" }, $("b", { textContent: i.title }), $("div", { className: "muted", textContent: [i.name, i.email].filter(Boolean).join(" · ") })), b));
  }
}

async function siteView() {
  if (!tab?.url?.startsWith("http")) return message("Ouvre une page web pour remplir un identifiant, ou recherche un compte ci-dessus.");
  let res;
  try { res = await api("/logins", { url: tab.url }); } catch (e) { return message(e.message, "error"); }
  if (res.locked) return locked();
  host = res.host;
  document.getElementById("host").textContent = res.host;
  main.replaceChildren();
  await neverBanner();
  section(`Comptes pour ${res.host}`);
  if (!res.logins.length) main.append($("p", { className: "muted msg", textContent: "Aucun compte enregistré pour ce site. Connecte-toi : Coffre-fort proposera de l'enregistrer." }));
  for (const l of res.logins) main.append(accountRow(l, { onSite: true }));
  await identities();
  await cards();
}

let searchTimer = null;
async function searchView(q) {
  let res;
  try { res = await api("/search", { query: q }); } catch (e) { return message(e.message, "error"); }
  if (res.locked) return locked();
  main.replaceChildren();
  section(`Résultats pour « ${q} »`);
  if (!res.logins.length) main.append($("p", { className: "muted msg", textContent: "Aucun compte trouvé." }));
  const siteIds = new Set();
  try { (await api("/logins", { url: tab?.url || "" })).logins?.forEach((l) => siteIds.add(l.id)); } catch {}
  for (const l of res.logins) main.append(accountRow(l, { onSite: siteIds.has(l.id) }));
}

function locked() {
  status.textContent = "🔒 Verrouillé";
  status.className = "pill warn";
  message("Le coffre est verrouillé : déverrouille l'application Coffre-fort (Windows Hello, PIN ou mot de passe).");
}

function generatorView() {
  main.replaceChildren();
  const out = $("div", { className: "genout mono", textContent: "…" });
  const len = $("input", { type: "range", min: 8, max: 64, value: 20 });
  const lenLabel = $("span", { textContent: "20 caractères" });
  const sym = $("input", { type: "checkbox", checked: true });
  const dig = $("input", { type: "checkbox", checked: true });
  let current = "";
  async function gen() {
    try {
      current = (await api("/generate", { length: Number(len.value), symbols: sym.checked, digits: dig.checked })).password;
      out.textContent = current;
    } catch (e) { message(e.message, "error"); }
  }
  len.addEventListener("input", () => { lenLabel.textContent = `${len.value} caractères`; gen(); });
  sym.addEventListener("change", gen);
  dig.addEventListener("change", gen);
  const again = $("button", { textContent: "↻ Autre" });
  again.addEventListener("click", gen);
  const cp = $("button", { textContent: "Copier" });
  cp.addEventListener("click", () => current && copyValue(current, cp));
  const fill = $("button", { className: "primary", textContent: "Remplir la page" });
  fill.addEventListener("click", async () => {
    if (!current || !tab?.id) return;
    try {
      const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillGenerated, args: [current] });
      await navigator.clipboard.writeText(current);
      flash(fill, r?.result ? `Rempli (${r.result}) et copié ✓` : "Copié ✓");
    } catch (e) { message(e.message, "error"); }
  });
  main.append(
    $("div", { className: "gen" },
      out,
      $("div", { className: "row" }, len, lenLabel),
      $("label", { className: "row" }, sym, " Symboles (!@#…)"),
      $("label", { className: "row" }, dig, " Chiffres"),
      $("div", { className: "row end" }, again, cp, fill),
      $("p", { className: "muted small", textContent: "Après l'inscription, Coffre-fort propose d'enregistrer le compte." }),
    ),
  );
  gen();
}

function render() {
  tabs.forEach((t) => t.classList.toggle("on", t.dataset.tab === view));
  const q = search.value.trim();
  if (view === "gen") return generatorView();
  if (q) return searchView(q);
  return siteView();
}

tabs.forEach((t) => t.addEventListener("click", () => { view = t.dataset.tab; if (view === "site") search.value = ""; render(); }));
search.addEventListener("input", () => {
  view = "site";
  clearTimeout(searchTimer);
  searchTimer = setTimeout(render, 150);
});
search.addEventListener("keydown", (e) => {
  if (e.key === "Enter") main.querySelector("button.primary")?.click();
});

document.getElementById("opts").addEventListener("click", (e) => {
  e.preventDefault();
  chrome.runtime.openOptionsPage();
});

(async () => {
  [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  try {
    const st = await api("/status");
    if (st.locked) { search.disabled = true; return locked(); }
    status.textContent = "🔓 Déverrouillé";
    status.className = "pill ok";
  } catch (e) {
    status.textContent = "Hors ligne";
    status.className = "pill warn";
    return message(e.message, "error");
  }
  render();
})();
