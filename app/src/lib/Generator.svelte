<script>
  import { call, copyText, notify } from "../api.svelte.js";
  import Strength from "./Strength.svelte";

  let mode = $state("password");
  let opts = $state({ length: 20, lowercase: true, uppercase: true, digits: true, symbols: true, avoid_ambiguous: true });
  let popts = $state({ words: 5, separator: "-", capitalize: true, add_number: true });
  let result = $state("");
  import { loc } from "./i18n.js";

  // Historique : chaque mot de passe copié ou créé est gardé 30 jours (chiffré).
  let history = $state([]);
  let showHist = $state(false);
  let revealHist = $state(false);
  async function loadHistory() { try { history = await call("gen_history"); } catch { history = []; } }
  loadHistory();
  async function copyResult() {
    if (await copyText(result, "Copié")) { await call("gen_remember", { password: result }).catch(() => {}); loadHistory(); }
  }
  async function clearHistory() { await call("gen_history_clear"); history = []; notify("Historique effacé"); }
  const when = (ms) => new Date(ms).toLocaleString(loc(), { dateStyle: "short", timeStyle: "short" });

  async function gen() {
    try {
      result = mode === "password"
        ? await call("generate_password", { options: { ...opts, length: Number(opts.length) } })
        : await call("generate_passphrase", { options: { ...popts, words: Number(popts.words) } });
    } catch (e) { notify(e, "error"); }
  }

  $effect(() => {
    mode; JSON.stringify(opts); JSON.stringify(popts);
    gen();
  });
</script>

<h2>Générateur</h2>
<div class="card" style="max-width:620px">
  <div class="row">
    <button class:primary={mode === "password"} onclick={() => (mode = "password")}>Mot de passe</button>
    <button class:primary={mode === "phrase"} onclick={() => (mode = "phrase")}>Phrase de passe</button>
  </div>
  <div class="out mono">{result}</div>
  <Strength password={result} />
  <div class="row" style="margin-top:12px">
    <button class="primary" onclick={copyResult}>Copier</button>
    <button onclick={gen}>🎲 Nouveau</button>
  </div>

  {#if mode === "password"}
    <label for="len">Longueur : {opts.length}</label>
    <input id="len" type="range" min="8" max="64" bind:value={opts.length} />
    {#each [["lowercase", "Minuscules (a-z)"], ["uppercase", "Majuscules (A-Z)"], ["digits", "Chiffres (0-9)"], ["symbols", "Symboles (!@#…)"], ["avoid_ambiguous", "Éviter les caractères ambigus (0 O 1 l I)"]] as [k, l]}
      <label class="row chk"><input type="checkbox" bind:checked={opts[k]} /> {l}</label>
    {/each}
  {:else}
    <label for="w">Nombre de mots : {popts.words}</label>
    <input id="w" type="range" min="3" max="10" bind:value={popts.words} />
    <label for="sep">Séparateur</label>
    <input id="sep" bind:value={popts.separator} maxlength="3" style="width:80px" />
    <label class="row chk"><input type="checkbox" bind:checked={popts.capitalize} /> Majuscule à chaque mot</label>
    <label class="row chk"><input type="checkbox" bind:checked={popts.add_number} /> Ajouter un nombre</label>
  {/if}
</div>

<div class="card" style="max-width:620px;margin-top:14px">
  <div class="row">
    <h3 class="grow" style="margin:0">Mots de passe générés récemment ({history.length})</h3>
    <button class="ghost" onclick={() => (showHist = !showHist)}>{showHist ? "Masquer" : "Afficher"}</button>
  </div>
  <p class="muted small">Chaque mot de passe copié ici, créé dans une entrée ou proposé par l'extension est gardé 30 jours : tu ne perds jamais un mot de passe utilisé sur un site sans l'avoir enregistré.</p>
  {#if showHist}
    {#each history as h}
      <div class="row hist">
        <span class="grow mono">{revealHist ? h.password : "•".repeat(12)}</span>
        <span class="muted small">{h.site ? `${h.site} · ` : ""}{when(h.at)}</span>
        <button class="icon" onclick={() => copyText(h.password, "Copié")}>Copier</button>
      </div>
    {:else}
      <p class="muted">Aucun pour l'instant.</p>
    {/each}
    {#if history.length}
      <div class="row" style="margin-top:8px"><button class="ghost" onclick={() => (revealHist = !revealHist)}>{revealHist ? "Cacher" : "Afficher les mots de passe"}</button><button class="ghost" onclick={clearHistory}>Effacer l'historique</button></div>
    {/if}
  {/if}
</div>

<style>
  .hist { padding: 6px 0; border-bottom: 1px solid var(--line); gap: 10px; }
  .out { font-size: 20px; padding: 18px 4px 6px; min-height: 56px; }
  .chk { color: var(--text); font-size: 14px; margin: 8px 0; }
  .chk input { width: auto; }
  input[type="range"] { padding: 0; border: none; accent-color: var(--accent); }
</style>
