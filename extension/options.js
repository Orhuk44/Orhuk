import { api, getToken } from "./api.js";

const input = document.getElementById("token");
const state = document.getElementById("state");

getToken().then((t) => (input.value = t));

document.getElementById("save").addEventListener("click", async () => {
  await chrome.storage.local.set({ token: input.value.trim() });
  try {
    const r = await api("/status");
    state.textContent = r.locked ? "Appairé ✓ (coffre verrouillé)" : "Appairé ✓";
  } catch (e) {
    state.textContent = e.message;
  }
});

const auto = document.getElementById("autofill");
chrome.storage.local.get("autofill").then(({ autofill = true }) => (auto.checked = autofill));
auto.addEventListener("change", () => chrome.storage.local.set({ autofill: auto.checked }));
const offer = document.getElementById("offerSave");
chrome.storage.local.get("offerSave").then(({ offerSave = true }) => (offer.checked = offerSave));
offer.addEventListener("change", () => chrome.storage.local.set({ offerSave: offer.checked }));
const pks = document.getElementById("passkeys");
chrome.storage.local.get("passkeys").then(({ passkeys = true }) => (pks.checked = passkeys));
pks.addEventListener("change", () => chrome.storage.local.set({ passkeys: pks.checked }));
const ct = document.getElementById("copyTotp");
chrome.storage.local.get("copyTotp").then(({ copyTotp = true }) => (ct.checked = copyTotp));
ct.addEventListener("change", () => chrome.storage.local.set({ copyTotp: ct.checked }));
const rb = document.getElementById("replaceBrowser");
chrome.storage.local.get("replaceBrowser").then(({ replaceBrowser = true }) => (rb.checked = replaceBrowser));
rb.addEventListener("change", () => chrome.storage.local.set({ replaceBrowser: rb.checked }));

const neverBox = document.getElementById("never");
async function showNever() {
  const { neverSites = [] } = await chrome.storage.local.get("neverSites");
  neverBox.replaceChildren();
  if (!neverSites.length) {
    const p = document.createElement("p");
    p.className = "muted";
    p.textContent = "Aucun pour l'instant.";
    neverBox.append(p);
  }
  for (const h of neverSites) {
    const row = document.createElement("div");
    row.className = "item";
    const t = document.createElement("span");
    t.className = "grow";
    t.textContent = h;
    const b = document.createElement("button");
    b.textContent = "Retirer";
    b.addEventListener("click", async () => {
      const { neverSites: cur = [] } = await chrome.storage.local.get("neverSites");
      await chrome.storage.local.set({ neverSites: cur.filter((x) => x !== h) });
      showNever();
    });
    row.append(t, b);
    neverBox.append(row);
  }
}
showNever();
