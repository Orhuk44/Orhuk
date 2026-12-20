<script>
  import { loc } from "./i18n.js";
  import { onMount } from "svelte";
  import { call, strengthLabel, notify } from "../api.svelte.js";
  import Logo from "./Logo.svelte";
  import { trap } from "./a11y.js";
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
  // Sites qui proposent la 2FA alors qu'elle n'est pas enregistrée (2fa.directory).
  let tfa = $state(null), checkingTfa = $state(false), tfaErr = $state("");
  async function checkTfa() {
    checkingTfa = true; tfaErr = "";
    try { tfa = await call("tfa_missing"); } catch (e) { tfaErr = e; } finally { checkingTfa = false; }
  }
  let emails = $state(null), checkingMail = $state(false), mailErr = $state(""), keySet = $state(false);
  async function checkEmails() {
    checkingMail = true; mailErr = "";
    try { emails = await call("check_email_breaches"); } catch (e) { mailErr = e; } finally { checkingMail = false; }
  }
  // Adresse des sites (pour les logos).
  let urls = $state({});
  let shownScore = $state(0);
  onMount(async () => {
    r = await call("run_audit");
    requestAnimationFrame(() => (shownScore = r.score));
    try { const l = await call("list_entries", { kind: "all" }); urls = Object.fromEntries(l.entries.map((e) => [e.id, e.url])); } catch {}
    try { keySet = (await call("get_settings")).hibp_key_set; } catch {}
  });

  const color = (s) => (s >= 80 ? "var(--ok)" : s >= 50 ? "var(--warn)" : "var(--danger)");
  const verdict = (s) => (s >= 90 ? "Excellent" : s >= 75 ? "Bon" : s >= 50 ? "Moyen" : "À améliorer");
  const R = 54, C = 2 * Math.PI * R;

  // Corriger en 1 clic : nouveau mot de passe copié + page du site ouverte,
  // puis enregistrement quand l'utilisateur confirme l'avoir changé.
  let fix = $state(null); // { id, title, password, opened, show, busy }
  async function startFix(id, title) {
    try {
      const f = await call("fix_begin", { id });
      fix = { id, title, ...f, show: false, busy: false };
    } catch (e) { notify(e, "error"); }
  }
  async function commitFix() {
    fix.busy = true;
    try {
      const fixed = fix.id;
      await call("fix_commit", { id: fixed, password: fix.password });
      notify(`Mot de passe de « ${fix.title} » mis à jour`);
      fix = null;
      r = await call("run_audit");
      shownScore = r.score;
      if (breaches) breaches = breaches.filter((b) => b.id !== fixed);
    } catch (e) { notify(e, "error"); if (fix) fix.busy = false; }
  }
  const KIND_INFO = {
    "réutilisé": ["Réutilisé", "var(--danger)"],
    "faible": ["Faible", "var(--danger)"],
    "ancien": ["Ancien", "var(--warn)"],
    "expiré": ["Expiré", "var(--warn)"],
  };
  const PRIO = { "réutilisé": 0, "faible": 1, "expiré": 2, "ancien": 3 };
  const prio = (i) => Math.min(...i.kinds.map((k) => PRIO[k] ?? 9));
  const shown = $derived(
    (!r ? [] : tab === "all" ? r.issues : r.issues.filter((i) => i.kinds.includes(tab) || (tab === "ancien" && i.kinds.includes("expiré")))).slice().sort((a, b) => prio(a) - prio(b)),
  );
  const steps = $derived(!r ? [] : [
    r.reused && { n: r.reused, t: "mot(s) de passe réutilisé(s) à remplacer", k: "réutilisé", c: "var(--danger)" },
    r.weak && { n: r.weak, t: "mot(s) de passe faible(s) à renforcer", k: "faible", c: "var(--danger)" },
    r.old && { n: r.old, t: "mot(s) de passe ancien(s) ou expiré(s) à renouveler", k: "ancien", c: "var(--warn)" },
    r.no_2fa && { n: r.no_2fa, t: "compte(s) sans code 2FA : active la double authentification sur ces sites quand c'est possible", k: null, c: "var(--muted)" },
  ].filter(Boolean));
</script>

<h2>Centre de sécurité</h2>
{#if fix}
  <div class="modal-bg" role="presentation">
    <div class="modal card" use:trap role="dialog" aria-modal="true" aria-labelledby="fix-t">
      <h3 id="fix-t">🔧 Corriger « {fix.title} »</h3>
      <ol class="fixsteps">
        <li class="done">Un nouveau mot de passe fort a été <b>copié</b>.
          <div class="row pw"><span class="mono grow">{fix.show ? fix.password : "•".repeat(20)}</span><button class="icon ghost" onclick={() => (fix.show = !fix.show)}>{fix.show ? "Masquer" : "Afficher"}</button></div>
        </li>
        <li class:done={fix.opened}>{fix.opened ? "La page de changement de mot de passe du site s'est ouverte." : "Ouvre le site et va dans les réglages du compte, rubrique mot de passe."}</li>
        <li>Saisis l'ancien mot de passe si le site le demande, puis <b>colle le nouveau</b> (Ctrl+V) et valide.</li>
        <li>Reviens ici et enregistre : l'ancien mot de passe reste dans l'historique de l'élément.</li>
      </ol>
      <div class="row" style="justify-content:flex-end;margin-top:14px">
        <button class="ghost" onclick={() => (fix = null)}>Annuler</button>
        <button class="primary" disabled={fix.busy} onclick={commitFix}>C'est fait, enregistrer</button>
      </div>
    </div>
  </div>
{/if}
{#if r}
  <div class="hero card">
    <svg viewBox="0 0 128 128" width="140" height="140">
      <circle cx="64" cy="64" r={R} fill="none" stroke="var(--bg3)" stroke-width="12" />
      <circle cx="64" cy="64" r={R} fill="none" stroke={color(r.score)} stroke-width="12" stroke-linecap="round"
        stroke-dasharray={C} stroke-dashoffset={C * (1 - shownScore / 100)} transform="rotate(-90 64 64)" class="gauge" />
      <text x="64" y="62" text-anchor="middle" font-size="30" font-weight="700" fill="var(--text)">{r.score}</text>
      <text x="64" y="84" text-anchor="middle" font-size="11" fill="var(--muted)">sur 100</text>
    </svg>
    <div>
      <div class="verdict" style="color:{color(r.score)}">{verdict(r.score)}</div>
      <p class="muted">{r.total} mot{r.total > 1 ? "s" : ""} de passe analysé{r.total > 1 ? "s" : ""}. Corrige d'abord les mots de passe réutilisés : une seule fuite suffit à ouvrir tous les comptes qui le partagent.</p>
      {#if steps.length}
        <div class="plan">
          <b>Pour monter ton score :</b>
          {#each steps as st}
            <button class="planstep" onclick={() => st.k && (tab = st.k)} disabled={!st.k}>
              <span class="dot" style="background:{st.c}"></span><b>{st.n}</b> {st.t}
            </button>
          {/each}
        </div>
      {:else}
        <p style="color:var(--ok)">✅ Tout est en ordre. Bravo !</p>
      {/if}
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
          <div class="issue">
            <Logo title={b.title} url={urls[b.id]} small />
            <button class="ghost grow lnk2" onclick={() => onOpen(b.id)}>{b.title}</button>
            <span class="tag" style="color:var(--danger)">vu {b.count.toLocaleString(loc())} fois</span>
            <button class="primary fixbtn" onclick={() => startFix(b.id, b.title)}>🔧 Corriger</button>
          </div>
        {/each}
      {/if}
    {/if}
  </div>

  <h3>Double authentification disponible</h3>
  <div class="card breach">
    <p class="muted">Liste les sites de ton coffre qui proposent un code 2FA (application d'authentification) alors que tu ne l'as pas encore enregistré. Source : la liste publique 2fa.directory, téléchargée une fois par semaine ; rien de ton coffre n'est envoyé.</p>
    <button class="primary" onclick={checkTfa} disabled={checkingTfa}>{checkingTfa ? "Vérification…" : "Chercher les sites compatibles"}</button>
    {#if tfaErr}<div class="error">{tfaErr}</div>{/if}
    {#if tfa}
      {#if tfa.length === 0}
        <p style="color:var(--ok)">✅ Tous tes comptes compatibles ont déjà leur code 2FA.</p>
      {:else}
        <p>🔐 {tfa.length} compte(s) peuvent être mieux protégés : active la 2FA sur le site, puis ajoute la clé dans l'entrée (QR code).</p>
        {#each tfa as t}
          <div class="issue">
            <Logo title={t.title} url={urls[t.id]} small />
            <button class="ghost grow lnk2" onclick={() => onOpen(t.id)}>{t.title}</button>
            {#if t.documentation}<a class="tag" href={t.documentation} target="_blank" rel="noreferrer">Comment l'activer ↗</a>{/if}
          </div>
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
  {#each shown as i (i.id)}
    <div class="issue">
      <Logo title={i.title} url={urls[i.id]} small />
      <button class="ghost grow lnk2" onclick={() => onOpen(i.id)}>{i.title} <span class="muted small">{strengthLabel[i.strength]}</span></button>
      {#each i.kinds as k}<span class="tag" style="color:{KIND_INFO[k]?.[1] ?? 'var(--muted)'};border-color:currentColor">{KIND_INFO[k]?.[0] ?? k}</span>{/each}
      <button class="primary fixbtn" onclick={() => startFix(i.id, i.title)} title="Génère un mot de passe fort, le copie et ouvre la page de changement du site">🔧 Corriger</button>
    </div>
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
  .gauge { transition: stroke-dashoffset 1s cubic-bezier(.3, .8, .3, 1); }
  .plan { display: flex; flex-direction: column; gap: 4px; margin-top: 4px; }
  .planstep { background: transparent; border: none; text-align: left; padding: 3px 0; white-space: normal; display: flex; gap: 8px; align-items: baseline; }
  .planstep:not(:disabled):hover { color: var(--accent); }
  .planstep:disabled { opacity: 1; cursor: default; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; transform: translateY(-1px); }
  .lnk2 { text-align: left; padding: 4px 2px; white-space: normal; }
  .fixbtn { font-size: 12px; padding: 5px 10px; }
  .issue { padding: 6px 10px; border: 1px solid var(--line); border-radius: 10px; }
  .fixsteps { padding-left: 20px; line-height: 1.5; }
  .fixsteps li { margin-bottom: 8px; }
  .fixsteps li.done::marker { color: var(--ok); }
  .pw { background: var(--bg); border: 1px solid var(--line); border-radius: 8px; padding: 4px 4px 4px 10px; margin-top: 6px; }
  .small { font-size: 12px; }
  @media (max-width: 600px) { .hero { flex-direction: column; text-align: center; } }
</style>
