// Remplissage d'identités et de cartes (mêmes règles que la fenêtre de l'extension).
function fillIdentity(id, root = document) {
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
  for (const el of root.querySelectorAll("input, select")) {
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
function fillCard(card, root = document) {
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
  for (const el of root.querySelectorAll("input, select")) {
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