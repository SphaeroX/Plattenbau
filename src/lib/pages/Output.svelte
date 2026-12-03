<script lang="ts">
  import { onMount } from "svelte";

  import {
    applyTrackRules,
    cancelExport,
    encoderInfo,
    estimateSize,
    queueAdd,
    onExportProgress,
    previewTargets,
  } from "../api";
  import ExportProgress from "../components/ExportProgress.svelte";
  import ProfilePicker from "../components/ProfilePicker.svelte";
  import TrackPicker from "../components/TrackPicker.svelte";
  import { session } from "../session.svelte";
  import type { Collision, ExportProgressData, HwEncoder, MediaRef, TargetInfo } from "../types";

  let exporting = $state(false);
  let exportProgress: ExportProgressData | null = $state(null);
  let exportedFiles: string[] = $state([]);
  let warnings: string[] = $state([]);
  let error: string | null = $state(null);
  let targets: TargetInfo[] = $state([]);
  let collision: Collision = $state("skip");
  let hardware: HwEncoder[] = $state([]);
  let sizeMb: number | null = $state(null);

  let media: MediaRef | null = $derived(
    session.selection
      ? {
          kind: session.selection.kind,
          title: session.selection.title,
          year: session.selection.year,
        }
      : null,
  );

  onMount(() => {
    const un = onExportProgress((p) => (exportProgress = p));
    encoderInfo()
      .then((i) => (hardware = i.hardware))
      .catch(() => (hardware = []));
    // Pre-select tracks with the language filter once per source.
    const a = session.analysis;
    if (a && a.titles.every((t) => !t.tracks)) {
      applyTrackRules($state.snapshot(a.titles))
        .then((titles) => {
          if (session.analysis === a) a.titles = titles;
        })
        .catch((e) => (error = String(e)));
    }
    return () => {
      un.then((f) => f());
    };
  });

  $effect(() => {
    const plan = session.plan ? $state.snapshot(session.plan) : null;
    const m = media;
    const targetDir = session.targetDir;
    const mediaDir = session.mediaDir || null;
    const episodes = $state.snapshot(session.season?.episodes ?? []);
    if (!plan || !m || !targetDir) {
      targets = [];
      return;
    }
    const profile = $state.snapshot(session.profile);
    previewTargets({ plan, targetDir, media: m, mediaDir, episodes, profile })
      .then((t) => (targets = t))
      .catch(() => (targets = []));
  });

  $effect(() => {
    const plan = session.plan ? $state.snapshot(session.plan) : null;
    const titles = session.analysis ? $state.snapshot(session.analysis.titles) : [];
    const profile = $state.snapshot(session.profile);
    if (!plan) return;
    estimateSize({ titles, plan, profile })
      .then((s) => (sizeMb = s))
      .catch(() => (sizeMb = null));
  });

  let existingCount = $derived(targets.filter((t) => t.exists).length);
  let fileCount = $derived(targets.filter((t) => t.path).length);

  async function enqueue() {
    if (!session.plan || !session.analysis || !media) return;
    exporting = true;
    error = null;
    exportedFiles = [];
    warnings = [];
    try {
      const sel = session.selection;
      const label = sel
        ? sel.kind === "series"
          ? `${sel.title}${sel.year ? ` (${sel.year})` : ""} · Staffel ${sel.season} · Disc ${sel.disc}`
          : `${sel.title}${sel.year ? ` (${sel.year})` : ""}`
        : session.analysis.name;
      await queueAdd({
        label,
        fromDrive: session.fromDrive,
        plan: $state.snapshot(session.plan),
        titles: $state.snapshot(session.analysis.titles),
        targetDir: session.targetDir,
        media,
        mediaDir: session.mediaDir || null,
        episodes: $state.snapshot(session.season?.episodes ?? []),
        collision,
        series: session.selection?.series ? $state.snapshot(session.selection.series) : null,
        season: session.season ? $state.snapshot(session.season) : null,
        movie: session.selection?.movie ? $state.snapshot(session.selection.movie) : null,
        profile: $state.snapshot(session.profile),
      });
      session.page = "queue";
    } catch (e) {
      error = String(e);
    } finally {
      exporting = false;
      exportProgress = null;
    }
  }
</script>

<header class="head">
  <span class="eyebrow">Schritt 3 von 3</span>
  <h1>Ausgabe wählen</h1>
</header>

{#if !session.plan || !session.analysis}
  <p class="muted">
    Bitte zuerst unter „Zuordnung“ Serie oder Film wählen und die Zuordnung prüfen.
  </p>
{:else}
  <ProfilePicker bind:profile={session.profile} {hardware} {sizeMb} />
  <TrackPicker bind:titles={session.analysis.titles} />

  {#if error}<p class="alert" role="alert">{error}</p>{/if}
  {#each warnings as w, i (i)}<p class="warn">{w}</p>{/each}
  {#if exportProgress}
    <ExportProgress progress={exportProgress} onCancel={() => cancelExport()} />
  {/if}
  {#if exportedFiles.length > 0}
    <section class="card" aria-label="Ergebnis">
      <h2>Fertig: {exportedFiles.length} Datei(en) geschrieben</h2>
      <ul class="files">
        {#each exportedFiles as f (f)}<li class="mono">{f}</li>{/each}
      </ul>
    </section>
  {/if}

  <footer class="foot card">
    <span class="muted">
      {fileCount} Datei(en) · NFO, Poster &amp; Vorschaubilder werden mitgespeichert
    </span>
    <div class="row">
      {#if existingCount > 0}
        <label for="collision" class="muted">{existingCount} existieren bereits:</label>
        <select id="collision" bind:value={collision}>
          <option value="skip">Überspringen</option>
          <option value="rename">Umbenennen (… (2).mkv)</option>
          <option value="overwrite">Überschreiben</option>
        </select>
      {/if}
      <button type="button" class="ghost" onclick={() => (session.page = "match")}>Zurück</button>
      <button
        type="button"
        class="btn"
        disabled={exporting || !session.targetDir}
        title={session.targetDir ? "" : "Archiv-Ordner unter „Neue Disc“ wählen"}
        onclick={enqueue}
      >
        {exporting ? "Füge hinzu …" : "In Warteschlange"}
      </button>
    </div>
  </footer>
{/if}

<style>
  .head {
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
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .eyebrow {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ac-ink);
  }
  .card {
    padding: var(--space-card);
    border-radius: var(--radius-card);
    background: var(--s1);
    border: 1px solid var(--line);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }
  select {
    min-height: 44px;
    padding: 0 10px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
  }
  .btn {
    min-height: 44px;
    padding: 0 20px;
    border: 0;
    border-radius: var(--radius-control);
    background: var(--ac);
    color: var(--on-ac);
    font-weight: 600;
    cursor: pointer;
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .ghost {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
  .muted {
    margin: 0;
    color: var(--mu);
    font-size: 13px;
  }
  .alert {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
  .warn {
    margin: 0;
    padding: 8px 12px;
    border-radius: var(--radius-control);
    background: var(--info-soft);
    color: var(--info);
    font-size: 13px;
  }
  .files {
    margin: 0;
    padding-left: 18px;
    font-size: 13px;
  }
  .mono {
    font-family: var(--font-mono);
  }
</style>
