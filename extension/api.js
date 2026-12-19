// Communication avec l'application de bureau (127.0.0.1 uniquement).
const BASE = "http://127.0.0.1:47863";

export async function getToken() {
  const { token } = await chrome.storage.local.get("token");
  return token || "";
}

export async function api(path, body = {}) {
  const token = await getToken();
  if (!token) throw new Error("Extension non appairée : ouvre les options et colle le jeton.");
  let r;
  try {
    r = await fetch(BASE + path, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: "Bearer " + token },
      body: JSON.stringify(body),
    });
  } catch {
    throw new Error("Application Coffre-fort introuvable : lance-la sur cet ordinateur.");
  }
  const data = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(data.error || "Erreur " + r.status);
  return data;
}
