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
  if (!res.logins.length) return message("Aucun identifiant enregistré pour ce site.");
  main.replaceChildren();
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
}

document.getElementById("opts").addEventListener("click", (e) => {
  e.preventDefault();
  chrome.runtime.openOptionsPage();
});
run();
