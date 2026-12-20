<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { ask } from "./i18n.js";
  import { call, notify, copy, systemNotify } from "../api.svelte.js";
  import EntryDetail from "./EntryDetail.svelte";
  import EntryEditor from "./EntryEditor.svelte";
  import Generator from "./Generator.svelte";
  import Audit from "./Audit.svelte";
  import Settings from "./Settings.svelte";
  import { KINDS, avatarColor, initial } from "./kinds.js";
  import VaultSwitcher from "./VaultSwitcher.svelte";
  import { dailyUpdateCheck } from "./updates.svelte.js";
  import { SvelteSet } from "svelte/reactivity";
  import Palette from "./Palette.svelte";
  import Welcome from "./Welcome.svelte";
  import Logo from "./Logo.svelte";
  import { swipe } from "./swipe.js";
  import { trap } from "./a11y.js";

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
  let lastAutoSync = 0;
  let searchEl = $state();
  let palette = $state(false);
  let welcome = $state(localStorage.getItem("bienvenue") === "a-faire");
  let settingsSection = $state(null);

  // Tri et filtres rapides (mémorisés sur l'appareil).
  let sort = $state(localStorage.getItem("tri") || "az");
  let quick = $state({ totp: false, nofolder: false, recent: false });
  $effect(() => localStorage.setItem("tri", sort));
  const SORTS = { az: "Nom (A → Z)", za: "Nom (Z → A)", recent: "Modifiés récemment", kind: "Type" };
  const KIND_ORDER = Object.keys(KINDS);
  const shown = $derived.by(() => {
    let a = list.entries;
    if (quick.totp) a = a.filter((e) => e.has_totp);
    if (quick.nofolder) a = a.filter((e) => !e.folder);
    if (quick.recent) a = a.filter((e) => Date.now() - e.modified < 30 * 864e5);
    const byName = (x, y) => x.title.localeCompare(y.title, undefined, { sensitivity: "base" });
    a = [...a];
    if (sort === "za") a.sort((x, y) => byName(y, x));
    else if (sort === "recent") a.sort((x, y) => y.modified - x.modified);
    else if (sort === "kind") a.sort((x, y) => KIND_ORDER.indexOf(x.kind) - KIND_ORDER.indexOf(y.kind) || byName(x, y));
    else a.sort((x, y) => (y.favorite - x.favorite) || byName(x, y));
    return a;
  });

  // Sélection multiple : Ctrl+clic, Maj+clic, Ctrl+A.
  const sel = new SvelteSet();
  let anchor = null;
  function clickItem(ev, id) {
    if (ev.ctrlKey || ev.metaKey) {
      if (sel.size === 0 && selected && selected !== id) sel.add(selected);
      sel.has(id) ? sel.delete(id) : sel.add(id);
      anchor = id;
      return;
    }
    if (ev.shiftKey && (anchor || selected)) {
      const ids = shown.map((x) => x.id);
      const a = ids.indexOf(anchor || selected), b = ids.indexOf(id);
      if (a >= 0 && b >= 0) {
        sel.clear();
        for (const x of ids.slice(Math.min(a, b), Math.max(a, b) + 1)) sel.add(x);
        return;
      }
    }
    if (sel.size) { sel.clear(); }
    anchor = id;
    selected = id;
    editing = null;
  }
  function toggleSel(ev, id) {
    ev.stopPropagation();
    sel.has(id) ? sel.delete(id) : sel.add(id);
    anchor = id;
  }
  $effect(() => { filter.kind; filter.folder; filter.tag; sel.clear(); });
  $effect(() => { document.body.classList.toggle("has-bulk", sel.size > 0 && view === "entries"); });

  let bulkFolder = $state(""), bulkTag = $state(""), bulkMode = $state(null); // null | move | tag
  async function bulk(action, value = null, ids = [...sel]) {
    if (!ids.length) return;
    if (action === "delete" && !(await ask(`Supprimer définitivement ${ids.length} élément(s) ? C'est irréversible.`, { title: "Suppression définitive", kind: "warning", okLabel: "Supprimer", cancelLabel: "Annuler" }))) return;
    try {
      const n = await call("entries_bulk", { ids, action, value });
      const msg = {
        move: value ? `${n} élément(s) déplacé(s) dans « ${value} »` : `${n} élément(s) sortis de leur dossier`,
        trash: `${n} élément(s) mis à la corbeille`,
        restore: `${n} élément(s) restauré(s)`,
        delete: `${n} élément(s) supprimé(s) définitivement`,
        favorite: value === "1" ? `${n} élément(s) ajouté(s) aux favoris` : `${n} élément(s) retiré(s) des favoris`,
        tag: `Tag #${value} ajouté à ${n} élément(s)`,
        archive: `${n} élément(s) archivé(s) : cachés de la recherche et du remplissage`,
        unarchive: `${n} élément(s) sorti(s) des archives`,
      }[action];
      notify(msg);
      if (["trash", "restore", "delete", "archive", "unarchive"].includes(action)) { sel.clear(); if (ids.includes(selected)) selected = null; }
      bulkMode = null; bulkFolder = ""; bulkTag = "";
      changed();
    } catch (e) { notify(e, "error"); }
  }

  // Glisser-déposer vers un dossier, les favoris ou la corbeille.
  let dropOn = $state(null);
  function dragStart(ev, id) {
    const ids = sel.has(id) ? [...sel] : [id];
    ev.dataTransfer.setData("application/x-coffre-ids", JSON.stringify(ids));
    ev.dataTransfer.effectAllowed = "move";
    const ghost = document.createElement("div");
    ghost.className = "drag-ghost";
    ghost.textContent = ids.length > 1 ? `${ids.length} éléments` : (list.entries.find((x) => x.id === id)?.title ?? "");
    document.body.appendChild(ghost);
    ev.dataTransfer.setDragImage(ghost, 10, 10);
    setTimeout(() => ghost.remove(), 0);
  }
  function dropZone(target) {
    return {
      ondragover: (ev) => { if (ev.dataTransfer.types.includes("application/x-coffre-ids")) { ev.preventDefault(); dropOn = target; } },
      ondragleave: () => { if (dropOn === target) dropOn = null; },
      ondrop: (ev) => {
        ev.preventDefault();
        dropOn = null;
        let ids = [];
        try { ids = JSON.parse(ev.dataTransfer.getData("application/x-coffre-ids")); } catch {}
        if (!ids.length) return;
        if (target === "fav") bulk("favorite", "1", ids);
        else if (target === "trash") bulk("trash", null, ids);
        else if (target === "root") bulk("move", "", ids);
        else bulk("move", target, ids);
      },
    };
  }

  function runCommand(c) {
    if (c === "new") { view = "entries"; selected = null; editing = { kind: "login" }; }
    else if (c === "generator") view = "generator";
    else if (c === "audit") view = "audit";
    else if (c === "settings") { settingsSection = null; view = "settings"; }
    else if (c === "appearance") { settingsSection = "apparence"; view = "settings"; }
    else if (c === "sync") hasSync ? sync() : notify("La synchronisation n'est pas configurée (Réglages → Synchronisation)", "error");
    else if (c === "lock") lock();
  }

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
      if (hasSync) { sync(true); lastAutoSync = Date.now(); }
      healthCheck(st.vault_name);
      dailyUpdateCheck();
      // Accès d'urgence avec délai : prévenir de toute demande en cours.
      call("delayed_requests").then((r) => {
        for (const q of r) notify(`⚠️ ${q.login} a demandé un accès d'urgence. Pour refuser, ferme sa demande sur GitHub (Réglages › Mon code de partage).`, "error");
      }).catch(() => {});
    })();
    const un = listen("quick-search", () => {
      view = "entries";
      editing = null;
      setTimeout(() => searchEl?.focus(), 50);
    });
    const un2 = listen("vault-changed", load);
    // Synchro automatique : toutes les 15 minutes, et au retour sur l'app
    // (téléphone sorti de veille, fenêtre rouverte) si la dernière date d'il y a plus de 2 minutes.
    const autoSync = (minMs) => { if (hasSync && Date.now() - lastAutoSync > minMs) { lastAutoSync = Date.now(); sync(true); } };
    const syncTimer = setInterval(() => autoSync(14 * 60 * 1000), 60 * 1000);
    const onVisible = () => { if (!document.hidden) autoSync(2 * 60 * 1000); };
    document.addEventListener("visibilitychange", onVisible);
    // Widget ou tuile Android : ouvrir directement la recherche rapide.
    const checkAction = () => { if (!document.hidden) call("launch_action").then((a) => { if (a === "search") { welcome = false; palette = true; } }).catch(() => {}); };
    checkAction();
    document.addEventListener("visibilitychange", checkAction);
    const un3 = listen("autotype-choose", (ev) => (autotype = { ...ev.payload, query: "" }));
    return () => { un.then((f) => f()); un2.then((f) => f()); un3.then((f) => f()); document.removeEventListener("visibilitychange", checkAction); document.removeEventListener("visibilitychange", onVisible); clearInterval(syncTimer); };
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

  function for_all() { for (const x of shown) sel.add(x.id); }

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
    if (autotype || palette || welcome) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const inField = ["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement?.tagName);
    if (mod && k === "k") { e.preventDefault(); palette = true; return; }
    if (view === "entries" && !editing && !inField) {
      if (mod && k === "a") { e.preventDefault(); for (const x of shown) sel.add(x.id); return; }
      if (e.key === "Escape" && sel.size) { sel.clear(); return; }
      if (e.key === "Delete" && (sel.size || selected)) {
        e.preventDefault();
        const ids = sel.size ? [...sel] : [selected];
        bulk(filter.kind === "trash" ? "delete" : "trash", null, ids);
        return;
      }
    }
    if (mod && k === "l") { e.preventDefault(); lock(); return; }
    if (mod && k === "n") { e.preventDefault(); view = "entries"; selected = null; editing = { kind: filter.kind in KINDS ? filter.kind : "login" }; return; }
    if (mod && k === "f") { e.preventDefault(); view = "entries"; searchEl?.focus(); searchEl?.select(); return; }
    if (mod && k === "g") { e.preventDefault(); view = "generator"; return; }
    if (mod && e.key === ",") { e.preventDefault(); settingsSection = null; view = "settings"; return; }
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
    const horiz = layout === "tiles" && (e.key === "ArrowRight" || e.key === "ArrowLeft") && !inField;
    if (horiz || ((e.key === "ArrowDown" || e.key === "ArrowUp") && (!inField || document.activeElement === searchEl))) {
      const ids = shown.map((x) => x.id);
      if (!ids.length) return;
      e.preventDefault();
      const i = ids.indexOf(selected);
      // En grille, haut/bas sautent d'une ligne entière.
      const grid = document.querySelector(".tiles");
      const cols = layout === "tiles" && grid ? getComputedStyle(grid).gridTemplateColumns.split(" ").length : 1;
      const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : (e.key === "ArrowDown" ? cols : -cols);
      const n = i < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, i + step));
      selected = ids[n];
      const el = document.querySelector(`[data-id="${ids[n]}"]`);
      el?.scrollIntoView({ block: "nearest" });
      if (!inField) el?.focus({ preventScroll: true });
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
      : filter.kind === "archived" ? "Archivées"
      : filter.kind === "all" ? "Tout le coffre"
      : KINDS[filter.kind]?.plural,
  );
</script>

<svelte:window onkeydown={onKey} onclick={() => (newMenu = false)} />

<a class="skip" href="#contenu">Aller au contenu</a>
<div class="layout" class:menu-open={menuOpen} class:panel-open={selected || editing}>
  <nav class="side" aria-label="Catégories et dossiers">
    <div class="brand"><span class="logo">🛡️</span> Coffre-fort</div>
    <div style="padding:0 2px 10px"><VaultSwitcher onChanged={onLock} /></div>

    <button class="nav" class:drop={dropOn === "root"} {...dropZone("root")} title="Déposer ici pour sortir d'un dossier" class:on={view === "entries" && filter.kind === "all" && !filter.folder && !filter.tag} onclick={() => pick("all")}>
      <span>🗂️ Tout le coffre</span><em>{list.counts.all ?? 0}</em>
    </button>
    <button class="nav" class:drop={dropOn === "fav"} {...dropZone("fav")} class:on={view === "entries" && filter.kind === "fav"} onclick={() => pick("fav")}>
      <span>⭐ Favoris</span><em>{list.counts.favorite ?? 0}</em>
    </button>
    {#each Object.entries(KINDS) as [k, d]}
      {#if !["wifi", "license", "document"].includes(k) || list.counts[k] || filter.kind === k}
        <button class="nav" class:on={view === "entries" && filter.kind === k && !filter.folder} onclick={() => pick(k)}>
          <span>{d.icon} {d.plural}</span><em>{list.counts[k] ?? 0}</em>
        </button>
      {/if}
    {/each}
    {#if list.counts.archived || filter.kind === "archived"}
      <button class="nav" class:on={view === "entries" && filter.kind === "archived"} onclick={() => pick("archived")}>
        <span>📦 Archivées</span><em>{list.counts.archived ?? 0}</em>
      </button>
    {/if}

    <button class="nav" class:drop={dropOn === "trash"} {...dropZone("trash")} class:on={view === "entries" && filter.kind === "trash"} onclick={() => pick("trash")}>
      <span>🗑️ Corbeille</span><em>{list.counts.trash ?? 0}</em>
    </button>

    {#if list.folders.length}
      <h3>Dossiers</h3>
      {#each list.folders as f}
        <button class="nav" style="padding-left:{12 + depth(f) * 14}px" class:drop={dropOn === f} {...dropZone(f)} class:on={view === "entries" && filter.folder === f} onclick={() => pick("all", f)}>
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
    <button class="nav" class:on={view === "settings"} onclick={() => { settingsSection = null; view = "settings"; menuOpen = false; }}><span>⚙️ Réglages</span></button>
    <div class="grow"></div>
    {#if hasSync}
      <button class="nav" onclick={() => sync()} disabled={syncing}><span>{syncing ? "⟳ Synchro…" : "⟳ Synchroniser"}</span></button>
    {/if}
    <button class="nav" onclick={lock}><span>🔒 Verrouiller</span><em>Ctrl+L</em></button>
  </nav>

  {#if menuOpen}<button class="scrim" aria-label="Fermer le menu" onclick={() => (menuOpen = false)}></button>{/if}

  <main class="main" id="contenu" tabindex="-1">
    {#if view === "entries"}
      <header class="top">
        <button class="icon ghost burger" aria-label="Menu" onclick={() => (menuOpen = true)}>☰</button>
        <div class="search grow">
          <span>🔍</span>
          <input bind:this={searchEl} placeholder="Rechercher dans le coffre… (Ctrl+F)" aria-label="Rechercher dans le coffre" bind:value={query} />
          <button class="kbtn" title="Palette de commandes (Ctrl+K)" aria-label="Palette de commandes" onclick={() => (palette = true)}>Ctrl K</button>
        </div>
        <div class="seg">
          <button class:on={layout === "tiles"} onclick={() => setLayout("tiles")} title="Grille" aria-label="Vue en grille" aria-pressed={layout === "tiles"}>▦</button>
          <button class:on={layout === "list"} onclick={() => setLayout("list")} title="Liste" aria-label="Vue en liste" aria-pressed={layout === "list"}>☰</button>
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
        <span class="muted grow">{shown.length} élément{shown.length > 1 ? "s" : ""}</span>
        <select class="sort" bind:value={sort} aria-label="Trier par">
          {#each Object.entries(SORTS) as [v, l]}<option value={v}>{l}</option>{/each}
        </select>
        {#if filter.kind === "trash" && list.entries.length}
          <button class="danger" onclick={emptyTrash}>Vider la corbeille</button>
        {/if}
      </div>
      {#if filter.kind === "trash"}<p class="muted hint">Les éléments de la corbeille sont supprimés définitivement après 30 jours.</p>{/if}
      {#if list.total > 0 && filter.kind !== "trash"}
        <div class="chips" role="group" aria-label="Filtres rapides">
          <button class="chip" class:on={quick.totp} aria-pressed={quick.totp} onclick={() => (quick.totp = !quick.totp)}>⏱️ Avec 2FA</button>
          <button class="chip" class:on={quick.recent} aria-pressed={quick.recent} onclick={() => (quick.recent = !quick.recent)}>🕑 Modifiés ce mois-ci</button>
          <button class="chip" class:on={quick.nofolder} aria-pressed={quick.nofolder} onclick={() => (quick.nofolder = !quick.nofolder)}>📂 Sans dossier</button>
          {#if !sel.size}<span class="muted tip">Astuce : Ctrl+clic pour en sélectionner plusieurs, glisse-les sur un dossier.</span>{/if}
          <span class="muted tip-touch">Glisse un élément vers la droite pour copier le mot de passe, vers la gauche pour l'identifiant. Appui long : sélection.</span>
        </div>
      {/if}

      {#if shown.length === 0}
        <div class="empty muted">
          {#if filter.kind === "trash"}
            La corbeille est vide.
          {:else if list.total === 0}
            <div style="font-size:42px">🗝️</div>
            <p>Ton coffre est vide.</p>
            <p>Ajoute une connexion avec <b>+ Nouveau</b>, ou importe tes mots de passe depuis Chrome, Bitwarden ou KeePass dans <b>Réglages</b>.</p>
          {:else if list.entries.length && (quick.totp || quick.recent || quick.nofolder)}
            Aucun élément ne correspond aux filtres. <button class="ghost" style="color:var(--accent)" onclick={() => (quick = { totp: false, nofolder: false, recent: false })}>Retirer les filtres</button>
          {:else}
            Aucun résultat.
          {/if}
        </div>
      {:else if layout === "tiles"}
        <div class="tiles" role="listbox" aria-multiselectable="true" aria-label="Éléments du coffre">
          {#each shown as e (e.id)}
            <div class="tile" data-id={e.id} class:on={selected === e.id} class:picked={sel.has(e.id)} role="option" tabindex="0"
              aria-label="{e.title}{e.username ? `, ${e.username}` : ''}" aria-selected={sel.has(e.id) || selected === e.id}
              draggable={filter.kind !== "trash"} ondragstart={(ev) => dragStart(ev, e.id)}
              use:swipe={{ onRight: () => e.kind === "login" && copy(e.id, "password", "Mot de passe"), onLeft: () => e.username && copy(e.id, "username", "Identifiant") }}
              oncontextmenu={(ev) => { ev.preventDefault(); toggleSel(ev, e.id); }}
              onclick={(ev) => clickItem(ev, e.id)}
              onkeydown={(k) => { if (k.key === "Enter") clickItem(k, e.id); else if (k.key === " ") { k.preventDefault(); toggleSel(k, e.id); } }}>
              <button class="pick-box" class:show={sel.size > 0} aria-label="Sélectionner" aria-pressed={sel.has(e.id)} tabindex="-1" onclick={(ev) => toggleSel(ev, e.id)}>{sel.has(e.id) ? "✓" : ""}</button>
              <Logo title={e.title} url={e.url} />
              <div class="tt">{e.title}</div>
              <div class="ts muted">{e.username || e.url || KINDS[e.kind]?.label}</div>
              {#if e.favorite}<span class="star">★</span>{/if}
              <div class="actions">
                {#if filter.kind !== "trash" && e.url && (e.kind === "login" || e.kind === "bookmark")}
                  <button class="icon" title="Ouvrir le site (l'extension remplit)" onclick={(x) => openUrl(x, e.id)}>↗ Ouvrir</button>
                {/if}
                {#if filter.kind !== "trash" && e.kind === "login"}
                  <button class="icon" title="Copier le mot de passe" aria-label="Copier le mot de passe de {e.title}" onclick={(x) => { x.stopPropagation(); copy(e.id, "password", "Mot de passe"); }}>🔑</button>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="rows" role="listbox" aria-multiselectable="true" aria-label="Éléments du coffre">
          {#each shown as e (e.id)}
            <div class="rowitem" data-id={e.id} class:on={selected === e.id} class:picked={sel.has(e.id)} role="option" tabindex="0"
              aria-label="{e.title}{e.username ? `, ${e.username}` : ''}" aria-selected={sel.has(e.id) || selected === e.id}
              draggable={filter.kind !== "trash"} ondragstart={(ev) => dragStart(ev, e.id)}
              use:swipe={{ onRight: () => e.kind === "login" && copy(e.id, "password", "Mot de passe"), onLeft: () => e.username && copy(e.id, "username", "Identifiant") }}
              oncontextmenu={(ev) => { ev.preventDefault(); toggleSel(ev, e.id); }}
              onclick={(ev) => clickItem(ev, e.id)}
              onkeydown={(k) => { if (k.key === "Enter") clickItem(k, e.id); else if (k.key === " ") { k.preventDefault(); toggleSel(k, e.id); } }}>
              <button class="pick-box row-box" class:show={sel.size > 0} aria-label="Sélectionner" aria-pressed={sel.has(e.id)} tabindex="-1" onclick={(ev) => toggleSel(ev, e.id)}>{sel.has(e.id) ? "✓" : ""}</button>
              <Logo title={e.title} url={e.url} small />
              <div class="grow cell">
                <div class="tt">{e.title}{#if e.favorite} <span style="color:var(--warn)">★</span>{/if}</div>
                <div class="ts muted">{e.username || e.url || ""}</div>
              </div>
              <div class="muted folder">{e.folder ? `📁 ${e.folder}` : ""}</div>
              <div class="muted kind">{KINDS[e.kind]?.label}</div>
              {#if e.url && (e.kind === "login" || e.kind === "bookmark")}
                <button class="icon ghost" title="Ouvrir le site" aria-label="Ouvrir le site de {e.title}" onclick={(x) => openUrl(x, e.id)}>↗</button>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
      {#if sel.size}
        <div class="bulkbar" role="toolbar" aria-label="Actions sur la sélection">
          <b>{sel.size} sélectionné{sel.size > 1 ? "s" : ""}</b>
          {#if filter.kind === "trash"}
            <button onclick={() => bulk("restore")}>↩ Restaurer</button>
            <button class="danger" onclick={() => bulk("delete")}>Supprimer définitivement</button>
          {:else if bulkMode === "move"}
            <form class="row" onsubmit={(ev) => { ev.preventDefault(); bulk("move", bulkFolder); }}>
              <!-- svelte-ignore a11y_autofocus -->
              <input list="bulk-folders" bind:value={bulkFolder} placeholder="Dossier (vide = aucun)" autofocus aria-label="Dossier de destination" />
              <datalist id="bulk-folders">{#each list.folders as f}<option value={f}></option>{/each}</datalist>
              <button class="primary">Déplacer</button>
              <button type="button" class="ghost" onclick={() => (bulkMode = null)}>Annuler</button>
            </form>
          {:else if bulkMode === "tag"}
            <form class="row" onsubmit={(ev) => { ev.preventDefault(); bulk("tag", bulkTag); }}>
              <!-- svelte-ignore a11y_autofocus -->
              <input list="bulk-tags" bind:value={bulkTag} placeholder="Nom du tag" autofocus aria-label="Tag à ajouter" />
              <datalist id="bulk-tags">{#each list.tags as t}<option value={t}></option>{/each}</datalist>
              <button class="primary">Ajouter</button>
              <button type="button" class="ghost" onclick={() => (bulkMode = null)}>Annuler</button>
            </form>
          {:else}
            <button onclick={() => (bulkMode = "move")}>📁 Déplacer…</button>
            <button onclick={() => bulk("favorite", "1")}>⭐ Favori</button>
            <button onclick={() => bulk("favorite", "0")}>☆ Retirer des favoris</button>
            <button onclick={() => (bulkMode = "tag")}># Tag…</button>
            {#if filter.kind === "archived"}<button onclick={() => bulk("unarchive")}>📤 Désarchiver</button>{:else}<button onclick={() => bulk("archive")}>📦 Archiver</button>{/if}
            <button class="danger" onclick={() => bulk("trash")}>🗑 Corbeille</button>
          {/if}
          <span class="grow"></span>
          <button class="ghost" onclick={() => for_all()}>Tout sélectionner</button>
          <button class="icon ghost" aria-label="Annuler la sélection" onclick={() => sel.clear()}>✕</button>
        </div>
      {/if}
    {:else}
      <div class="page">
        <button class="icon ghost burger" aria-label="Menu" onclick={() => (menuOpen = true)}>☰</button>
        {#if view === "generator"}<Generator />
        {:else if view === "audit"}<Audit onOpen={(id) => { view = "entries"; filter = { kind: "all", folder: null, tag: null }; selected = id; }} />
        {:else}<Settings section={settingsSection} onChanged={async () => { const s = await call("get_settings"); hasSync = !!s.sync_repo; changed(); }} />{/if}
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

{#if palette}
  <Palette onClose={() => (palette = false)} onOpen={(id) => { view = "entries"; filter = { kind: "all", folder: null, tag: null }; query = ""; editing = null; selected = id; }} onCommand={runCommand} />
{/if}
{#if welcome}
  <Welcome onClose={() => (welcome = false)} onChanged={changed} onGo={(v, sec) => { welcome = false; settingsSection = sec; view = v; }} />
{/if}

{#if pwAsk}
  <div class="modal-bg" role="presentation">
    <form class="modal card" use:trap aria-label="Mot de passe du coffre en ligne" onsubmit={(e) => { e.preventDefault(); answerPassword(pwAsk.value); }}>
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
    <div class="modal card" use:trap role="dialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key === "Escape" && (autotype = null)}>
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
  .kbtn { font: 11px "Cascadia Mono", Consolas, monospace; padding: 3px 7px; color: var(--muted); background: var(--bg); border-radius: 6px; }
  .sort { width: auto; padding: 5px 28px 5px 10px; font-size: 12px; background-color: var(--bg2); }
  .chips { display: flex; gap: 6px; flex-wrap: wrap; align-items: center; padding: 0 22px 6px; }
  .chip { font-size: 12px; padding: 4px 10px; border-radius: 99px; background: var(--bg2); }
  .chip.on { border-color: var(--accent); color: var(--accent); background: color-mix(in srgb, var(--accent) 12%, transparent); }
  .tip { font-size: 11px; margin-left: 6px; }
  .tip-touch { display: none; font-size: 11px; width: 100%; }
  .nav.drop { background: color-mix(in srgb, var(--accent) 25%, transparent); outline: 2px dashed var(--accent); }
  .picked { border-color: var(--accent) !important; background: color-mix(in srgb, var(--accent) 10%, var(--bg2)) !important; }
  .pick-box { position: absolute; top: 7px; left: 7px; width: 22px; height: 22px; padding: 0; border-radius: 6px; font-size: 13px; line-height: 1; opacity: 0; color: #fff; background: var(--bg); }
  .picked .pick-box { background: var(--accent); border-color: var(--accent); }
  .pick-box.show, .tile:hover .pick-box, .rowitem:hover .pick-box, .picked .pick-box { opacity: 1; }
  .row-box { position: static; flex: none; }
  .rowitem { position: relative; }
  .bulkbar { position: sticky; bottom: 12px; margin: auto 22px 14px; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; background: var(--bg3); border: 1px solid var(--accent); border-radius: 12px; padding: 8px 10px 8px 14px; box-shadow: 0 10px 30px #0009; z-index: 4; animation: cf-rise .2s ease-out; }
  .bulkbar input { width: 220px; padding: 6px 9px; }
  .tile, .rowitem { transition: border-color .15s, transform .15s, background-color .15s; }
  .tiles > *, .rows > * { animation: cf-fade .25s ease-out both; }
  :global(.drag-ghost) { position: fixed; top: -100px; left: 0; background: var(--accent); color: #fff; padding: 6px 12px; border-radius: 8px; font-weight: 600; }
  :global(.compact) .tiles { grid-template-columns: repeat(auto-fill, minmax(124px, 1fr)); gap: 8px; }
  :global(.compact) .tile { padding: 10px 8px 8px; }
  :global(.compact) .rowitem { padding: 4px 8px; }
  :global(.compact) .heading { padding: 12px 22px 4px; }
  :global(.compact) .top { padding: 8px 22px; }
  .panel { animation: cf-slide .22s ease-out; }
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
    .seg, .kind, .tip, .kbtn { display: none; }
    .tip-touch { display: block; }
    .tiles { grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); padding: 10px 12px 30px; }
    .actions { opacity: 1; }
    .panel { inset: 0; width: auto; }
    .page { padding: 14px; padding-top: max(14px, env(safe-area-inset-top)); }
  }
</style>
