<script>
  // Bandeau affiché quand une mise à jour a été téléchargée en arrière-plan.
  import { pending, applyUpdate } from "./updates.svelte.js";
  let hidden = $state("");
</script>

{#if pending.version && hidden !== pending.version}
  <div class="maj" role="status">
    <span class="grow">
      {#if pending.mode === "portable"}
        Coffre-fort {pending.version} est installée et sera utilisée au prochain démarrage.
      {:else if pending.mode === "android"}
        Coffre-fort {pending.version} est prête à être installée.
      {:else}
        Coffre-fort {pending.version} est prête : redémarre pour l'installer.
      {/if}
    </span>
    <button class="primary" disabled={!!pending.busy} onclick={applyUpdate}>
      {pending.busy || (pending.mode === "android" ? "Installer" : "Redémarrer maintenant")}
    </button>
    <button class="ghost" aria-label="Plus tard" title="Plus tard" onclick={() => (hidden = pending.version)}>✕</button>
  </div>
{/if}

<style>
  .maj {
    position: fixed; bottom: 16px; left: 50%; transform: translateX(-50%); z-index: 90;
    display: flex; align-items: center; gap: 10px; max-width: min(640px, 94vw);
    background: var(--bg3); border: 1px solid var(--accent, var(--line)); border-radius: 14px;
    padding: 10px 12px 10px 16px; box-shadow: 0 6px 24px #0008; font-size: 14px;
  }
  .grow { flex: 1; line-height: 1.4; }
  .ghost { background: none; border: none; padding: 4px 8px; }
</style>
