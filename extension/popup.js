import { api } from "./api.js";

const main = document.getElementById("main");

function message(text, cls = "muted") {
  main.replaceChildren();
  const p = document.createElement("p");
  p.className = cls;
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
    user = inputs.find((i) => /user|mail|login|identifiant/i.test(i.name + i.id + i.autocomplete) || i.type === "email");
  }
  set(user, creds.username);
  set(pw, creds.password);
  const otp = inputs.find((i) => i.autocomplete === "one-time-code" || /otp|totp|2fa|mfa/i.test(i.name + i.id));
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
    const ac = (el.autocomplete || "").toLowerCase();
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
    const ac = (el.autocomplete || "").toLowerCase();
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
    const fresh = targets.filter((t) => t.autocomplete === "new-password");
    targets = fresh.length ? fresh : [active];
  } else {
    const fresh = targets.filter((t) => t.autocomplete === "new-password" || /new|nouveau|confirm/i.test(t.name + t.id));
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

function section(text) {
  const h = document.createElement("div");
  h.className = "section muted";
  h.textContent = text;
  main.append(h);
}

async function cards(tab) {
  let res;
  try { res = await api("/cards"); } catch { return; }
  if (res.locked || !res.cards?.length) return;
  section("Payer avec une carte");
  for (const c of res.cards) {
    const row = document.createElement("div");
    row.className = "item";
    const label = document.createElement("div");
    label.className = "grow";
    const t = document.createElement("b");
    t.textContent = "💳 " + c.title;
    const u = document.createElement("div");
    u.className = "muted";
    u.textContent = [c.holder, c.last4 && "•••• " + c.last4].filter(Boolean).join(" · ");
    label.append(t, u);
    const b = document.createElement("button");
    b.textContent = "Remplir";
    b.addEventListener("click", async () => {
      if (!tab.url.startsWith("https://")) return message("Par sécurité, une carte n'est remplie que sur une page HTTPS.", "error");
      try {
        const card = await api("/card", { id: c.id });
        const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillCard, args: [card] });
        b.textContent = r?.result ? `${r.result} champ(s) ✓` : "Aucun champ trouvé";
      } catch (e) {
        message(e.message, "error");
      }
    });
    row.append(label, b);
    main.append(row);
  }
}

function generator(tab) {
  section("Nouveau mot de passe");
  const row = document.createElement("div");
  row.className = "item";
  const out = document.createElement("div");
  out.className = "grow mono";
  out.textContent = "20 caractères, généré par l'app";
  const b = document.createElement("button");
  b.textContent = "Générer et remplir";
  b.addEventListener("click", async () => {
    try {
      const { password } = await api("/generate", { length: 20 });
      out.textContent = password;
      const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillGenerated, args: [password] });
      await navigator.clipboard.writeText(password);
      b.textContent = r?.result ? `Rempli (${r.result}) et copié ✓` : "Copié ✓";
    } catch (e) {
      message(e.message, "error");
    }
  });
  row.append(out, b);
  main.append(row);
}

async function identities(tab) {
  let res;
  try {
    res = await api("/identities");
  } catch {
    return;
  }
  if (res.locked || !res.identities?.length) return;
  const h = document.createElement("div");
  h.className = "section muted";
  h.textContent = "Remplir un formulaire avec une identité";
  main.append(h);
  for (const i of res.identities) {
    const row = document.createElement("div");
    row.className = "item";
    const label = document.createElement("div");
    label.className = "grow";
    const t = document.createElement("b");
    t.textContent = "🪪 " + i.title;
    const u = document.createElement("div");
    u.className = "muted";
    u.textContent = [i.name, i.email].filter(Boolean).join(" · ");
    label.append(t, u);
    const b = document.createElement("button");
    b.textContent = "Remplir";
    b.addEventListener("click", async () => {
      try {
        const id = await api("/identity", { id: i.id });
        const [r] = await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillIdentity, args: [id] });
        b.textContent = r?.result ? `${r.result} champ(s) ✓` : "Aucun champ trouvé";
      } catch (e) {
        message(e.message, "error");
      }
    });
    row.append(label, b);
    main.append(row);
  }
}

async function run() {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab?.url?.startsWith("http")) return message("Ouvre une page web pour remplir un identifiant.");
  let res;
  try {
    res = await api("/logins", { url: tab.url });
  } catch (e) {
    return message(e.message, "error");
  }
  if (res.locked) return message("Le coffre est verrouillé : déverrouille l'application.");
  document.getElementById("host").textContent = res.host;
  main.replaceChildren();
  if (!res.logins.length) message("Aucun identifiant enregistré pour ce site.");
  for (const l of res.logins) {
    const row = document.createElement("div");
    row.className = "item";
    const label = document.createElement("div");
    label.className = "grow";
    const t = document.createElement("b");
    t.textContent = l.title;
    const u = document.createElement("div");
    u.className = "muted";
    u.textContent = l.username;
    label.append(t, u);
    const fill = document.createElement("button");
    fill.textContent = "Remplir";
    fill.className = "primary";
    fill.addEventListener("click", async () => {
      try {
        const creds = await api("/fill", { id: l.id, url: tab.url });
        await chrome.scripting.executeScript({ target: { tabId: tab.id }, func: fillPage, args: [creds] });
        window.close();
      } catch (e) {
        message(e.message, "error");
      }
    });
    const cp = document.createElement("button");
    cp.textContent = "Copier";
    cp.title = "Copier le mot de passe (effacé après 20 s)";
    cp.addEventListener("click", async () => {
      try {
        const creds = await api("/fill", { id: l.id, url: tab.url });
        await navigator.clipboard.writeText(creds.password);
        cp.textContent = "Copié ✓";
        setTimeout(async () => {
          const cur = await navigator.clipboard.readText().catch(() => null);
          if (cur === creds.password) await navigator.clipboard.writeText("");
        }, 20000);
      } catch (e) {
        message(e.message, "error");
      }
    });
    row.append(label, cp, fill);
    main.append(row);
  }
  await identities(tab);
  await cards(tab);
  generator(tab);
}

document.getElementById("opts").addEventListener("click", (e) => {
  e.preventDefault();
  chrome.runtime.openOptionsPage();
});
run();
