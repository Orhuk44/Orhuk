<script>
  import { call, strengthLabel } from "../api.svelte.js";
  let { password } = $props();
  let report = $state(null);
  const colors = ["var(--danger)", "var(--danger)", "var(--warn)", "var(--ok)", "var(--ok)"];
  $effect(() => {
    const p = password;
    if (!p) { report = null; return; }
    call("password_strength", { password: p }).then((r) => (report = r));
  });
</script>

{#if report}
  <div class="meter"><div style="width:{(report.score + 1) * 20}%;background:{colors[report.score]}"></div></div>
  <div class="muted" style="font-size:12px;margin-top:4px">{strengthLabel[report.strength]} · ~{Math.round(report.bits)} bits</div>
{/if}
