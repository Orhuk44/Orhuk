<script>
  // Erreur compréhensible : ce qui s'est passé, puis comment corriger.
  import { explain } from "./errors.js";
  let { error } = $props();
  const x = $derived(error ? explain(error) : null);
</script>

{#if x}
  <div class="err" role="alert">
    <div class="t">⚠️ {x.text}</div>
    {#if x.hint}<div class="h">💡 {x.hint}</div>{/if}
  </div>
{/if}

<style>
  .err { margin-top: 12px; border: 1px solid color-mix(in srgb, var(--danger) 55%, transparent); background: color-mix(in srgb, var(--danger) 9%, transparent); border-radius: 10px; padding: 10px 12px; animation: shake .3s; }
  .t { color: var(--danger); font-weight: 600; }
  .h { margin-top: 4px; font-size: 13px; line-height: 1.45; }
  @keyframes shake { 25% { transform: translateX(-4px); } 75% { transform: translateX(4px); } }
</style>
