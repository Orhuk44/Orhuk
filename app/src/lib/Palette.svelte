<script>
  // Palette de commandes (Ctrl+K) : chercher un élément puis l'ouvrir, le
  // copier ou ouvrir son site, sans quitter le clavier.
  import { call, copy, notify } from "../api.svelte.js";
  import { KINDS } from "./kinds.js";
  import Logo from "./Logo.svelte";
  import { trap } from "./a11y.js";
  let { onClose, onOpen, onCommand } = $props();

  const COMMANDS = [
    { cmd: "new", icon: "➕", label: "Nouvel élément", keys: "Ctrl+N" },
    { cmd: "generator", icon: "🎲", label: "Générateur de mots de passe", keys: "Ctrl+G" },
    { cmd: "audit", icon: "🩺", label: "Centre de sécurité" },
    { cmd: "settings", icon: "⚙️", label: "Réglages", keys: "Ctrl+," },
    { cmd: "appearance", icon: "🎨", label: "Apparence et thème" },
    { cmd: "sync", icon: "⟳", label: "Synchroniser maintenant" },
    { cmd: "lock", icon: "🔒", label: "Verrouiller le coffre", keys: "Ctrl+L" },
  ];

  let q = $state("");
  let entries = $state([]);
  let idx = $state(0);
  let input = $state();
  $effect(() => {
    const query = q;
    call("list_entries", { query, kind: "all" }).then((r) => { if (query === q) entries = r.entries.slice(0, 30); }).catch(() => {});
  });
  const norm = (s) => s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "");
  const cmds = $derived(q ? COMMANDS.filter((c) => norm(c.label).includes(norm(q))) : COMMANDS.slice(0, 3));
  const items = $derived([
    ...entries.map((e) => ({ type: "entry", e })),
    ...cmds.map((c) => ({ type: "cmd", c })),
  ]);
  $effect(() => { items.length; if (idx >= items.length) idx = Math.max(0, items.length - 1); });
  $effect(() => { q; idx = 0; });

  async function act(item, how = "open") {
    if (!item) return;
    if (item.type === "cmd") { onClose(); onCommand(item.c.cmd); return; }
    const e = item.e;
    if (how === "open") { onClose(); onOpen(e.id); return; }
    if (how === "site") {
      if (!e.url) return notify("Cet élément n'a pas d'adresse de site", "error");
      onClose();
      try { await call("open_entry_url", { id: e.id }); } catch (x) { notify(x, "error"); }
      return;
    }
    const ok = how === "password" ? await copy(e.id, "password", "Mot de passe")
      : how === "username" ? await copy(e.id, "username", "Identifiant")
      : await copy(e.id, "totp", "Code 2FA");
    if (ok) onClose();
  }

  function key(ev) {
    const mod = ev.ctrlKey || ev.metaKey;
    const k = ev.key.toLowerCase();
    if (ev.key === "Escape") { ev.preventDefault(); onClose(); }
    else if (ev.key === "ArrowDown") { ev.preventDefault(); idx = Math.min(items.length - 1, idx + 1); scroll(); }
    else if (ev.key === "ArrowUp") { ev.preventDefault(); idx = Math.max(0, idx - 1); scroll(); }
    else if (ev.key === "Enter") { ev.preventDefault(); act(items[idx], mod ? "password" : ev.shiftKey ? "site" : ev.altKey ? "username" : "open"); }
    else if (mod && k === "c" && !window.getSelection()?.toString() && input.selectionStart === input.selectionEnd) { ev.preventDefault(); act(items[idx], "password"); }
    else if (mod && k === "b") { ev.preventDefault(); act(items[idx], "username"); }
    else if (mod && k === "t") { ev.preventDefault(); act(items[idx], "totp"); }
  }
  function scroll() { setTimeout(() => document.querySelector(".pal .on")?.scrollIntoView({ block: "nearest" }), 0); }
</script>

<div class="modal-bg pal-bg" role="presentation" onclick={onClose}>
  <div class="pal card" use:trap role="dialog" aria-modal="true" aria-label="Palette de commandes" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
    <div class="row search">
      <span aria-hidden="true">🔍</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:this={input} bind:value={q} onkeydown={key} autofocus placeholder="Rechercher un élément ou une action…"
        role="combobox" aria-expanded="true" aria-controls="pal-list" aria-activedescendant={items.length ? `pal-${idx}` : undefined} autocomplete="off" />
      <kbd>Échap</kbd>
    </div>
    <div class="list" id="pal-list" role="listbox">
      {#each items as it, i (it.type === "entry" ? it.e.id : it.c.cmd)}
        <div id="pal-{i}" class="item" class:on={i === idx} role="option" aria-selected={i === idx} tabindex="-1"
          onmousemove={() => (idx = i)} onclick={() => act(it)} onkeydown={() => {}}>
          {#if it.type === "entry"}
            <Logo title={it.e.title} url={it.e.url} small />
            <span class="grow txt"><b>{it.e.title}</b><span class="muted">{it.e.username || it.e.url || KINDS[it.e.kind]?.label}</span></span>
            {#if i === idx && it.e.kind === "login"}
              <span class="acts">
                <button class="icon ghost" title="Copier l'identifiant (Ctrl+B)" onclick={(x) => { x.stopPropagation(); act(it, "username"); }}>👤</button>
                <button class="icon ghost" title="Copier le mot de passe (Ctrl+Entrée)" onclick={(x) => { x.stopPropagation(); act(it, "password"); }}>🔑</button>
                {#if it.e.has_totp}<button class="icon ghost" title="Copier le code 2FA (Ctrl+T)" onclick={(x) => { x.stopPropagation(); act(it, "totp"); }}>⏱️</button>{/if}
                {#if it.e.url}<button class="icon ghost" title="Ouvrir le site (Maj+Entrée)" onclick={(x) => { x.stopPropagation(); act(it, "site"); }}>↗</button>{/if}
              </span>
            {/if}
          {:else}
            <span class="cmdicon" aria-hidden="true">{it.c.icon}</span>
            <span class="grow txt"><b>{it.c.label}</b></span>
            {#if it.c.keys}<kbd>{it.c.keys}</kbd>{/if}
          {/if}
        </div>
      {:else}
        <p class="muted none">Aucun résultat.</p>
      {/each}
    </div>
    <div class="foot muted">
      <span><kbd>↑</kbd><kbd>↓</kbd> choisir</span>
      <span><kbd>Entrée</kbd> ouvrir</span>
      <span><kbd>Ctrl+Entrée</kbd> copier le mot de passe</span>
      <span><kbd>Ctrl+B</kbd> identifiant</span>
      <span><kbd>Ctrl+T</kbd> 2FA</span>
      <span><kbd>Maj+Entrée</kbd> site</span>
    </div>
  </div>
</div>

<style>
  .pal-bg { place-items: start center; padding-top: 12vh; }
  .pal { width: min(620px, 94vw); padding: 0; overflow: hidden; }
  .search { padding: 10px 14px; border-bottom: 1px solid var(--line); }
  .search input { border: none; background: transparent; font-size: 16px; padding: 6px 0; }
  .list { max-height: 50vh; overflow-y: auto; padding: 6px; }
  .item { display: flex; gap: 12px; align-items: center; padding: 8px 10px; border-radius: 9px; cursor: pointer; min-height: 48px; }
  .item.on { background: color-mix(in srgb, var(--accent) 16%, transparent); }
  .txt { display: flex; flex-direction: column; min-width: 0; }
  .txt > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .txt .muted { font-size: 12px; }
  .cmdicon { width: 34px; text-align: center; font-size: 18px; }
  .acts { display: flex; gap: 2px; }
  .acts button { padding: 4px 7px; }
  kbd { font: 11px/1 "Cascadia Mono", Consolas, monospace; border: 1px solid var(--line); border-bottom-width: 2px; border-radius: 5px; padding: 3px 5px; color: var(--muted); background: var(--bg); margin-right: 3px; }
  .foot { display: flex; flex-wrap: wrap; gap: 6px 14px; padding: 8px 14px; border-top: 1px solid var(--line); font-size: 11px; }
  .none { padding: 14px; text-align: center; }
  @media (max-width: 760px) { .foot { display: none; } .pal-bg { padding-top: 4vh; } }
</style>
