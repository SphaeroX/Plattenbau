<script lang="ts">
  let {
    path,
    onOpen,
    error = null,
  }: { path: string | null; onOpen: () => void; error?: string | null } = $props();
</script>

{#if path}
  <section class="card" aria-label="Protokolldatei">
    <div class="row">
      <div class="text">
        <strong>Protokolldatei</strong>
        <span class="mono">{path}</span>
        <span class="muted">
          Hier steht, was Plattenbau getan und FFmpeg gemeldet hat – hilfreich, wenn ein Job
          scheitert oder hängt.
        </span>
      </div>
      <button type="button" class="ghost" onclick={onOpen}>Protokollordner öffnen</button>
    </div>
    {#if error}<p class="alert" role="alert">{error}</p>{/if}
  </section>
{/if}

<style>
  .card {
    padding: var(--space-card);
    border-radius: var(--radius-card);
    background: var(--s1);
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .text {
    flex: 1 1 320px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--mu);
    font-size: 13px;
  }
  .ghost {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
  .alert {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
</style>
