<script>
  import { loc } from "./i18n.js";
  import { onMount } from "svelte";
  import { call, strengthLabel } from "../api.svelte.js";
  import { avatarColor, initial } from "./kinds.js";
  let { onOpen } = $props();
  let r = $state(null);
  let tab = $state("all");
  let breaches = $state(null), checking = $state(false), breachErr = $state("");
  async function merge(group) {
    await call("merge_duplicates", { ids: group.map((d) => d.id) });
    r = await call("run_audit");
  }
  async function checkBreaches() {
    checking = true; breachErr = "";
    try { breaches = await call("check_breaches"); } catch (e) { breachErr = e; } finally { checking = false; }
  }
  let emails = $state(null), checkingMail = $state(false), mailErr = $state(""), keySet = $state(false);
  async function checkEmails() {
    checkingMail = true; mailErr = "";
    try { emails = await call("check_email_breaches"); } catch (e) { mailErr = e; } finally { checkingMail = false; }
  }
  onMount(async () => {
    r = await call("run_audit");
    try { keySet = (await call("get_settings")).hibp_key_set; } catch {}
  });

  const color = (s) => (s >= 80 ? "var(--ok)" : s >= 50 ? "var(--warn)" : "var(--danger)");
  const verdict = (s) => (s >= 90 ? "Excellent" : s >= 75 ? "Bon" : s >= 50 ? "Moyen" : "À améliorer");
  const R = 54, C = 2 * Math.PI * R;
  const shown = $derived(
    !r ? [] : tab === "all" ? r.issues : r.issues.filter((i) => i.kinds.includes(tab) || (tab === "ancien" && i.kinds.includes("expiré"))),
  );
</script>

<h2>Centre de sécurité</h2>
{#if r}
  <div class="hero card">
    <svg viewBox="0 0 128 128" width="140" height="140">
      <circle cx="64" cy="64" r={R} fill="none" stroke="var(--bg3)" stroke-width="12" />
      <circle cx="64" cy="64" r={R} fill="none" stroke={color(r.score)} stroke-width="12" stroke-linecap="round"
        stroke-dasharray={C} stroke-dashoffset={C * (1 - r.score / 100)} transform="rotate(-90 64 64)" />
      <text x="64" y="62" text-anchor="middle" font-size="30" font-weight="700" fill="var(--text)">{r.score}</text>
      <text x="64" y="84" text-anchor="middle" font-size="11" fill="var(--muted)">sur 100</text>
    </svg>
    <div>
      <div class="verdict" style="color:{color(r.score)}">{verdict(r.score)}</div>
      <p class="muted">{r.total} mot{r.total > 1 ? "s" : ""} de passe analysé{r.total > 1 ? "s" : ""}. Corrige d'abord les mots de passe réutilisés : une seule fuite suffit à ouvrir tous les comptes qui le partagent.</p>
    </div>
  </div>

  <div class="grid">
    {#each [["all", "Tous les problèmes", r.issues.length], ["réutilisé", "Réutilisés", r.reused], ["faible", "Faibles", r.weak], ["ancien", "Anciens ou expirés", r.old]] as [k, l, n]}
      <button class="card stat" class:on={tab === k} onclick={() => (tab = k)}>
        <div class="n" style="color:{n ? (k === 'ancien' ? 'var(--warn)' : 'var(--danger)') : 'var(--ok)'}">{n}</div>
        <div class="muted">{l}</div>
      </button>
    {/each}
    <div class="card stat"><div class="n">{r.no_2fa}</div><div class="muted">Sans code 2FA enregistré</div></div>
  </div>

  {#if r.duplicates.length}
    <h3>Doublons ({r.duplicates.length})</h3>
    {#each r.duplicates as g}
      <div class="card dup">
        <div class="grow">
          {#each g as d}<div><button class="ghost lnk" onclick={() => onOpen(d.id)}>{d.title}</button> <span class="muted">{d.username}</span></div>{/each}
        </div>
        <button onclick={() => merge(g)} title="Garde la plus récente, y ajoute les adresses, tags et notes des autres, et met les autres à la corbeille">Fusionner</button>
      </div>
    {/each}
  {/if}

  <h3>Fuites de données</h3>
  <div class="card breach">
    <p class="muted">Compare tes mots de passe aux bases de mots de passe piratés de Have I Been Pwned. Seuls les 5 premiers caractères d'une empreinte de chaque mot de passe sont envoyés : le mot de passe lui-même ne quitte jamais ton appareil. La vérification se refait toute seule une fois par semaine et te prévient en cas de nouvelle fuite.</p>
    <button class="primary" onclick={checkBreaches} disabled={checking}>{checking ? "Vérification…" : "Vérifier les fuites"}</button>
    {#if breachErr}<div class="error">{breachErr}</div>{/if}
    {#if breaches}
      {#if breaches.length === 0}
        <p style="color:var(--ok)">✅ Aucun de tes mots de passe n'apparaît dans une fuite connue.</p>
      {:else}
        <p style="color:var(--danger)">⚠️ {breaches.length} mot(s) de passe trouvé(s) dans des fuites : change-les en priorité.</p>
        {#each breaches as b}
          <button class="issue" onclick={() => onOpen(b.id)}>
            <span class="av" style="background:{avatarColor(b.title)}">{initial(b.title)}</span>
            <span class="grow">{b.title}</span>
            <span class="tag" style="color:var(--danger)">vu {b.count.toLocaleString(loc())} fois</span>
          </button>
        {/each}
      {/if}
    {/if}
  </div>

  <h3>Adresses e-mail piratées</h3>
  <div class="card breach">
    <p class="muted">Vérifie si les adresses e-mail de tes identifiants et identités apparaissent dans des fuites de sites. Les adresses (jamais les mots de passe) sont envoyées à {keySet ? "Have I Been Pwned, avec ta clé API" : "XposedOrNot, un service gratuit (25 adresses par heure)"}.</p>
    <button class="primary" onclick={checkEmails} disabled={checkingMail}>{checkingMail ? "Vérification…" : "Vérifier mes adresses e-mail"}</button>
    {#if mailErr}<div class="error">{mailErr}</div>{/if}
    {#if emails}
      {#if emails.length === 0}<p class="muted">Aucune adresse e-mail trouvée dans le coffre.</p>{/if}
      {#each emails as m}
        <div class="mail">
          <div class="row"><b class="grow">{m.email}</b>
            {#if m.breaches.length}<span class="tag" style="color:var(--danger)">{m.breaches.length} fuite{m.breaches.length > 1 ? "s" : ""}</span>
            {:else}<span class="tag" style="color:var(--ok)">aucune fuite</span>{/if}
          </div>
          {#each m.breaches as b}
            <div class="small muted">• {b.title}{b.date ? ` (${b.date.slice(0, 4)})` : ""}{b.data.length ? ` : ${b.data.join(", ")}` : ""}</div>
          {/each}
        </div>
      {/each}
    {/if}
  </div>

  <h3>À corriger</h3>
  {#each shown as i}
    <button class="issue" onclick={() => onOpen(i.id)}>
      <span class="av" style="background:{avatarColor(i.title)}">{initial(i.title)}</span>
      <span class="grow">{i.title}</span>
      {#each i.kinds as k}<span class="tag">{k}</span>{/each}
      <span class="muted">{strengthLabel[i.strength]}</span>
    </button>
  {:else}
    <p class="muted">Rien à signaler ici. 👍</p>
  {/each}
{/if}

<style>
  .mail { border-top: 1px solid var(--line); padding: 8px 0; }
  .hero { display: flex; gap: 24px; align-items: center; max-width: 820px; margin-bottom: 14px; }
  .verdict { font-size: 22px; font-weight: 700; }
  .hero p { line-height: 1.5; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; max-width: 820px; }
  .stat { text-align: center; padding: 14px; cursor: pointer; }
  .stat.on { border-color: var(--accent); }
  .n { font-size: 28px; font-weight: 700; }
  .dup { display: flex; gap: 10px; align-items: center; max-width: 820px; box-sizing: border-box; margin-bottom: 8px; padding: 10px 14px; }
  .lnk { padding: 2px 0; color: var(--accent); }
  .breach { max-width: 820px; box-sizing: border-box; }
  .breach p { line-height: 1.5; margin-top: 0; }
  .issue { width: 100%; max-width: 820px; display: flex; gap: 10px; align-items: center; text-align: left; margin-bottom: 6px; background: var(--bg2); }
  .av { width: 28px; height: 28px; border-radius: 7px; display: grid; place-items: center; color: #fff; font-weight: 700; font-size: 13px; }
  @media (max-width: 600px) { .hero { flex-direction: column; text-align: center; } }
</style>
