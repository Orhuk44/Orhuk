<script>
  import { call } from "../api.svelte.js";
  let { totpRequired, onDone } = $props();
  let pw = $state(""), code = $state(""), err = $state(""), busy = $state(false);

  async function submit(e) {
    e.preventDefault();
    err = ""; busy = true;
    try {
      await call("unlock", { password: pw, totpCode: totpRequired ? code : null });
      pw = ""; code = "";
      onDone();
    } catch (x) { err = x; } finally { busy = false; }
  }
</script>

<div class="center">
  <form class="card" style="width:min(380px,100%)" onsubmit={submit}>
    <div style="text-align:center;font-size:40px">🔒</div>
    <h1 style="text-align:center">Coffre verrouillé</h1>
    <label for="pw">Mot de passe maître</label>
    <!-- svelte-ignore a11y_autofocus -->
    <input id="pw" type="password" bind:value={pw} autofocus autocomplete="current-password" />
    {#if totpRequired}
      <label for="code">Code de ton application 2FA</label>
      <input id="code" bind:value={code} inputmode="numeric" maxlength="8" autocomplete="one-time-code" />
    {/if}
    <button class="primary" style="width:100%;margin-top:16px" disabled={busy || !pw}>{busy ? "Déverrouillage…" : "Déverrouiller"}</button>
    {#if err}<div class="error">{err}</div>{/if}
  </form>
</div>
