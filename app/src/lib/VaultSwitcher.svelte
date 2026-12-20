<script>
  // Choix du coffre (perso, travail…) et création d'un nouveau coffre.
  import { onMount } from "svelte";
  import { call, notify } from "../api.svelte.js";
  let { onChanged, compact = false } = $props();
  let list = $state(null), open = $state(false), adding = $state(false), name = $state("");

  async function load() { list = await call("vault_list"); }
  onMount(load);

  async function pick(id) {
    open = false;
    if (id === list.current) return;
    // Coffre partagé : ouvert directement avec la clé personnelle du coffre ouvert.
    try { await call("vault_open_with_identity", { id }); notify("Coffre partagé ouvert avec ta clé personnelle"); }
    catch { await call("vault_select", { id }); }
    await load(); onChanged();
  }
  async function add(e) {
    e.preventDefault();
    try { await call("vault_add", { name }); name = ""; adding = false; open = false; await load(); onChanged(); }
    catch (x) { notify(x, "error"); }
  }
  const currentName = $derived(list?.vaults.find((v) => v.id === list.current)?.name ?? "");
</script>

{#if list}
  <div class="sw" class:compact>
    <button class="cur" onclick={(e) => { e.stopPropagation(); open = !open; }}>
      <span>🗄️ {currentName}</span><span class="muted">▾</span>
    </button>
    {#if open}
      <div class="menu" role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
        {#each list.vaults as v}
          <button class:on={v.id === list.current} onclick={() => pick(v.id)}>
            {v.id === list.current ? "✓" : "  "} {v.name} {#if !v.exists}<span class="muted">(à créer)</span>{/if}
          </button>
        {/each}
        {#if adding}
          <form onsubmit={add} class="row" style="padding:6px">
            <!-- svelte-ignore a11y_autofocus -->
            <input bind:value={name} placeholder="Nom du coffre" autofocus />
            <button class="primary">OK</button>
          </form>
        {:else}
          <button onclick={() => (adding = true)}>＋ Nouveau coffre…</button>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<svelte:window onclick={() => (open = false)} />

<style>
  .sw { position: relative; }
  .cur { width: 100%; display: flex; justify-content: space-between; background: var(--bg3); }
  .compact .cur { background: transparent; border-color: var(--line); }
  .menu { position: absolute; left: 0; right: 0; top: calc(100% + 4px); background: var(--bg2); border: 1px solid var(--line); border-radius: 10px; padding: 4px; z-index: 30; box-shadow: 0 10px 30px #0009; }
  .menu > button { display: block; width: 100%; text-align: left; border: none; background: transparent; padding: 8px 10px; white-space: pre; }
  .menu > button:hover, .menu > button.on { background: var(--bg3); }
</style>
