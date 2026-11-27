<script lang="ts">
  import type { DriveInfo } from "../types";

  let {
    drives,
    busy,
    onAnalyze,
    onEject,
  }: {
    drives: DriveInfo[];
    busy: boolean;
    onAnalyze: (d: DriveInfo) => void;
    onEject: (d: DriveInfo) => void;
  } = $props();
</script>

{#if drives.length === 0}
  <p class="muted">
    Kein DVD-Laufwerk gefunden. Ein USB-DVD-Laufwerk wird automatisch erkannt, sobald es
    angeschlossen ist – oder wähle oben „Ordner“.
  </p>
{:else}
  <ul class="drives">
    {#each drives as d (d.letter)}
      <li class="drive">
        <svg width="40" height="40" viewBox="0 0 44 44" aria-hidden="true">
          <circle cx="22" cy="22" r="19" fill="none" stroke="var(--mu)" stroke-width="2" />
          <circle
            cx="22"
            cy="22"
            r="6"
            fill="none"
            stroke={d.hasMedia ? "var(--ac)" : "var(--line)"}
            stroke-width="2"
          />
        </svg>
        <div class="info">
          {#if d.hasMedia}
            <span class="mono">{d.label ?? "Disc ohne Namen"}</span>
          {:else}
            <span class="muted">Keine Disc eingelegt</span>
          {/if}
          <span class="muted small">Laufwerk {d.letter}</span>
        </div>
        <button
          type="button"
          class="btn"
          disabled={!d.hasMedia || busy}
          aria-label={`Disc in ${d.letter} einlesen`}
          onclick={() => onAnalyze(d)}
        >
          Einlesen
        </button>
        <button
          type="button"
          class="btn"
          disabled={busy}
          aria-label={`Disc aus ${d.letter} auswerfen`}
          onclick={() => onEject(d)}
        >
          Auswerfen
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .drives {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .drive {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--s2);
  }
  .info {
    flex: 1 1 160px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .mono {
    font-family: var(--font-mono);
    font-weight: 500;
  }
  .muted {
    margin: 0;
    color: var(--mu);
  }
  .small {
    font-size: 13px;
  }
  .btn {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
