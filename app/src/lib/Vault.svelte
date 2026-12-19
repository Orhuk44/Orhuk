<script>
  import { onMount } from "svelte";
  import { call, notify } from "../api.svelte.js";
  import EntryDetail from "./EntryDetail.svelte";
  import EntryEditor from "./EntryEditor.svelte";
  import Generator from "./Generator.svelte";
  import Audit from "./Audit.svelte";
  import Settings from "./Settings.svelte";

  let { onLock } = $props();

  let view = $state("entries"); // entries | generator | audit | settings
  let filter = $state({ kind: "all", tag: null });
  let query = $state("");
  let list = $state({ entries: [], tags: [], total: 0 });
  let selected = $state(null); // id
  let editing = $state(null); // null | "new" | id
  let menuOpen = $state(false);
  let syncing = $state(false);
  let hasSync = $state(false);

  async function load() {
    try {
      list = await call("list_entries", {
        query,
        tag: filter.tag,
        favorites: filter.kind === "fav",
      });
    } catch (e) {
      onLock();
    }
  }

  async function lock() {
    await call("lock");
    onLock();
  }

  async function sync(silent = false) {
    if (syncing) return;
    syncing = true;
    try {
      let r;
      try {
        r = await call("sync_now", {});
      } catch (e) {
        if (String(e).includes("autre mot de passe")) {
          const p = window.prompt("Mot de passe maître du coffre en ligne :");
          if (!p) throw e;
          r = await call("sync_now", { password: p });
        } else throw e;
      }
      const s = r.stats;
      if (!silent || s.added + s.updated + s.deleted > 0)
        notify(r.created_remote ? "Coffre envoyé sur GitHub" : `Synchronisé (+${s.added} ~${s.updated} −${s.deleted})`);
      await load();
    } catch (e) {
      if (!silent) notify(e, "error");
    } finally {
      syncing = false;
    }
  }

  async function changed() {
    await load();
    if (hasSync) sync(true);
  }

  onMount(async () => {
    await load();
    const s = await call("get_settings");
    hasSync = !!s.sync_repo;
    if (hasSync) sync(true);
  });

  $effect(() => {
    query; filter.kind; filter.tag;
    load();
  });

  function pick(kind, tag = null) {
    filter = { kind, tag };
    view = "entries";
    menuOpen = false;
  }

  function onKey(e) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "l") { e.preventDefault(); lock(); }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") { e.preventDefault(); view = "entries"; editing = "new"; }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") { e.preventDefault(); document.getElementById("search")?.focus(); }
  }

  const kindIcon = { login: "🔑", note: "📝", card: "💳" };
</script>

<svelte:window onkeydown={onKey} />

<div class="layout" class:detail-open={selected || editing} class:menu-open={menuOpen}>
  <nav class="side">
    <div class="brand">🛡️ Coffre-fort</div>
    <button class="nav" class:on={view === "entries" && filter.kind === "all"} onclick={() => pick("all")}>Tous <span>{list.total}</span></button>
    <button class="nav" class:on={view === "entries" && filter.kind === "fav"} onclick={() => pick("fav")}>★ Favoris</button>
    {#if list.tags.length}
      <h3>Tags</h3>
      {#each list.tags as t}
        <button class="nav" class:on={view === "entries" && filter.tag === t} onclick={() => pick("tag", t)}># {t}</button>
      {/each}
    {/if}
    <h3>Outils</h3>
    <button class="nav" class:on={view === "generator"} onclick={() => { view = "generator"; menuOpen = false; }}>🎲 Générateur</button>
    <button class="nav" class:on={view === "audit"} onclick={() => { view = "audit"; menuOpen = false; }}>🩺 Audit de sécurité</button>
    <button class="nav" class:on={view === "settings"} onclick={() => { view = "settings"; menuOpen = false; }}>⚙️ Réglages</button>
    <div class="grow"></div>
    {#if hasSync}
      <button class="nav" onclick={() => sync()} disabled={syncing}>{syncing ? "⟳ Synchro…" : "⟳ Synchroniser"}</button>
    {/if}
    <button class="nav" onclick={lock}>🔒 Verrouiller <span>Ctrl+L</span></button>
  </nav>

  {#if menuOpen}<button class="scrim" aria-label="Fermer le menu" onclick={() => (menuOpen = false)}></button>{/if}

  {#if view === "entries"}
    <section class="list">
      <div class="row toolbar">
        <button class="icon ghost burger" aria-label="Menu" onclick={() => (menuOpen = true)}>☰</button>
        <input id="search" class="grow" placeholder="Rechercher… (Ctrl+F)" bind:value={query} />
        <button class="primary" onclick={() => { editing = "new"; selected = null; }} title="Ctrl+N">+ Ajouter</button>
      </div>
      <div class="items">
        {#each list.entries as e (e.id)}
          <button class="item" class:on={selected === e.id} onclick={() => { selected = e.id; editing = null; }}>
            <span class="ico">{kindIcon[e.kind] ?? "🔑"}</span>
            <span class="grow">
              <div class="t">{e.title}{#if e.favorite} <span style="color:var(--warn)">★</span>{/if}</div>
              <div class="muted s">{e.username || e.url || ""}</div>
            </span>
            {#if e.has_totp}<span class="muted s">2FA</span>{/if}
          </button>
        {:else}
          <div class="muted empty">
            {list.total === 0 ? "Ton coffre est vide. Ajoute une entrée ou importe tes mots de passe dans Réglages." : "Aucun résultat."}
          </div>
        {/each}
      </div>
    </section>
    <section class="detail">
      {#if editing}
        <EntryEditor
          id={editing === "new" ? null : editing}
          onSaved={(id) => { editing = null; selected = id; changed(); }}
          onCancel={() => (editing = null)}
        />
      {:else if selected}
        {#key selected}
          <EntryDetail
            id={selected}
            onEdit={() => (editing = selected)}
            onDeleted={() => { selected = null; changed(); }}
            onBack={() => (selected = null)}
          />
        {/key}
      {:else}
        <div class="center muted">Sélectionne une entrée</div>
      {/if}
    </section>
  {:else}
    <section class="page">
      <button class="icon ghost burger" aria-label="Menu" onclick={() => (menuOpen = true)}>☰</button>
      {#if view === "generator"}<Generator />
      {:else if view === "audit"}<Audit onOpen={(id) => { view = "entries"; filter = { kind: "all", tag: null }; selected = id; }} />
      {:else}<Settings onChanged={async () => { const s = await call("get_settings"); hasSync = !!s.sync_repo; changed(); }} />{/if}
    </section>
  {/if}
</div>

<style>
  .layout { display: grid; grid-template-columns: 220px 340px 1fr; height: 100%; }
  .side { background: var(--bg2); border-right: 1px solid var(--line); padding: 14px 10px; display: flex; flex-direction: column; gap: 2px; overflow-y: auto; }
  .brand { font-weight: 700; font-size: 16px; padding: 4px 10px 14px; }
  .side h3 { margin: 16px 10px 6px; font-size: 11px; }
  .nav { background: transparent; border: none; text-align: left; display: flex; justify-content: space-between; padding: 8px 10px; color: var(--text); }
  .nav span { color: var(--muted); font-size: 12px; }
  .nav:hover { background: var(--bg3); }
  .nav.on { background: var(--bg3); color: var(--accent); }
  .list { border-right: 1px solid var(--line); display: flex; flex-direction: column; min-height: 0; }
  .toolbar { padding: 12px; border-bottom: 1px solid var(--line); }
  .items { overflow-y: auto; flex: 1; padding: 6px; }
  .item { width: 100%; display: flex; gap: 10px; align-items: center; text-align: left; background: transparent; border: 1px solid transparent; padding: 9px 10px; margin-bottom: 2px; }
  .item:hover { background: var(--bg2); }
  .item.on { background: var(--bg3); border-color: var(--line); }
  .ico { font-size: 18px; }
  .t { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .s { font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .empty { padding: 30px 16px; text-align: center; line-height: 1.5; }
  .detail, .page { overflow-y: auto; min-height: 0; }
  .page { grid-column: 2 / 4; padding: 24px 28px; }
  .burger, .scrim { display: none; }

  /* Mobile / fenêtre étroite : un seul panneau à la fois. */
  @media (max-width: 760px) {
    .layout { grid-template-columns: 1fr; }
    .side { position: fixed; inset: 0 auto 0 0; width: 260px; z-index: 20; transform: translateX(-100%); transition: transform .2s; padding-top: max(14px, env(safe-area-inset-top)); }
    .menu-open .side { transform: none; }
    .scrim { display: block; position: fixed; inset: 0; background: #0008; z-index: 10; border: none; border-radius: 0; }
    .burger { display: inline-block; font-size: 18px; }
    .list, .detail, .page { grid-column: 1; grid-row: 1; }
    .page { padding: 16px; padding-top: max(16px, env(safe-area-inset-top)); }
    .toolbar { padding-top: max(12px, env(safe-area-inset-top)); }
    .detail { display: none; }
    .detail-open .detail { display: block; background: var(--bg); z-index: 5; }
    .detail-open .list { display: none; }
  }
</style>
