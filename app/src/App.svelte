<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { call, toast } from "./api.svelte.js";
  import Setup from "./lib/Setup.svelte";
  import Unlock from "./lib/Unlock.svelte";
  import Vault from "./lib/Vault.svelte";
  import ClipIndicator from "./lib/ClipIndicator.svelte";
  import UpdateBanner from "./lib/UpdateBanner.svelte";

  let status = $state(null);

  async function refresh() {
    status = await call("status");
  }

  onMount(() => {
    refresh();
    const un = listen("vault-locked", refresh);
    // Signale l'activité (pour le verrouillage automatique), au plus toutes les 10 s.
    let last = 0;
    const ping = () => {
      const now = Date.now();
      if (status?.unlocked && now - last > 10000) {
        last = now;
        call("touch");
      }
    };
    for (const ev of ["mousemove", "keydown", "pointerdown", "wheel"]) window.addEventListener(ev, ping, { passive: true });
    return () => un.then((f) => f());
  });
</script>

{#if !status}
  <div class="center muted" role="status">Chargement…</div>
{:else if !status.exists}
  <Setup onDone={refresh} />
{:else if !status.unlocked}
  <Unlock {status} onDone={refresh} />
{:else}
  <Vault onLock={refresh} />
{/if}

<ClipIndicator />
<UpdateBanner />
{#if toast.text}
  {#key toast.id}
    <div class="toast {toast.kind}" role={toast.kind === "error" ? "alert" : "status"} aria-live="polite">
      <div>{toast.text}</div>
      {#if toast.hint}<div class="hint">💡 {toast.hint}</div>{/if}
    </div>
  {/key}
{/if}

<style>
  .toast {
    position: fixed; top: 16px; left: 50%; transform: translateX(-50%);
    background: var(--bg3); border: 1px solid var(--line); padding: 10px 18px;
    border-radius: 14px; box-shadow: 0 6px 24px #0008; z-index: 100; max-width: min(520px, 92vw);
    animation: drop .22s cubic-bezier(.2, .9, .3, 1.2);
  }
  .toast.error { border-color: var(--danger); }
  .toast.error > div:first-child { color: var(--danger); font-weight: 600; }
  .hint { color: var(--text); font-size: 13px; margin-top: 4px; line-height: 1.4; }
  @keyframes drop { from { opacity: 0; transform: translate(-50%, -10px); } }
</style>
