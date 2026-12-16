<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";

  import { formatEta } from "../format";
  import {
    displayOrder,
    fileName,
    isCollapsed,
    isoSource,
    itemLabel,
    itemState,
    jobEtaSecs,
    jobPercent,
    overallEtaSecs,
    overallPercent,
    phaseHint,
    statusLabel,
    type IsoExportState,
  } from "../queue";
  import type { Job, Queue } from "../types";

  let {
    queue,
    onPause,
    onCancel,
    onRemove,
    onMove,
    onRetry,
    onRescue = () => {},
    onRescueSectors = () => {},
    onRemoveFinished = () => {},
    iso = null,
    onIso = () => {},
    onIsoCancel = () => {},
  }: {
    queue: Queue;
    onPause: (paused: boolean) => void;
    onCancel: (id: number) => void;
    onRemove: (id: number) => void;
    onMove: (id: number, delta: number) => void;
    onRetry: (id: number) => void;
    onRescue?: (id: number) => void;
    onRescueSectors?: (id: number) => void;
    onRemoveFinished?: () => void;
    iso?: IsoExportState | null;
    onIso?: (job: Job) => void;
    onIsoCancel?: () => void;
  } = $props();

  function isoPercent(p: IsoExportState["progress"]): number {
    if (!p || p.total <= 0) return 0;
    return Math.min(100, Math.round((p.written / p.total) * 100));
  }

  /** Newest on top; the arrows move a job visually (later = up). */
  let shown = $derived(displayOrder(queue.jobs));
  let doneCount = $derived(queue.jobs.filter((j) => j.status === "done").length);
  const expanded = new SvelteSet<number>();
  function toggle(id: number) {
    if (expanded.has(id)) expanded.delete(id);
    else expanded.add(id);
  }

  let overall = $derived(Math.round(overallPercent(queue)));
  let eta = $derived(overallEtaSecs(queue));
  const running = (s: string) => s === "encoding" || s === "reading";
  let busy = $derived(queue.jobs.some((j) => running(j.status)));
</script>

<section class="card" aria-label="Gesamtfortschritt">
  <div class="row">
    <strong>Gesamt: {overall} %</strong>
    <span class="muted">
      {queue.paused ? "pausiert" : busy ? formatEta(eta) : "nichts in Arbeit"} · {queue.jobs.length}
      Job(s)
    </span>
    {#if doneCount > 0}
      <button type="button" class="ghost" onclick={() => onRemoveFinished()}>
        Aufräumen ({doneCount} fertig)
      </button>
    {/if}
    <button type="button" class="ghost" onclick={() => onPause(!queue.paused)}>
      {queue.paused ? "Fortsetzen" : "Pausieren"}
    </button>
  </div>
  <div
    class="bar"
    role="progressbar"
    aria-valuenow={overall}
    aria-valuemin="0"
    aria-valuemax="100"
    aria-label="Gesamtfortschritt"
  >
    <div class="fill" style:width="{overall}%"></div>
  </div>
</section>

{#if queue.jobs.length === 0}
  <p class="muted">Die Warteschlange ist leer. Unter „Neue Disc“ eine Quelle einlesen.</p>
{/if}

{#each shown as j, ji (j.id)}
  {@const folded = isCollapsed(j, expanded)}
  <article class="card job" class:folded>
    <header class="row">
      <div class="title">
        <h2>{j.label}</h2>
        <span class="muted">
          {j.profile
            ? `${j.profile.codec === "h265" ? "H.265" : "H.264"} · ${j.profile.container.toUpperCase()}`
            : "Verlustfrei · MKV"} · {j.items.length} Datei(en)
        </span>
      </div>
      <span class="chip {j.status}">{statusLabel(j.status)}</span>
      {#if j.rescueSectors}<span class="chip rescue">Sektorgenau</span>
      {:else if j.rescue}<span class="chip rescue">Rettungsmodus</span>{/if}
      <div class="actions">
        {#if j.status === "done"}
          <button
            type="button"
            class="ghost"
            aria-expanded={!folded}
            aria-label={`Job ${j.id} ${folded ? "aufklappen" : "einklappen"}`}
            onclick={() => toggle(j.id)}
          >
            {folded ? "Details" : "Einklappen"}
          </button>
        {/if}
        <button
          type="button"
          class="icon"
          aria-label={`Job ${j.id} nach oben`}
          disabled={ji === 0}
          onclick={() => onMove(j.id, 1)}
        >
          ↑
        </button>
        <button
          type="button"
          class="icon"
          aria-label={`Job ${j.id} nach unten`}
          disabled={ji === shown.length - 1}
          onclick={() => onMove(j.id, -1)}
        >
          ↓
        </button>
        {#if j.status === "failed" || j.status === "cancelled"}
          <button
            type="button"
            class="ghost"
            aria-label={`Job ${j.id} erneut versuchen`}
            onclick={() => onRetry(j.id)}
          >
            Erneut
          </button>
        {/if}
        {#if j.rescuable && (j.status === "failed" || j.status === "cancelled")}
          <button
            type="button"
            class="ghost"
            aria-label={`Job ${j.id} mit Lücken retten`}
            title="Springt über unlesbare Stellen; die Datei kann kurze Lücken oder Bildfehler haben."
            onclick={() => onRescue(j.id)}
          >
            Mit Lücken retten
          </button>
        {/if}
        {#if (j.rescuable || (j.rescue && !j.rescueSectors)) && (j.status === "failed" || j.status === "cancelled")}
          <button
            type="button"
            class="ghost"
            aria-label={`Job ${j.id} sektorgenau retten`}
            title="Liest die Disc Sektor für Sektor; nur unlesbare Sektoren fehlen. Langsamer, höchstens 30 Minuten pro Titel."
            onclick={() => onRescueSectors(j.id)}
          >
            Sektorgenau retten
          </button>
        {/if}
        {#if running(j.status) || j.status === "waiting" || j.status === "staged"}
          <button
            type="button"
            class="ghost"
            aria-label={`Job ${j.id} abbrechen`}
            onclick={() => onCancel(j.id)}
          >
            Abbrechen
          </button>
        {:else}
          <button
            type="button"
            class="ghost"
            aria-label={`Job ${j.id} entfernen`}
            onclick={() => onRemove(j.id)}
          >
            Entfernen
          </button>
        {/if}
      </div>
    </header>
    {#if isoSource(j)}
      <div class="iso">
        <button
          type="button"
          class="ghost"
          disabled={iso?.running ?? false}
          onclick={() => onIso(j)}
        >
          Als ISO sichern
        </button>
        <span class="muted">ISO ist nichts für Jellyfin – nur zum Aufheben/Mounten.</span>
        {#if iso && iso.jobId === j.id}
          {#if iso.running}
            <div class="iso-progress">
              <div
                class="bar thin"
                role="progressbar"
                aria-valuenow={isoPercent(iso.progress)}
                aria-valuemin="0"
                aria-valuemax="100"
                aria-label="ISO-Fortschritt"
              >
                <div class="fill" style:width="{isoPercent(iso.progress)}%"></div>
              </div>
              <span class="mono">{isoPercent(iso.progress)} %</span>
              <button type="button" class="ghost" onclick={() => onIsoCancel()}>Abbrechen</button>
            </div>
          {:else if iso.result}
            <p class="ok" role="status">{iso.result}</p>
          {:else if iso.error}
            <p class="alert" role="alert">{iso.error}</p>
          {/if}
        {/if}
      </div>
    {/if}
    {#if !folded}
      <div
        class="bar thin"
        role="progressbar"
        aria-valuenow={Math.round(jobPercent(j))}
        aria-valuemin="0"
        aria-valuemax="100"
        aria-label={`Fortschritt ${j.label}`}
      >
        <div class="fill" style:width="{jobPercent(j)}%"></div>
      </div>
      <ul class="items">
        {#each j.items as it, i (i)}
          {@const st = itemState(j, i)}
          <li class={st}>
            <span class="dot" aria-hidden="true"></span>
            <span class="mono">{fileName(it.output)}</span>
            <span class="muted">{itemLabel(j, i)}</span>
          </li>
        {/each}
      </ul>
      {#if phaseHint(j)}<p class="muted">{phaseHint(j)}</p>{/if}
      {#if running(j.status)}<span class="muted">{formatEta(jobEtaSecs(j))}</span>{/if}
      {#if j.error}<p class="alert" role="alert">{j.error}</p>{/if}
    {/if}
    {#if j.log.length > 0}
      <details class="muted">
        <summary>Protokoll</summary>
        <pre class="log">{j.log.join("\n")}</pre>
      </details>
    {/if}
    {#if j.warnings.length > 0}
      <details class="muted">
        <summary>{j.warnings.length} Hinweis(e)</summary>
        <ul>
          {#each j.warnings as w, wi (wi)}<li>{w}</li>{/each}
        </ul>
      </details>
    {/if}
  </article>
{/each}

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
    gap: 12px;
  }
  .job.folded {
    gap: 6px;
    padding-top: 10px;
    padding-bottom: 10px;
  }
  .row strong {
    margin-right: auto;
  }
  .title {
    flex: 1 1 260px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }
  .actions {
    display: flex;
    gap: 6px;
  }
  .bar {
    height: 10px;
    border-radius: 5px;
    background: var(--s2);
    overflow: hidden;
  }
  .bar.thin {
    height: 6px;
  }
  .fill {
    height: 100%;
    background: var(--ac);
    transition: width 0.3s;
  }
  .chip {
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
    background: var(--s2);
    color: var(--mu);
  }
  .chip.encoding,
  .chip.staged {
    background: var(--ac-soft);
    color: var(--ac-ink);
  }
  .chip.reading {
    background: var(--info-soft);
    color: var(--info);
  }
  .chip.done {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .chip.rescue {
    background: var(--ac-soft);
    color: var(--ac-ink);
  }
  .chip.failed {
    background: var(--err-soft);
    color: var(--err);
  }
  .items {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
  }
  .items li {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) 80px;
    align-items: center;
    gap: 10px;
  }
  .items li.waiting {
    color: var(--mu);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--line);
  }
  li.done .dot {
    background: var(--ok);
  }
  li.current .dot {
    background: var(--ac);
  }
  .mono {
    font-family: var(--font-mono);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .muted {
    margin: 0;
    color: var(--mu);
    font-size: 13px;
  }
  .iso {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  .iso-progress {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: 1 1 240px;
  }
  .iso-progress .bar {
    flex: 1;
  }
  .ok {
    margin: 0;
    color: var(--ok);
    font-size: 13px;
  }
  .ghost,
  .icon {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
  .icon {
    min-width: 44px;
    padding: 0;
  }
  button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .log {
    margin: 6px 0 0;
    padding: 10px;
    border-radius: var(--radius-control);
    background: var(--s2);
    font-family: var(--font-mono);
    font-size: 12px;
    white-space: pre-wrap;
  }
  .alert {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
</style>
