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
