// Catégories d'éléments du coffre.
export const KINDS = {
  login: { icon: "🔑", label: "Connexion", plural: "Connexions" },
  bookmark: { icon: "🔖", label: "Signet", plural: "Signets" },
  identity: { icon: "🪪", label: "Identité", plural: "Identités" },
  card: { icon: "💳", label: "Carte bancaire", plural: "Cartes bancaires" },
  note: { icon: "📝", label: "Note sécurisée", plural: "Notes sécurisées" },
  ssh: { icon: "🗝️", label: "Clé SSH", plural: "Clés SSH" },
  wifi: { icon: "📶", label: "Wi-Fi", plural: "Wi-Fi" },
  license: { icon: "🧾", label: "Licence", plural: "Licences" },
  document: { icon: "🛂", label: "Pièce d'identité", plural: "Pièces d'identité" },
};

// Libellés des deux champs principaux selon la catégorie, et champs proposés d'office.
export const FIELD_LABELS = {
  login: ["Identifiant / e-mail", "Mot de passe"],
  card: ["Titulaire", "Numéro de carte"],
  ssh: ["Utilisateur / hôte", "Clé privée"],
  wifi: ["Nom du réseau (SSID)", "Mot de passe du Wi-Fi"],
  license: ["Titulaire / e-mail", "Clé de licence"],
  document: ["Numéro", ""],
};
export const PRESET_FIELDS = {
  card: [["Expiration (MM/AA)", false], ["Code de sécurité", true]],
  wifi: [["Sécurité (WPA, WEP ou aucune)", false]],
  license: [["Version", false], ["Date d'achat", false]],
  document: [["Type (passeport, carte d'identité, permis…)", false], ["Nom sur le document", false], ["Délivré le", false], ["Expire le", false]],
};
/** Catégories qui utilisent les champs identifiant / mot de passe. */
export const HAS_CREDS = ["login", "card", "ssh", "wifi", "license", "document"];

const PALETTE = ["#5b7cfa", "#e0605e", "#3fb27f", "#d9922e", "#a46ee0", "#2fa7c4", "#d65b9c", "#7f8c4d", "#c46b3c", "#4b8de0"];

export function avatarColor(text = "") {
  let h = 0;
  for (const c of text.toLowerCase()) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return PALETTE[h % PALETTE.length];
}

export function initial(text = "") {
  const t = text.replace(/^(https?:\/\/)?(www\.)?/i, "").trim();
  return (t[0] || "?").toUpperCase();
}

export const IDENTITY_FIELDS = [
  ["civility", "Civilité"],
  ["first_name", "Prénom"],
  ["last_name", "Nom"],
  ["email", "E-mail"],
  ["phone", "Téléphone"],
  ["birth_date", "Date de naissance"],
  ["company", "Société"],
  ["address1", "Adresse"],
  ["address2", "Complément d'adresse"],
  ["postal_code", "Code postal"],
  ["city", "Ville"],
  ["region", "Région"],
  ["country", "Pays"],
];

export const emptyIdentity = () => Object.fromEntries(IDENTITY_FIELDS.map(([k]) => [k, ""]));
