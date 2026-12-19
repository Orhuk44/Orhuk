<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { call, notify, copy, systemNotify } from "../api.svelte.js";
  import EntryDetail from "./EntryDetail.svelte";
  import EntryEditor from "./EntryEditor.svelte";
  import Generator from "./Generator.svelte";
  import Audit from "./Audit.svelte";
  import Settings from "./Settings.svelte";
  import { KINDS, avatarColor, initial } from "./kinds.js";
  import VaultSwitcher from "./VaultSwitcher.svelte";
  import { dailyUpdateCheck } from "./updates.js";

  let { onLock } = $props();

  let view = $state("entries"); // entries | generator | audit | settings
  let filter = $state({ kind: "all", folder: null, tag: null });
  let query = $state("");
  let list = $state({ entries: [], tags: [], folders: [], counts: {}, total: 0 });
  let selected = $state(null);
  let editing = $state(null); // null | { id } | { kind }
  let menuOpen = $state(false);
  let newMenu = $state(false);
  let layout = $state(localStorage.getItem("layout") || "tiles");
  let syncing = $state(false);
  let hasSync = $state(false);
  let searchEl = $state();

  async function load() {
    try {
      list = await call("list_entries", { query, kind: filter.kind, folder: filter.folder, tag: filter.tag });
    } catch {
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
          const p = await askPassword();
          if (!p) throw e;
          r = await call("sync_now", { password: p });
        } else throw e;
      }
      const s = r.stats;
      if (r.password_changed) notify("Ton mot de passe maître a été changé sur un autre appareil : utilise le nouveau la prochaine fois.");
      if (!silent || s.added + s.updated + s.deleted > 0)
        notify(r.created_remote ? "Coffre envoyé sur GitHub" : `Synchronisé (+${s.added} ~${s.updated} −${s.deleted})`);
      await load();
    } catch (e) {
      if (!silent) notify(e, "error");
    } finally {
      syncing = false;
    }
  }

  // Demande du mot de passe du coffre en ligne (changé sur un autre appareil).
  let pwAsk = $state(null); // { value, resolve }
  function askPassword() {
    return new Promise((resolve) => (pwAsk = { value: "", resolve }));
  }
  function answerPassword(v) {
    pwAsk?.resolve(v);
    pwAsk = null;
  }

  // Au déverrouillage : rappel des mots de passe expirés, et une fois par semaine,
  // vérification des fuites (k-anonymat) avec alerte s'il y en a de nouvelles.
  async function healthCheck(vaultName) {
    try {
      const a = await call("run_audit");
      const expired = a.issues.filter((i) => i.kinds.includes("expiré")).length;
      if (expired) systemNotify("Mots de passe à changer", `${expired} mot(s) de passe ont dépassé leur date de changement.`);
      const key = `breachCheck:${vaultName}`;
      const prev = JSON.parse(localStorage.getItem(key) || "null");
      if (prev && Date.now() - prev.at < 7 * 864e5) return;
      const b = await call("check_breaches");
      const known = new Set(prev?.ids || []);
      const fresh = b.filter((x) => !known.has(x.id));
      localStorage.setItem(key, JSON.stringify({ at: Date.now(), ids: b.map((x) => x.id) }));
      if (fresh.length) systemNotify("Nouvelle fuite détectée", `${fresh.length} mot(s) de passe apparaissent dans des fuites : ${fresh.slice(0, 3).map((x) => x.title).join(", ")}. Ouvre le centre de sécurité.`);
    } catch {}
  }

  async function changed() {
    await load();
    if (hasSync) sync(true);
  }

  onMount(() => {
    (async () => {
      await load();
      const s = await call("get_settings");
      const st = await call("status");
      hasSync = !!s.sync_repo;
      if (hasSync) sync(true);
      healthCheck(st.vault_name);
      dailyUpdateCheck();
    })();
    const un = listen("quick-search", () => {
      view = "entries";
      editing = null;
      setTimeout(() => searchEl?.focus(), 50);
    });
    const un2 = listen("vault-changed", load);
    const un3 = listen("autotype-choose", (ev) => (autotype = { ...ev.payload, query: "" }));
    return () => { un.then((f) => f()); un2.then((f) => f()); un3.then((f) => f()); };
  });

  $effect(() => {
    query; filter.kind; filter.folder; filter.tag;
    load();
  });

  function pick(kind, folder = null, tag = null) {
    filter = { kind, folder, tag };
    view = "entries";
    menuOpen = false;
    selected = null;
    editing = null;
  }

  async function emptyTrash() {
    if (!(await ask("Supprimer définitivement tout le contenu de la corbeille ?", { title: "Vider la corbeille", kind: "warning", okLabel: "Vider", cancelLabel: "Annuler" }))) return;
    const n = await call("empty_trash");
    notify(`${n} élément(s) supprimé(s) définitivement`);
    selected = null;
    changed();
  }

  // Saisie automatique (Ctrl+Alt+A) : choix de l'entrée quand il y a un doute.
  let autotype = $state(null); // { window_title, candidates, query }
  let atResults = $state([]);
  $effect(() => {
    if (!autotype) return;
    const q = autotype.query;
    if (!q && autotype.candidates.length) { atResults = autotype.candidates; return; }
    call("list_entries", { query: q, kind: "login" }).then((r) => (atResults = r.entries.slice(0, 8)));
  });
  async function doAutotype(id) {
    autotype = null;
    try { await call("autotype_entry", { id }); } catch (e) { notify(e, "error"); }
  }

  function setLayout(l) {
    layout = l;
    localStorage.setItem("layout", l);
  }

  async function openUrl(e, id) {
    e?.stopPropagation();
    try {
      await call("open_entry_url", { id });
    } catch (x) {
      notify(x, "error");
    }
  }

  function onKey(e) {
    if (autotype) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const inField = ["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement?.tagName);
    if (mod && k === "l") { e.preventDefault(); lock(); return; }
    if (mod && k === "n") { e.preventDefault(); view = "entries"; selected = null; editing = { kind: filter.kind in KINDS ? filter.kind : "login" }; return; }
    if (mod && k === "f") { e.preventDefault(); view = "entries"; searchEl?.focus(); searchEl?.select(); return; }
    if (mod && k === "g") { e.preventDefault(); view = "generator"; return; }
    if (mod && e.key === ",") { e.preventDefault(); view = "settings"; return; }
    if (e.key === "Escape") { if (editing) editing = null; else selected = null; newMenu = false; return; }
    if (view !== "entries" || editing) return;
    // Raccourcis sur l'entrée ouverte.
    if (selected && mod && filter.kind !== "trash") {
      if (k === "b") { e.preventDefault(); copy(selected, "username", "Identifiant"); return; }
      if (k === "t") { e.preventDefault(); copy(selected, "totp", "Code 2FA"); return; }
      if (k === "e") { e.preventDefault(); editing = { id: selected }; return; }
      if (k === "c" && !inField && !window.getSelection()?.toString()) { e.preventDefault(); copy(selected, "password", "Mot de passe"); return; }
    }
    // Flèches : parcourir la liste (aussi depuis la recherche).
    if ((e.key === "ArrowDown" || e.key === "ArrowUp") && (!inField || document.activeElement === searchEl)) {
      const ids = list.entries.map((x) => x.id);
      if (!ids.length) return;
      e.preventDefault();
      const i = ids.indexOf(selected);
      const n = i < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)));
      selected = ids[n];
      document.querySelector(`[data-id="${ids[n]}"]`)?.scrollIntoView({ block: "nearest" });
    }
  }

  // Arborescence des dossiers : profondeur = nombre de « / ».
  const depth = (f) => f.split("/").length - 1;
  const leaf = (f) => f.split("/").pop();

  const title = $derived(
    filter.folder ? leaf(filter.folder)
      : filter.tag ? `#${filter.tag}`
      : filter.kind === "fav" ? "Favoris"
      : filter.kind === "trash" ? "Corbeille"
      : filter.kind === "all" ? "Tout le coffre"
      : KINDS[filter.kind]?.plural,
  );
</script>

<svelte:window onkeydown={onKey} onclick={() => (newMenu = false)} />

<div class="layout" class:menu-open={menuOpen} class:panel-open={selected || editing}>
  <nav class="side">
    <div class="brand"><span class="logo">🛡️</span> Coffre-fort</div>
    <div style="padding:0 2px 10px"><VaultSwitcher onChanged={onLock} /></div>

    <button class="nav" class:on={view === "entries" && filter.kind === "all" && !filter.folder && !filter.tag} onclick={() => pick("all")}>
      <span>🗂️ Tout le coffre</span><em>{list.counts.all ?? 0}</em>
    </button>
    <button class="nav" class:on={view === "entries" && filter.kind === "fav"} onclick={() => pick("fav")}>
      <span>⭐ Favoris</span><em>{list.counts.favorite ?? 0}</em>
    </button>
    {#each Object.entries(KINDS) as [k, d]}
      <button class="nav" class:on={view === "entries" && filter.kind === k && !filter.folder} onclick={() => pick(k)}>
        <span>{d.icon} {d.plural}</span><em>{list.counts[k] ?? 0}</em>
      </button>
    {/each}

    <button class="nav" class:on={view === "entries" && filter.kind === "trash"} onclick={() => pick("trash")}>
      <span>🗑️ Corbeille</span><em>{list.counts.trash ?? 0}</em>
    </button>

    {#if list.folders.length}
      <h3>Dossiers</h3>
      {#each list.folders as f}
        <button class="nav" style="padding-left:{12 + depth(f) * 14}px" class:on={view === "entries" && filter.folder === f} onclick={() => pick("all", f)}>
          <span>📁 {leaf(f)}</span>
        </button>
      {/each}
    {/if}

    {#if list.tags.length}
      <h3>Tags</h3>
      <div class="tags">
        {#each list.tags as t}
          <button class="tag" class:on={filter.tag === t} onclick={() => pick("all", null, t)}>#{t}</button>
        {/each}
      </div>
    {/if}

    <h3>Outils</h3>
    <button class="nav" class:on={view === "audit"} onclick={() => { view = "audit"; menuOpen = false; }}><span>🩺 Centre de sécurité</span></button>
    <button class="nav" class:on={view === "generator"} onclick={() => { view = "generator"; menuOpen = false; }}><span>🎲 Générateur</span></button>
    <button class="nav" class:on={view === "settings"} onclick={() => { view = "settings"; menuOpen = false; }}><span>⚙️ Réglages</span></button>
    <div class="grow"></div>
    {#if hasSync}
      <button class="nav" onclick={() => sync()} disabled={syncing}><span>{syncing ? "⟳ Synchro…" : "⟳ Synchroniser"}</span></button>
    {/if}
    <button class="nav" onclick={lock}><span>🔒 Verrouiller</span><em>Ctrl+L</em></button>
  </nav>

  {#if menuOpen}<button class="scrim" aria-label="Fermer le menu" onclick={() => (menuOpen = false)}></button>{/if}

  <main class="main">
    {#if view === "entries"}
      <header class="top">
        <button class="icon ghost burger" aria-label="Menu" onclick={() => (menuOpen = true)}>☰</button>
        <div class="search grow">
          <span>🔍</span>
          <input bind:this={searchEl} placeholder="Rechercher dans le coffre… (Ctrl+F)" bind:value={query} />
        </div>
        <div class="seg">
          <button class:on={layout === "tiles"} onclick={() => setLayout("tiles")} title="Tuiles">▦</button>
          <button class:on={layout === "list"} onclick={() => setLayout("list")} title="Liste">☰</button>
        </div>
        <div class="newwrap">
          <button class="primary" onclick={(e) => { e.stopPropagation(); newMenu = !newMenu; }}>+ Nouveau</button>
          {#if newMenu}
            <div class="dropdown">
              {#each Object.entries(KINDS) as [k, d]}
                <button onclick={() => { editing = { kind: k }; selected = null; newMenu = false; }}>{d.icon} {d.label}</button>
              {/each}
            </div>
          {/if}
        </div>
      </header>

      <div class="heading">
        <h2>{title}</h2>
        <span class="muted grow">{list.entries.length} élément{list.entries.length > 1 ? "s" : ""}</span>
        {#if filter.kind === "trash" && list.entries.length}
          <button class="danger" onclick={emptyTrash}>Vider la corbeille</button>
        {/if}
      </div>
      {#if filter.kind === "trash"}<p class="muted hint">Les éléments de la corbeille sont supprimés définitivement après 30 jours.</p>{/if}

      {#if list.entries.length === 0}
        <div class="empty muted">
          {#if filter.kind === "trash"}
            La corbeille est vide.
          {:else if list.total === 0}
            <div style="font-size:42px">🗝️</div>
            <p>Ton coffre est vide.</p>
            <p>Ajoute une connexion avec <b>+ Nouveau</b>, ou importe tes mots de passe depuis Chrome, Bitwarden ou KeePass dans <b>Réglages</b>.</p>
          {:else}
            Aucun résultat.
          {/if}
        </div>
      {:else if layout === "tiles"}
        <div class="tiles">
          {#each list.entries as e (e.id)}
            <div class="tile" data-id={e.id} class:on={selected === e.id} role="button" tabindex="0"
              onclick={() => { selected = e.id; editing = null; }}
              onkeydown={(k) => k.key === "Enter" && (selected = e.id)}>
              <div class="avatar" style="background:{avatarColor(e.title)}">{initial(e.title)}</div>
              <div class="tt">{e.title}</div>
              <div class="ts muted">{e.username || e.url || KINDS[e.kind]?.label}</div>
              {#if e.favorite}<span class="star">★</span>{/if}
              <div class="actions">
                {#if filter.kind !== "trash" && e.url && (e.kind === "login" || e.kind === "bookmark")}
                  <button class="icon" title="Ouvrir le site (l'extension remplit)" onclick={(x) => openUrl(x, e.id)}>↗ Ouvrir</button>
                {/if}
                {#if filter.kind !== "trash" && e.kind === "login"}
                  <button class="icon" title="Copier le mot de passe" onclick={(x) => { x.stopPropagation(); copy(e.id, "password", "Mot de passe"); }}>🔑</button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="rows">
          {#each list.entries as e (e.id)}
            <div class="rowitem" data-id={e.id} class:on={selected === e.id} role="button" tabindex="0"
              onclick={() => { selected = e.id; editing = null; }}
              onkeydown={(k) => k.key === "Enter" && (selected = e.id)}>
              <div class="avatar sm" style="background:{avatarColor(e.title)}">{initial(e.title)}</div>
              <div class="grow cell">
                <div class="tt">{e.title}{#if e.favorite} <span style="color:var(--warn)">★</span>{/if}</div>
                <div class="ts muted">{e.username || e.url || ""}</div>
              </div>
              <div class="muted folder">{e.folder ? `📁 ${e.folder}` : ""}</div>
              <div class="muted kind">{KINDS[e.kind]?.label}</div>
              {#if e.url && (e.kind === "login" || e.kind === "bookmark")}
                <button class="icon ghost" title="Ouvrir le site" onclick={(x) => openUrl(x, e.id)}>↗</button>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    {:else}
      <div class="page">
        <button class="icon ghost burger" aria-label="Menu" onclick={() => (menuOpen = true)}>☰</button>
        {#if view === "generator"}<Generator />
        {:else if view === "audit"}<Audit onOpen={(id) => { view = "entries"; filter = { kind: "all", folder: null, tag: null }; selected = id; }} />
        {:else}<Settings onChanged={async () => { const s = await call("get_settings"); hasSync = !!s.sync_repo; changed(); }} />{/if}
      </div>
    {/if}
  </main>

  {#if view === "entries" && (selected || editing)}
    <aside class="panel">
      {#if editing}
        {#key editing}
          <EntryEditor
            id={editing.id ?? null}
            kind={editing.kind ?? "login"}
            folders={list.folders}
            defaultFolder={filter.folder ?? ""}
            onSaved={(id) => { editing = null; selected = id; changed(); }}
            onCancel={() => (editing = null)}
          />
        {/key}
      {:else}
        {#key selected}
          <EntryDetail
            id={selected}
            trashed={filter.kind === "trash"}
            onEdit={() => (editing = { id: selected })}
            onDeleted={() => { selected = null; changed(); }}
            onBack={() => (selected = null)}
            onOpen={() => openUrl(null, selected)}
          />
        {/key}
      {/if}
    </aside>
  {/if}
</div>

{#if pwAsk}
  <div class="modal-bg" role="presentation">
    <form class="modal card" onsubmit={(e) => { e.preventDefault(); answerPassword(pwAsk.value); }}>
      <h3>Mot de passe du coffre en ligne</h3>
      <p class="muted">Le mot de passe maître a été changé sur un autre appareil. Saisis le nouveau pour synchroniser.</p>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={pwAsk.value} autofocus />
      <div class="row" style="justify-content:flex-end;margin-top:14px">
        <button type="button" class="ghost" onclick={() => answerPassword(null)}>Annuler</button>
        <button class="primary">Synchroniser</button>
      </div>
    </form>
  </div>
{/if}

{#if autotype}
  <div class="modal-bg" role="presentation" onclick={() => (autotype = null)}>
    <div class="modal card" role="dialog" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (autotype = null)}>
      <h2>⌨️ Saisie automatique</h2>
      <p class="muted">Fenêtre : <b>{autotype.window_title || "inconnue"}</b>. Choisis le compte à taper (identifiant, Tab, mot de passe, Entrée).</p>
      <!-- svelte-ignore a11y_autofocus -->
      <input placeholder="Rechercher un compte…" bind:value={autotype.query} autofocus />
      <div style="margin-top:8px">
        {#each atResults as c}
          <button class="pick" onclick={() => doAutotype(c.id)}>
            <span class="avatar sm" style="background:{avatarColor(c.title)}">{initial(c.title)}</span>
            <span class="grow"><b>{c.title}</b><br /><span class="muted">{c.username}</span></span>
          </button>
        {:else}
          <p class="muted">Aucun compte trouvé.</p>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .pick { width: 100%; display: flex; gap: 10px; align-items: center; text-align: left; margin-bottom: 4px; background: var(--bg); }
  .hint { padding: 0 22px; margin: 0; font-size: 12px; }
  .layout { display: grid; grid-template-columns: 232px 1fr auto; height: 100%; }
  .side { background: var(--bg2); border-right: 1px solid var(--line); padding: 14px 10px; display: flex; flex-direction: column; gap: 1px; overflow-y: auto; overflow-x: hidden; }
  .brand { font-weight: 700; font-size: 17px; padding: 4px 10px 16px; display: flex; gap: 8px; align-items: center; }
  .side h3 { margin: 18px 12px 6px; font-size: 11px; }
  .nav { background: transparent; border: none; text-align: left; display: flex; justify-content: space-between; align-items: center; padding: 8px 12px; color: var(--text); border-radius: 8px; }
  .nav span { overflow: hidden; text-overflow: ellipsis; }
  .nav em { font-style: normal; color: var(--muted); font-size: 12px; }
  .nav:hover { background: var(--bg3); }
  .nav.on { background: color-mix(in srgb, var(--accent) 16%, transparent); color: var(--accent); }
  .tags { padding: 0 8px; }
  .tag { cursor: pointer; background: var(--bg3); }
  .tag.on { border-color: var(--accent); color: var(--accent); }

  .main { overflow-y: auto; min-width: 0; display: flex; flex-direction: column; }
  .top { display: flex; gap: 10px; align-items: center; padding: 14px 22px; border-bottom: 1px solid var(--line); position: sticky; top: 0; background: var(--bg); z-index: 3; }
  .search { display: flex; align-items: center; gap: 8px; background: var(--bg2); border: 1px solid var(--line); border-radius: 99px; padding: 0 14px; }
  .search:focus-within { border-color: var(--accent); }
  .search input { border: none; background: transparent; padding: 9px 0; }
  .seg { display: flex; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }
  .seg button { border: none; border-radius: 0; background: var(--bg2); padding: 7px 11px; }
  .seg button.on { background: var(--bg3); color: var(--accent); }
  .newwrap { position: relative; }
  .dropdown { position: absolute; right: 0; top: calc(100% + 6px); background: var(--bg2); border: 1px solid var(--line); border-radius: 10px; padding: 4px; z-index: 10; min-width: 190px; box-shadow: 0 10px 30px #0009; }
  .dropdown button { display: block; width: 100%; text-align: left; border: none; background: transparent; padding: 9px 12px; }
  .dropdown button:hover { background: var(--bg3); }

  .heading { display: flex; align-items: baseline; gap: 12px; padding: 20px 22px 8px; }
  .heading h2 { margin: 0; font-size: 20px; }
  .empty { text-align: center; padding: 60px 20px; line-height: 1.6; max-width: 460px; margin: 0 auto; }

  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 12px; padding: 10px 22px 30px; }
  .tile { position: relative; background: var(--bg2); border: 1px solid var(--line); border-radius: 12px; padding: 16px 10px 12px; text-align: center; cursor: pointer; transition: border-color .15s, transform .15s; }
  .tile:hover { border-color: var(--accent); transform: translateY(-1px); }
  .tile.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .avatar { width: 48px; height: 48px; border-radius: 12px; display: grid; place-items: center; margin: 0 auto 10px; font-weight: 700; font-size: 20px; color: #fff; }
  .avatar.sm { width: 34px; height: 34px; font-size: 15px; border-radius: 9px; margin: 0; }
  .tt { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ts { font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; margin-top: 2px; }
  .star { position: absolute; top: 8px; right: 10px; color: var(--warn); }
  .actions { display: flex; gap: 4px; justify-content: center; margin-top: 10px; min-height: 30px; opacity: 0; transition: opacity .15s; }
  .tile:hover .actions, .tile.on .actions { opacity: 1; }
  .actions button { font-size: 12px; padding: 4px 8px; }

  .rows { padding: 6px 14px 30px; }
  .rowitem { display: flex; gap: 12px; align-items: center; padding: 8px 10px; border-radius: 9px; cursor: pointer; border: 1px solid transparent; }
  .rowitem:hover { background: var(--bg2); }
  .rowitem.on { background: var(--bg3); border-color: var(--line); }
  .cell { min-width: 0; }
  .folder { width: 160px; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kind { width: 120px; font-size: 12px; }

  .page { padding: 24px 28px; }
  .panel { width: 440px; border-left: 1px solid var(--line); background: var(--bg); overflow-y: auto; }
  .burger, .scrim { display: none; }

  @media (max-width: 1100px) {
    .folder { display: none; }
    .panel { position: fixed; right: 0; top: 0; bottom: 0; z-index: 15; box-shadow: -10px 0 40px #000a; }
  }
  @media (max-width: 760px) {
    .layout { grid-template-columns: 1fr; }
    .side { position: fixed; inset: 0 auto 0 0; width: 270px; z-index: 20; transform: translateX(-100%); transition: transform .2s; padding-top: max(14px, env(safe-area-inset-top)); }
    .menu-open .side { transform: none; }
    .scrim { display: block; position: fixed; inset: 0; background: #0008; z-index: 18; border: none; border-radius: 0; }
    .burger { display: inline-block; font-size: 18px; }
    .top { padding: 10px 12px; padding-top: max(10px, env(safe-area-inset-top)); }
    .seg, .kind { display: none; }
    .tiles { grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); padding: 10px 12px 30px; }
    .actions { opacity: 1; }
    .panel { inset: 0; width: auto; }
    .page { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
  }
</style>
