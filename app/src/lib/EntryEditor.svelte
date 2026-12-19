<script>
  import { onMount } from "svelte";
  import { call, notify } from "../api.svelte.js";
  import Strength from "./Strength.svelte";

  let { id, onSaved, onCancel } = $props();
  let f = $state({ kind: "login", title: "", username: "", password: "", urls: [""], notes: "", tags: [], totp: "", favorite: false, fields: [] });
  let tagText = $state("");
  let show = $state(false);
  let err = $state("");

  onMount(async () => {
    if (id) {
      const e = await call("get_entry", { id });
      f = { ...e, urls: e.urls.length ? e.urls : [""], totp: e.totp ?? "" };
      tagText = e.tags.join(", ");
    }
  });

  async function gen() {
    f.password = await call("generate_password", {
      options: { length: 20, lowercase: true, uppercase: true, digits: true, symbols: true, avoid_ambiguous: true },
    });
    show = true;
  }

  async function save(e) {
    e.preventDefault();
    err = "";
    const input = {
      kind: f.kind,
      title: f.title,
      username: f.kind === "note" ? "" : f.username,
      password: f.kind === "note" ? "" : f.password,
      urls: f.urls.map((u) => u.trim()).filter(Boolean),
      notes: f.notes,
      tags: tagText.split(",").map((t) => t.trim()).filter(Boolean),
      totp: f.totp.trim() || null,
      favorite: f.favorite,
      fields: f.fields.filter((x) => x.name.trim()),
    };
    try {
      const newId = await call("save_entry", { id, input });
      notify(id ? "Entrée modifiée" : "Entrée ajoutée");
      onSaved(newId);
    } catch (x) {
      err = x;
    }
  }
</script>

<form class="wrap" onsubmit={save}>
  <h2>{id ? "Modifier l'entrée" : "Nouvelle entrée"}</h2>
  <div class="row">
    {#each [["login", "🔑 Identifiant"], ["note", "📝 Note"], ["card", "💳 Carte"]] as [k, l]}
      <button type="button" class:primary={f.kind === k} onclick={() => (f.kind = k)}>{l}</button>
    {/each}
  </div>

  <label for="title">Titre *</label>
  <input id="title" bind:value={f.title} required />

  {#if f.kind !== "note"}
    <label for="user">{f.kind === "card" ? "Titulaire" : "Identifiant / e-mail"}</label>
    <input id="user" bind:value={f.username} autocomplete="off" />
    <label for="pass">{f.kind === "card" ? "Numéro de carte" : "Mot de passe"}</label>
    <div class="row">
      <input id="pass" class="grow mono" type={show ? "text" : "password"} bind:value={f.password} autocomplete="off" />
      <button type="button" class="icon" onclick={() => (show = !show)}>{show ? "Masquer" : "Afficher"}</button>
      {#if f.kind === "login"}<button type="button" class="icon" onclick={gen}>🎲 Générer</button>{/if}
    </div>
    {#if f.kind === "login"}<Strength password={f.password} />{/if}
  {/if}

  {#if f.kind === "login"}
    <label for="url0">Sites</label>
    {#each f.urls as _, i}
      <div class="row" style="margin-bottom:6px">
        <input id="url{i}" class="grow" bind:value={f.urls[i]} placeholder="https://exemple.fr" />
        {#if f.urls.length > 1}<button type="button" class="icon ghost" onclick={() => f.urls.splice(i, 1)}>✕</button>{/if}
      </div>
    {/each}
    <button type="button" class="ghost" onclick={() => f.urls.push("")}>+ Ajouter un site</button>

    <label for="totp">Clé 2FA (TOTP) : secret base32 ou lien otpauth://</label>
    <input id="totp" class="mono" bind:value={f.totp} placeholder="JBSWY3DPEHPK3PXP" autocomplete="off" />
  {/if}

  <label for="fields">Champs personnalisés</label>
  {#each f.fields as fld, i}
    <div class="row" style="margin-bottom:6px">
      <input style="width:35%" bind:value={fld.name} placeholder="Nom" />
      <input class="grow" type={fld.hidden ? "password" : "text"} bind:value={fld.value} placeholder="Valeur" />
      <button type="button" class="icon ghost" title="Masquer la valeur" onclick={() => (fld.hidden = !fld.hidden)}>{fld.hidden ? "🙈" : "👁"}</button>
      <button type="button" class="icon ghost" onclick={() => f.fields.splice(i, 1)}>✕</button>
    </div>
  {/each}
  <button id="fields" type="button" class="ghost" onclick={() => f.fields.push({ name: "", value: "", hidden: false })}>+ Ajouter un champ</button>

  <label for="notes">Notes (chiffrées)</label>
  <textarea id="notes" bind:value={f.notes} rows="5"></textarea>

  <label for="tags">Tags (séparés par des virgules)</label>
  <input id="tags" bind:value={tagText} placeholder="perso, banque" />

  <label class="row" style="color:var(--text);margin-top:14px">
    <input type="checkbox" style="width:auto" bind:checked={f.favorite} /> Favori
  </label>

  {#if err}<div class="error">{err}</div>{/if}
  <div class="row" style="margin-top:20px">
    <button class="primary">Enregistrer</button>
    <button type="button" onclick={onCancel}>Annuler</button>
  </div>
</form>

<style>
  .wrap { padding: 22px 26px; max-width: 760px; }
  @media (max-width: 760px) {
    .wrap { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
  }
</style>
