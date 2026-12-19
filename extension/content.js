// Détecte les formulaires de connexion et les remplit depuis Coffre-fort.
(() => {
  if (window.top !== window) return;
  const secure = location.protocol === "https:" || ["localhost", "127.0.0.1"].includes(location.hostname);
  if (!secure) return; // jamais de remplissage automatique sur une page HTTP

  const visible = (el) => {
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    const st = getComputedStyle(el);
    return r.width > 20 && r.height > 8 && st.visibility !== "hidden" && st.display !== "none" && Number(st.opacity) > 0.1;
  };
  const textLike = (i) => ["text", "email", "tel", ""].includes(i.type);

  function findFields() {
    const inputs = [...document.querySelectorAll("input")].filter(visible);
    const pw = inputs.find((i) => i.type === "password" && i.autocomplete !== "new-password");
    let user = null;
    if (pw) {
      const scope = pw.form ? [...pw.form.querySelectorAll("input")].filter(visible) : inputs;
      const before = scope.slice(0, scope.indexOf(pw)).filter(textLike);
      user = before[before.length - 1] || null;
    } else {
      // Formulaire en deux étapes (identifiant d'abord, mot de passe ensuite).
      user = inputs.find(
        (i) => textLike(i) && (i.autocomplete === "username" || i.type === "email" || /user|login|mail|ident/i.test(i.name + " " + i.id)),
      ) || null;
    }
    const otp = inputs.find((i) => i.autocomplete === "one-time-code" || /otp|totp|2fa|mfa|code/i.test(i.name + " " + i.id));
    return { user, pw, otp: otp && otp !== user && otp !== pw ? otp : null };
  }

  const setValue = (el, value) => {
    if (!el || value == null || value === "") return;
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };

  const send = (msg) =>
    new Promise((res) => {
      try {
        chrome.runtime.sendMessage(msg, (r) => res(r || { error: chrome.runtime.lastError?.message }));
      } catch (e) {
        res({ error: String(e) });
      }
    });

  async function fill(id, fields) {
    const creds = await send({ type: "fill", id });
    if (creds.error) return false;
    setValue(fields.user, creds.username);
    setValue(fields.pw, creds.password);
    if (fields.otp && !fields.pw && !fields.user) setValue(fields.otp, creds.totp);
    filled.add(fields.pw || fields.user);
    return true;
  }

  // Petit menu sous le champ quand plusieurs comptes correspondent.
  let menu = null;
  function closeMenu() {
    menu?.remove();
    menu = null;
  }
  function openMenu(anchor, logins, fields) {
    closeMenu();
    menu = document.createElement("div");
    menu.className = "coffre-fort-menu";
    const head = document.createElement("div");
    head.className = "coffre-fort-head";
    head.textContent = "Coffre-fort";
    menu.append(head);
    for (const l of logins) {
      const b = document.createElement("button");
      b.type = "button";
      const t = document.createElement("b");
      t.textContent = l.title;
      const u = document.createElement("span");
      u.textContent = l.username;
      b.append(t, u);
      b.addEventListener("mousedown", async (e) => {
        e.preventDefault();
        closeMenu();
        await fill(l.id, findFields());
      });
      menu.append(b);
    }
    const r = anchor.getBoundingClientRect();
    menu.style.top = `${window.scrollY + r.bottom + 4}px`;
    menu.style.left = `${window.scrollX + r.left}px`;
    menu.style.minWidth = `${Math.max(220, r.width)}px`;
    document.body.append(menu);
  }

  const filled = new WeakSet();
  const decorated = new WeakSet();
  let cache = null;
  let busy = false;

  async function scan() {
    if (busy) return;
    const fields = findFields();
    const anchor = fields.pw || fields.user;
    if (!anchor || filled.has(anchor)) return;
    busy = true;
    try {
      if (!cache || cache.locked) cache = await send({ type: "logins" });
      const logins = cache.logins || [];
      if (cache.error || cache.locked || !logins.length) return;
      // Ne jamais écraser ce que l'utilisateur a déjà tapé.
      const empty = (!fields.pw || !fields.pw.value) && (!fields.user || !fields.user.value);
      if (cache.autofill && logins.length === 1 && empty) {
        await fill(logins[0].id, fields);
      } else {
        for (const el of [fields.user, fields.pw]) {
          if (!el || decorated.has(el)) continue;
          decorated.add(el);
          el.classList.add("coffre-fort-field");
          el.addEventListener("focus", () => openMenu(el, cache.logins, findFields()));
          el.addEventListener("blur", () => setTimeout(closeMenu, 150));
        }
        if (document.activeElement === fields.user || document.activeElement === fields.pw) {
          openMenu(document.activeElement, logins, fields);
        }
      }
    } finally {
      busy = false;
    }
  }

  // Pages dynamiques : on rescane quand le DOM change (avec un délai).
  let timer = null;
  const later = () => {
    clearTimeout(timer);
    timer = setTimeout(scan, 400);
  };
  new MutationObserver(later).observe(document.documentElement, { childList: true, subtree: true });
  // Si le coffre était verrouillé, on retente quand l'utilisateur revient sur l'onglet.
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
      if (cache?.locked) cache = null;
      later();
    }
  });
  scan();
})();
