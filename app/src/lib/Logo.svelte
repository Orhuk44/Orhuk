<script>
  // Logo du site (favicon téléchargé par l'app et gardé en cache), sinon
  // une pastille colorée avec l'initiale.
  import { call } from "../api.svelte.js";
  import { avatarColor, initial } from "./kinds.js";
  import { getAppearance } from "./appearance.js";
  let { title = "", url = null, small = false } = $props();

  const cache = (globalThis.__logos ??= new Map());
  function hostOf(u) {
    if (!u) return null;
    try {
      const x = new URL(/^[a-z][a-z0-9+.-]*:\/\//i.test(u) ? u : `https://${u}`);
      return /^https?:$/.test(x.protocol) ? x.hostname.replace(/^www\./, "") : null;
    } catch { return null; }
  }
  let src = $state(null);
  $effect(() => {
    src = null;
    const host = hostOf(url);
    if (!host || !getAppearance().logos) return;
    if (!cache.has(host)) cache.set(host, call("favicon", { host }).catch(() => null));
    let alive = true;
    cache.get(host).then((d) => { if (alive) src = d; });
    return () => { alive = false; };
  });
</script>

{#if src}
  <span class="logo" class:sm={small} aria-hidden="true"><img {src} alt="" onerror={() => (src = null)} /></span>
{:else}
  <span class="avatar" class:sm={small} style="background:{avatarColor(title)}" aria-hidden="true">{initial(title)}</span>
{/if}

<style>
  .avatar, .logo { width: 48px; height: 48px; border-radius: 12px; display: grid; place-items: center; margin: 0 auto 10px; font-weight: 700; font-size: 20px; color: #fff; flex: none; }
  .logo { background: #fff; overflow: hidden; }
  .logo img { width: 70%; height: 70%; object-fit: contain; }
  .sm { width: 34px; height: 34px; font-size: 15px; border-radius: 9px; margin: 0; }
</style>
