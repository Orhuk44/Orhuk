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
