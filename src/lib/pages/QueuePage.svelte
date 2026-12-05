<script lang="ts">
  import { onMount } from "svelte";

  import {
    onQueueChanged,
    queueCancel,
    queueGet,
    queueMove,
    queuePause,
    queueRemove,
    queueRemoveFinished,
    queueRetry,
    queueRetryRescue,
    queueRetryRescueSectors,
    saveReport,
  } from "../api";
  import QueueView from "../components/QueueView.svelte";
  import ShutdownToggle from "../components/ShutdownToggle.svelte";
  import {
    onShutdownChanged,
    shutdownAbort,
    shutdownGet,
    shutdownSet,
    type ShutdownState,
  } from "../power";
  import { resetSource, session } from "../session.svelte";

  let error: string | null = $state(null);
  let reportPath: string | null = $state(null);
  let shutdown: ShutdownState = $state({ armed: false, pendingSecs: null });

  async function report() {
    if (!session.targetDir) {
      error = "Kein Archivordner gewählt – Bericht kann nicht gespeichert werden.";
      return;
    }
    try {
      reportPath = await saveReport(session.targetDir);
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    queueGet()
      .then((q) => (session.queue = q))
      .catch((e) => (error = String(e)));
    const un = onQueueChanged((q) => (session.queue = q));
    // Without Tauri (tests) these calls fail; the box then simply stays off.
    shutdownGet()
      .then((s) => (shutdown = s))
      .catch(() => {});
    const unShutdown = onShutdownChanged((s) => (shutdown = s)).catch(() => null);
    return () => {
      un.then((f) => f());
      unShutdown.then((f) => f?.());
    };
  });

  const guard = (p: Promise<unknown>) => p.catch((e) => (error = String(e)));

  function nextDisc() {
    resetSource();
    session.page = "newDisc";
  }
</script>

<header class="head">
  <div>
    <span class="eyebrow">
      {session.queue.jobs.length} Jobs · {session.queue.jobs.filter((j) => j.status === "done")
        .length} fertig
    </span>
    <h1>Warteschlange</h1>
  </div>
  <div class="actions">
    <button type="button" class="ghost" onclick={report} disabled={session.queue.jobs.length === 0}>
      Bericht speichern
    </button>
    <ShutdownToggle
      armed={shutdown.armed}
      pendingSecs={shutdown.pendingSecs}
      onToggle={(armed) => guard(shutdownSet(armed).then((s) => (shutdown = s)))}
      onAbort={() => guard(shutdownAbort())}
    />
    <button type="button" class="btn" onclick={nextDisc}>+ Nächste Disc</button>
  </div>
</header>

{#if error}<p class="alert" role="alert">{error}</p>{/if}
{#if reportPath}<p class="ok" role="status">Bericht gespeichert: {reportPath}</p>{/if}

<QueueView
  queue={session.queue}
  onPause={(p) => guard(queuePause(p))}
  onCancel={(id) => guard(queueCancel(id))}
  onRemove={(id) => guard(queueRemove(id))}
  onMove={(id, d) => guard(queueMove(id, d))}
  onRetry={(id) => guard(queueRetry(id))}
  onRescue={(id) => guard(queueRetryRescue(id))}
  onRescueSectors={(id) => guard(queueRetryRescueSectors(id))}
  onRemoveFinished={() => guard(queueRemoveFinished())}
/>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 16px;
  }
  .head div {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  h1 {
    margin: 0;
    font-family: var(--font-head);
    font-size: 30px;
    font-weight: 600;
  }
  .eyebrow {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ac-ink);
  }
  .btn {
    min-height: 44px;
    padding: 0 18px;
    border: 0;
    border-radius: var(--radius-control);
    background: var(--ac);
    color: var(--on-ac);
    font-weight: 600;
    cursor: pointer;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 10px;
  }
  .ghost {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
  .ok {
    margin: 0;
    color: var(--ok);
    font-size: 13px;
  }
  .alert {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
</style>
