<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { call, toast } from "./api.svelte.js";
  import Setup from "./lib/Setup.svelte";
  import Unlock from "./lib/Unlock.svelte";
  import Vault from "./lib/Vault.svelte";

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
  <div class="center muted">Chargement…</div>
{:else if !status.exists}
  <Setup onDone={refresh} />
{:else if !status.unlocked}
  <Unlock totpRequired={status.totp_required} onDone={refresh} />
{:else}
  <Vault onLock={refresh} />
{/if}

{#if toast.text}
  <div class="toast {toast.kind}">{toast.text}</div>
{/if}

<style>
  .toast {
    position: fixed; bottom: 20px; left: 50%; transform: translateX(-50%);
    background: var(--bg3); border: 1px solid var(--line); padding: 10px 18px;
    border-radius: 99px; box-shadow: 0 6px 24px #0008; z-index: 100; max-width: 90vw;
  }
  .toast.error { border-color: var(--danger); color: var(--danger); }
</style>
