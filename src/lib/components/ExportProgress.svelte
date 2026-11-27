<script lang="ts">
  import { formatEta } from "../format";
  import type { ExportProgressData } from "../types";

  let { progress, onCancel }: { progress: ExportProgressData; onCancel: () => void } = $props();

  let pct = $derived(Math.round(progress.percent));
</script>

<section class="card" aria-label="Exportfortschritt">
  <div class="row">
    <strong>Titel {progress.titleNumber} ({progress.index + 1} von {progress.count})</strong>
    <span class="pct">{pct} %</span>
  </div>
  <div
    class="bar"
    role="progressbar"
    aria-valuenow={pct}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-label="Fortschritt des aktuellen Titels"
  >
    <div class="fill" style:width="{pct}%"></div>
  </div>
  <div class="row">
    <span class="muted">
      {formatEta(progress.etaSecs)}{progress.speed ? ` · ${progress.speed.toFixed(1)}×` : ""}
    </span>
    <button type="button" class="btn" onclick={onCancel}>Abbrechen</button>
  </div>
</section>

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
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  .pct {
    font-family: var(--font-mono);
  }
  .bar {
    height: 10px;
    border-radius: 5px;
    background: var(--s2);
    overflow: hidden;
  }
  .fill {
    height: 10px;
    background: var(--ac);
    transition: width 0.3s;
  }
  .muted {
    font-size: 13px;
    color: var(--mu);
  }
  .btn {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
</style>
