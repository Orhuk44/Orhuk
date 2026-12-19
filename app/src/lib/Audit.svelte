<script>
  import { onMount } from "svelte";
  import { call, strengthLabel } from "../api.svelte.js";
  let { onOpen } = $props();
  let r = $state(null);
  onMount(async () => (r = await call("run_audit")));
  const color = (s) => (s >= 80 ? "var(--ok)" : s >= 50 ? "var(--warn)" : "var(--danger)");
</script>

<h2>Audit de sécurité</h2>
{#if r}
  <div class="grid">
    <div class="card stat"><div class="n" style="color:{color(r.score)}">{r.score}</div><div class="muted">Score / 100</div></div>
    <div class="card stat"><div class="n">{r.weak}</div><div class="muted">Faibles</div></div>
    <div class="card stat"><div class="n">{r.reused}</div><div class="muted">Réutilisés</div></div>
    <div class="card stat"><div class="n">{r.old}</div><div class="muted">Plus d'un an</div></div>
    <div class="card stat"><div class="n">{r.no_2fa}</div><div class="muted">Sans 2FA enregistrée</div></div>
  </div>
  <h3>À corriger ({r.issues.length})</h3>
  {#each r.issues as i}
    <button class="issue" onclick={() => onOpen(i.id)}>
      <span class="grow">{i.title}</span>
      {#each i.kinds as k}<span class="tag">{k}</span>{/each}
      <span class="muted">{strengthLabel[i.strength]}</span>
    </button>
  {:else}
    <p class="muted">Rien à signaler, bravo.</p>
  {/each}
{/if}

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 10px; max-width: 820px; }
  .stat { text-align: center; padding: 14px; }
  .n { font-size: 28px; font-weight: 700; }
  .issue { width: 100%; max-width: 820px; display: flex; gap: 8px; align-items: center; text-align: left; margin-bottom: 6px; background: var(--bg2); }
</style>
