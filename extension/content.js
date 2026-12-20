// Détecte les formulaires de connexion et les remplit depuis Coffre-fort.
(() => {
  // Aussi dans les cadres (iFrames) : l'app ne répond que s'ils sont du même site que la page.
  const secure = location.protocol === "https:" || ["localhost", "127.0.0.1"].includes(location.hostname);
  if (!secure) return; // jamais de remplissage automatique sur une page HTTP

  const visible = (el) => {
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    const st = getComputedStyle(el);
    return r.width > 20 && r.height > 8 && st.visibility !== "hidden" && st.display !== "none" && Number(st.opacity) > 0.1;
  };
  const textLike = (i) => ["text", "email", "tel", ""].includes(i.type);
  // Valeur d'origine de l'attribut autocomplete (on le remplace par "off"
  // pour masquer les suggestions du navigateur sous notre menu).
  const acOf = (i) => (i.dataset.cfAc ?? i.autocomplete ?? "").toLowerCase();
  function hideNative(el) {
    if (el.type === "password" || el.dataset.cfAc !== undefined) return;
    el.dataset.cfAc = el.getAttribute("autocomplete") ?? "";
    el.setAttribute("autocomplete", "off");
  }

  function findFields() {
    const inputs = [...document.querySelectorAll("input")].filter(visible);
    const pw = inputs.find((i) => i.type === "password" && acOf(i) !== "new-password");
    let user = null;
    if (pw) {
      const scope = pw.form ? [...pw.form.querySelectorAll("input")].filter(visible) : inputs;
      const before = scope.slice(0, scope.indexOf(pw)).filter(textLike);
      user = before[before.length - 1] || null;
    } else {
      // Formulaire en deux étapes (identifiant d'abord, mot de passe ensuite).
      user = inputs.find(
        (i) => textLike(i) && (acOf(i) === "username" || i.type === "email" || /user|login|mail|ident/i.test(i.name + " " + i.id)),
      ) || null;
    }
    const otp = inputs.find((i) => acOf(i) === "one-time-code" || /otp|totp|2fa|mfa|code/i.test(i.name + " " + i.id));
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
    if (!fields.user?.value || fields.user.value !== creds.username) setValue(fields.user, creds.username);
    setValue(fields.pw, creds.password);
    if (fields.otp && !fields.pw && !fields.user) setValue(fields.otp, creds.totp);
    // Code 2FA demandé à l'étape suivante : copié d'avance (effacé ensuite par l'app).
    if (creds.totp && !fields.otp) send({ type: "copyTotp", id }).then((r) => r?.ok && toast("Code 2FA copié : colle-le à l'étape suivante"));
    filled.add(fields.pw || fields.user);
    // Retenu pour l'étape suivante (mot de passe sur une autre page) et
    // pour reconnaître un changement de mot de passe sur ce compte.
    send({ type: "remember", id, username: creds.username });
    return true;
  }

  // --- Menu de suggestions sous le champ (comme Google) -------------------
  // Au clic dans un champ, propose ce que Coffre-fort peut y mettre : compte
  // du site (identifiant + mot de passe), code 2FA, mot de passe généré,
  // identité ou carte bancaire.
  const filled = new WeakSet();
  const decorated = new WeakSet();
  const dismissed = new WeakSet();
  let cache = null;
  let busy = false;
  let menu = null;
  let menuFor = null;
  let active = -1;

  function closeMenu() {
    menu?.remove();
    menu = null;
    menuFor = null;
    active = -1;
  }

  const hintOf = (el) =>
    `${el.name} ${el.id} ${el.placeholder || ""} ${el.labels?.[0]?.textContent || ""} ${el.getAttribute("aria-label") || ""}`.toLowerCase();

  function kindOf(el) {
    if (!(el instanceof HTMLInputElement) || !visible(el)) return null;
    if (["hidden", "checkbox", "radio", "submit", "button", "file", "range", "color", "image", "reset", "search"].includes(el.type)) return null;
    const ac = acOf(el);
    const hint = hintOf(el);
    if (el.type === "password") return ac === "new-password" || /new|nouveau|confirm|repeat|r[ée]p[ée]t/.test(hint) ? "newpw" : "pw";
    if (ac === "one-time-code" || /\botp\b|totp|2fa|mfa|one.?time|code.?(de.?)?(v[ée]rification|s[ée]curit[ée]|connexion)|verification.?code/.test(hint)) return "otp";
    if (ac.startsWith("cc-") || /card.?num|num[ée]ro.*carte|cardnumber|ccnum|card.?holder|titulaire|name.?on.?card|cvc|cvv|csc|cryptogramme|exp.?date|expir/.test(hint)) return "card";
    const f = findFields();
    if (f.user === el) return "user";
    const inLogin = el.form && el.form.querySelector('input[type="password"]');
    if (textLike(el) && inLogin && (el.type === "email" || ac === "username" || ac === "email" || /user|login|mail|ident|pseudo|compte|account/.test(hint))) return "user";
    if (/given|family|first.?name|last.?name|pr[ée]nom|\bnom\b|full.?name|address|adresse|street|rue|zip|postal|city|ville|country|pays|phone|t[ée]l[ée]phone|mobile|company|soci[ée]t[ée]|birth|naissance/.test(hint) ||
        ["name", "given-name", "family-name", "tel", "street-address", "address-line1", "address-line2", "postal-code", "address-level1", "address-level2", "country", "country-name", "organization", "bday"].includes(ac) || el.type === "tel") return "identity";
    if (el.type === "email" || ac === "email" || ac === "username" || /user|login|mail|ident|pseudo/.test(hint)) return "user";
    return null;
  }

  function item(title, sub, onPick) {
    const b = document.createElement("button");
    b.type = "button";
    const t = document.createElement("b");
    t.textContent = title;
    b.append(t);
    if (sub) {
      const u = document.createElement("span");
      u.textContent = sub;
      b.append(u);
    }
    b.addEventListener("mousedown", (e) => {
      e.preventDefault();
      e.stopPropagation();
      const target = menuFor;
      closeMenu();
      onPick(target);
    });
    return b;
  }

  // Ne remplir que le formulaire du champ choisi (pas toute la page).
  const scopeOf = (el) => el?.form || el?.closest?.("fieldset, [role=form], section, main") || document;

  async function itemsFor(el, kind) {
    const out = [];
    if (kind === "user" || kind === "pw" || kind === "newpw" || kind === "otp") {
      if (!cache || cache.locked || cache.error) cache = await send({ type: "logins" });
      if (cache.never) return [];
      if (cache.locked) return [lockedItem()];
      if (cache.error) return [];
      const logins = cache.logins || [];
      // Site inconnu qui ressemble à un site du coffre : avertir avant toute saisie.
      if (cache.lookalike && (kind === "pw" || kind === "user")) out.push(warnItem(cache.lookalike));
      if (kind === "otp") {
        for (const l of logins.filter((l) => l.has_totp))
          out.push(item(`🔢 Code 2FA · ${l.title}`, l.username, async (t) => {
            const c = await send({ type: "fill", id: l.id });
            if (c.totp) setValue(t, c.totp);
          }));
        return out;
      }
      for (const l of logins)
        out.push(item(l.has_passkey ? `🔐 ${l.title}` : l.title, (l.username || "(sans identifiant)") + (l.has_passkey ? " · clé d'accès disponible" : ""), async (t) => {
          const f = findFields();
          if (kind === "user" && f.user !== t) f.user = t;
          await fill(l.id, f);
        }));
      if (kind === "newpw" || (kind === "pw" && !logins.length))
        out.push(item("🎲 Générer un mot de passe fort", "Rempli ici et dans le champ de confirmation", async (t) => {
          const r = await send({ type: "generate", ...rulesOf(t) });
          if (!r.password) return;
          const all = [...document.querySelectorAll('input[type="password"]')].filter(visible);
          const targets = kind === "newpw" ? all.filter((i) => kindOf(i) === "newpw" || i === t) : [t];
          for (const i of targets.length ? targets : [t]) setValue(i, r.password);
        }));
      // Inscription : proposer une adresse e-mail jetable (alias) pour ce site.
      if (kind === "user" && cache.alias && !logins.length && (el.type === "email" || /mail/.test(hintOf(el))))
        out.push(item("✉️ Créer un alias e-mail pour ce site", "Ta vraie adresse reste cachée (SimpleLogin / addy.io)", async (t) => {
          const r = await send({ type: "alias" });
          if (r.alias) { setValue(t, r.alias); toast(`Alias créé : ${r.alias}`); } else toast(r.error || "Alias impossible");
        }));
      const saveIt = saveTypedItem(logins);
      if (saveIt) out.push(saveIt);
      if (out.length) out.push(neverItem());
      return out;
    }
    if (kind === "identity" || (kind === "user" && !el.form?.querySelector('input[type="password"]'))) {
      const r = await send({ type: "identities" });
      if (r.locked) return [lockedItem()];
      for (const i of r.identities || [])
        out.push(item(`🪪 ${i.title}`, [i.name, i.email].filter(Boolean).join(" · "), async () => {
          const id = await send({ type: "identity", id: i.id });
          if (!id.error) fillIdentity(id, scopeOf(el));
        }));
      return out;
    }
    if (kind === "card") {
      const r = await send({ type: "cards" });
      if (r.locked) return [lockedItem()];
      for (const c of r.cards || [])
        out.push(item(`💳 ${c.title}`, [c.holder, c.last4 && `•••• ${c.last4}`].filter(Boolean).join(" · "), async () => {
          const card = await send({ type: "card", id: c.id });
          if (!card.error) fillCard(card, scopeOf(el));
        }));
      return out;
    }
    return out;
  }

  // Coffre verrouillé : un clic affiche la fenêtre de déverrouillage de l'app
  // (Windows Hello se lance tout seul), puis le menu revient dès que c'est fait.
  function lockedItem() {
    return item("🔒 Coffre-fort est verrouillé", "Cliquer pour déverrouiller", async (t) => {
      cache = null;
      const r = await send({ type: "unlock" });
      if (r.error) return;
      for (let i = 0; i < 60; i++) {
        await new Promise((res) => setTimeout(res, 1000));
        const st = await send({ type: "status" });
        if (st.error || st.locked) continue;
        if (t && document.contains(t)) { t.focus(); openFor(t); }
        return;
      }
    });
  }

  // Contraintes du champ : attribut passwordrules, longueurs minimale et maximale.
  function rulesOf(el) {
    const out = {};
    const pr = el?.getAttribute?.("passwordrules");
    if (pr) out.rules = pr;
    if (el?.maxLength > 0 && el.maxLength < 200) out.maxlength = el.maxLength;
    if (el?.minLength > 0) out.minlength = el.minLength;
    return out;
  }

  function warnItem(real) {
    const b = item(`⚠️ Ce site n'est pas ${real}`, `Il lui ressemble : vérifie l'adresse avant de taper un mot de passe`, () => {});
    b.classList.add("cf-warn");
    return b;
  }

  // Petit message discret en bas de la page.
  function toast(text) {
    const t = document.createElement("div");
    t.className = "coffre-fort-toast";
    t.textContent = `🛡 ${text}`;
    document.body.append(t);
    setTimeout(() => t.remove(), 3500);
  }

  // Compte tapé à la main et pas encore dans le coffre : l'enregistrer d'ici.
  function saveTypedItem(logins) {
    const f = findFields();
    const password = f.pw?.value;
    const username = f.user && f.user.type !== "password" ? f.user.value : "";
    if (!password || logins.some((l) => l.username && l.username === username)) return null;
    return item("＋ Enregistrer ce compte dans Coffre-fort", username || "(sans identifiant)", async () => {
      const r = await send({ type: "captured", username, password });
      if (r.status !== "new" && r.status !== "update") return toast("Déjà enregistré");
      const s = await send({ type: "save" });
      toast(s.error ? s.error : s.locked ? "Coffre verrouillé : rien n'a été enregistré" : "Enregistré dans Coffre-fort ✓");
      cache = null;
    });
  }

  function neverItem() {
    const b = item("🚫 Ne jamais proposer sur ce site", "", async () => {
      const r = await send({ type: "never" });
      if (r.ok) { cache = { never: true, logins: [] }; document.getElementById("coffre-fort-save")?.remove(); }
    });
    b.classList.add("cf-never");
    return b;
  }

  async function openFor(el) {
    if (!el || dismissed.has(el) || (menu && menuFor === el)) return;
    const kind = kindOf(el);
    if (!kind || cache?.never) return;
    hideNative(el);
    const items = await itemsFor(el, kind);
    if (document.activeElement !== el || !items.length) return;
    closeMenu();
    menu = document.createElement("div");
    menu.className = "coffre-fort-menu";
    const head = document.createElement("div");
    head.className = "coffre-fort-head";
    head.textContent = "Coffre-fort";
    menu.append(head, ...items);
    const r = el.getBoundingClientRect();
    menu.style.top = `${window.scrollY + r.bottom + 4}px`;
    menu.style.left = `${window.scrollX + r.left}px`;
    menu.style.minWidth = `${Math.max(240, r.width)}px`;
    document.body.append(menu);
    menuFor = el;
  }

  document.addEventListener("focusin", (e) => openFor(e.target), true);
  document.addEventListener("mousedown", (e) => {
    if (menu && !menu.contains(e.target) && e.target !== menuFor) closeMenu();
  }, true);
  document.addEventListener("click", (e) => {
    if (e.target instanceof HTMLInputElement && e.target === document.activeElement && !menu) {
      dismissed.delete(e.target);
      openFor(e.target);
    }
  }, true);
  document.addEventListener("focusout", (e) => {
    if (e.target === menuFor) setTimeout(() => { if (document.activeElement !== menuFor) closeMenu(); }, 150);
    if (e.target instanceof HTMLInputElement) dismissed.delete(e.target);
  }, true);
  document.addEventListener("keydown", (e) => {
    if (!menu || e.target !== menuFor) return;
    const buttons = [...menu.querySelectorAll("button")];
    if (e.key === "Escape") {
      dismissed.add(menuFor);
      closeMenu();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      active = (active + (e.key === "ArrowDown" ? 1 : -1) + buttons.length) % buttons.length;
      buttons.forEach((b, i) => b.classList.toggle("cf-active", i === active));
    } else if (e.key === "Enter" && active >= 0) {
      e.preventDefault();
      e.stopPropagation();
      buttons[active].dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    }
  }, true);
  // L'utilisateur tape : le menu s'efface.
  document.addEventListener("input", (e) => {
    if (e.isTrusted && e.target === menuFor) closeMenu();
  }, true);

  async function scan() {
    if (busy) return;
    const fields = findFields();
    const anchor = fields.pw || fields.user;
    if (!anchor || filled.has(anchor)) return;
    busy = true;
    try {
      if (!cache || cache.locked) cache = await send({ type: "logins" });
      const logins = cache.logins || [];
      if (cache.never || cache.error || cache.locked || !logins.length) return;
      // Formulaire en plusieurs étapes : le compte choisi à l'étape
      // « identifiant » remplit tout seul le mot de passe qui apparaît ensuite.
      if (fields.pw && !fields.pw.value) {
        const c = await send({ type: "continue" });
        if (c?.id && logins.some((l) => l.id === c.id)) {
          await fill(c.id, fields);
          return;
        }
      }
      // Ne jamais écraser ce que l'utilisateur a déjà tapé.
      const empty = (!fields.pw || !fields.pw.value) && (!fields.user || !fields.user.value);
      if (cache.autofill && logins.length === 1 && empty) {
        await fill(logins[0].id, fields);
      } else {
        for (const el of [fields.user, fields.pw]) {
          if (!el || decorated.has(el)) continue;
          decorated.add(el);
          el.classList.add("coffre-fort-field");
        }
        if (document.activeElement === fields.user || document.activeElement === fields.pw) openFor(document.activeElement);
      }
    } finally {
      busy = false;
    }
  }

  // --- Proposition d'enregistrement ---------------------------------------
  // On capture identifiant + mot de passe au moment de la soumission.
  let lastCapture = 0;
  // Formulaire de changement de mot de passe : ancien + nouveau (+ confirmation).
  function newPassword() {
    const pws = [...document.querySelectorAll('input[type="password"]')].filter((i) => visible(i) && i.value);
    const marked = pws.filter((i) => kindOf(i) === "newpw");
    if (marked.length) return marked[0].value;
    if (pws.length >= 3 && pws[1].value === pws[2].value && pws[0].value !== pws[1].value) return pws[1].value;
    return null;
  }
  function capture() {
    if (cache?.never) return;
    const f = findFields();
    const fresh = newPassword();
    const password = fresh || f.pw?.value;
    if (!password || Date.now() - lastCapture < 1500) return;
    lastCapture = Date.now();
    const user = f.user && f.user.type !== "password" ? f.user.value : "";
    send({ type: "captured", username: user || "", password, change: !!fresh }).then((r) => {
      // Si la page ne change pas (application d'une seule page), on propose ici.
      if (r?.status === "new" || r?.status === "update")
        setTimeout(() => send({ type: "pending" }).then((p) => p?.host && showSaveBar(p)), 2000); // dans le cadre où l'on a soumis
    });
  }
  document.addEventListener("submit", capture, true);
  document.addEventListener(
    "click",
    (e) => {
      if (e.target.closest?.("#coffre-fort-save, .coffre-fort-menu")) return;
      const b = e.target.closest?.('button, input[type="submit"]');
      const submits = b && (b.type === "submit" || (b.tagName === "BUTTON" && !b.getAttribute("type")));
      if (submits && [...document.querySelectorAll('input[type="password"]')].some((i) => i.value)) capture();
    },
    true,
  );
  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key === "Enter" && e.target instanceof HTMLInputElement && [...document.querySelectorAll('input[type="password"]')].some((i) => i.value)) capture();
    },
    true,
  );

  function showSaveBar(p) {
    if (document.getElementById("coffre-fort-save")) return;
    const bar = document.createElement("div");
    bar.id = "coffre-fort-save";
    const txt = document.createElement("span");
    txt.textContent = p.status === "update"
      ? `Mettre à jour le mot de passe de ${p.username || p.host} dans Coffre-fort ?`
      : `Enregistrer ${p.username ? `« ${p.username} »` : "cet identifiant"} pour ${p.host} dans Coffre-fort ?`;
    const yes = document.createElement("button");
    yes.textContent = p.status === "update" ? "Mettre à jour" : "Enregistrer";
    yes.className = "cf-primary";
    const no = document.createElement("button");
    no.textContent = "Pas maintenant";
    const never = document.createElement("button");
    never.textContent = "Jamais pour ce site";
    never.className = "cf-link";
    never.addEventListener("click", async () => {
      await send({ type: "never" });
      cache = { never: true, logins: [] };
      bar.remove();
    });
    yes.addEventListener("click", async () => {
      const r = await send({ type: "save" });
      txt.textContent = r.error ? r.error : r.locked ? "Coffre verrouillé : rien n'a été enregistré." : "Enregistré dans Coffre-fort ✓";
      yes.remove();
      never.remove();
      no.textContent = "Fermer";
      cache = null;
      setTimeout(() => bar.remove(), 2500);
    });
    no.addEventListener("click", () => {
      send({ type: "dismiss" });
      bar.remove();
    });
    bar.append(txt, yes, no, never);
    document.body.append(bar);
  }
  if (window.top === window) send({ type: "pending" }).then((p) => p?.host && showSaveBar(p));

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
