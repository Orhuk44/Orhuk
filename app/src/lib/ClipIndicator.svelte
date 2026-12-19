<script>
  // Retour visuel après une copie : compte à rebours jusqu'à l'effacement
  // automatique du presse-papier, avec un bouton pour effacer tout de suite.
  import { clip, clearClipboard } from "../api.svelte.js";
  let now = $state(Date.now());
  $effect(() => {
    clip.id;
    now = Date.now();
    const t = setInterval(() => { now = Date.now(); }, 200);
    return () => clearInterval(t);
  });
  const left = $derived(Math.max(0, clip.until - now));
  const visible = $derived(!!clip.label && left > 0);
  const pct = $derived(clip.secs ? (left / (clip.secs * 1000)) * 100 : 100);
</script>

{#if visible}
  {#key clip.id}
    <div class="clip" role="status" aria-live="polite">
      <span class="ok" aria-hidden="true">✓</span>
      <span class="grow">
        <b>{clip.label}</b>
        {#if clip.secs}<span class="muted"> · effacé dans {Math.ceil(left / 1000)} s</span>{/if}
      </span>
      {#if clip.secs}<button class="ghost" onclick={clearClipboard}>Effacer maintenant</button>{/if}
      {#if clip.secs}<div class="bar" style="width:{pct}%"></div>{/if}
    </div>
  {/key}
{/if}

<style>
  .clip {
    position: fixed; bottom: 18px; left: 50%; transform: translateX(-50%);
    display: flex; align-items: center; gap: 10px; overflow: hidden;
    background: var(--bg3); border: 1px solid var(--line); border-radius: 12px;
    padding: 8px 8px 8px 14px; box-shadow: 0 8px 28px #0008; z-index: 90;
    min-width: min(380px, 92vw); max-width: 92vw;
    animation: pop .22s cubic-bezier(.2, .9, .3, 1.3);
  }
  .ok { display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--ok); color: #fff; font-weight: 700; font-size: 13px; flex: none; }
  .clip button { font-size: 12px; padding: 5px 9px; color: var(--accent); }
  .bar { position: absolute; left: 0; bottom: 0; height: 3px; background: var(--accent); transition: width .2s linear; }
  :global(body.has-bulk) .clip { bottom: 86px; }
  @keyframes pop { from { opacity: 0; transform: translate(-50%, 12px) scale(.96); } }
</style>
