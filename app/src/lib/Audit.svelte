<script>
  import { onMount } from "svelte";
  import { call, strengthLabel } from "../api.svelte.js";
  import { avatarColor, initial } from "./kinds.js";
  let { onOpen } = $props();
  let r = $state(null);
  let tab = $state("all");
  onMount(async () => (r = await call("run_audit")));

  const color = (s) => (s >= 80 ? "var(--ok)" : s >= 50 ? "var(--warn)" : "var(--danger)");
  const verdict = (s) => (s >= 90 ? "Excellent" : s >= 75 ? "Bon" : s >= 50 ? "Moyen" : "À améliorer");
  const R = 54, C = 2 * Math.PI * R;
  const shown = $derived(
    !r ? [] : tab === "all" ? r.issues : r.issues.filter((i) => i.kinds.includes(tab)),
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
    {#each [["all", "Tous les problèmes", r.issues.length], ["réutilisé", "Réutilisés", r.reused], ["faible", "Faibles", r.weak], ["ancien", "Plus d'un an", r.old]] as [k, l, n]}
      <button class="card stat" class:on={tab === k} onclick={() => (tab = k)}>
        <div class="n" style="color:{n ? (k === 'ancien' ? 'var(--warn)' : 'var(--danger)') : 'var(--ok)'}">{n}</div>
        <div class="muted">{l}</div>
      </button>
    {/each}
    <div class="card stat"><div class="n">{r.no_2fa}</div><div class="muted">Sans code 2FA enregistré</div></div>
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
  .hero { display: flex; gap: 24px; align-items: center; max-width: 820px; margin-bottom: 14px; }
  .verdict { font-size: 22px; font-weight: 700; }
  .hero p { line-height: 1.5; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; max-width: 820px; }
  .stat { text-align: center; padding: 14px; cursor: pointer; }
  .stat.on { border-color: var(--accent); }
  .n { font-size: 28px; font-weight: 700; }
  .issue { width: 100%; max-width: 820px; display: flex; gap: 10px; align-items: center; text-align: left; margin-bottom: 6px; background: var(--bg2); }
  .av { width: 28px; height: 28px; border-radius: 7px; display: grid; place-items: center; color: #fff; font-weight: 700; font-size: 13px; }
  @media (max-width: 600px) { .hero { flex-direction: column; text-align: center; } }
</style>
