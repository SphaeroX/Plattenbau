<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onDestroy, onMount } from "svelte";

  import {
    analyzeSource,
    cancelAnalyze,
    cancelExport,
    ejectDrive,
    exportTitles,
    listDrives,
    onAnalyzeProgress,
    onDrivesChanged,
    onExportProgress,
  } from "../api";
  import DriveList from "../components/DriveList.svelte";
  import ExportProgress from "../components/ExportProgress.svelte";
  import TitleTable from "../components/TitleTable.svelte";
  import { session } from "../session.svelte";
  import type { DriveInfo, ExportProgressData } from "../types";

  let mode: "drive" | "folder" = $state("drive");
  let drives: DriveInfo[] = $state([]);
  let busy = $state(false);
  let progress = $state({ done: 0, total: 0 });
  let error: string | null = $state(null);
  let exporting = $state(false);
  let exportProgress: ExportProgressData | null = $state(null);
  let exportedFiles: string[] = $state([]);
  let unlisten: (() => void)[] = [];

  onMount(async () => {
    unlisten.push(await onAnalyzeProgress((p) => (progress = p)));
    unlisten.push(await onExportProgress((p) => (exportProgress = p)));
    unlisten.push(await onDrivesChanged((d) => (drives = d)));
    drives = await listDrives();
    if (drives.length === 0) mode = "folder";
  });

  async function analyzeDrive(d: DriveInfo) {
    await analyze(d.path, d.label ?? undefined);
    session.fromDrive = true;
  }

  async function eject(d: DriveInfo) {
    error = null;
    try {
      await ejectDrive(d.letter);
    } catch (e) {
      error = String(e);
    }
  }
  onDestroy(() => unlisten.forEach((u) => u()));

  let selected = $derived(session.analysis?.titles.filter((t) => t.selected) ?? []);
  let canExport = $derived(!busy && !exporting && selected.length > 0 && session.targetDir !== "");

  async function pickTarget() {
    const path = await open({ directory: true, title: "Archiv-Ordner wählen" });
    if (typeof path === "string") session.targetDir = path;
  }

  async function startExport() {
    if (!session.analysis) return;
    exporting = true;
    error = null;
    exportedFiles = [];
    exportProgress = null;
    try {
      const result = await exportTitles({
        titles: $state.snapshot(selected),
        targetDir: session.targetDir,
        sourceName: session.analysis.name,
      });
      exportedFiles = result.files;
    } catch (e) {
      error = String(e);
    } finally {
      exporting = false;
      exportProgress = null;
    }
  }

  async function analyze(path: string, name?: string) {
    busy = true;
    error = null;
    progress = { done: 0, total: 0 };
    try {
      session.analysis = await analyzeSource(path, name);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function pickFolder() {
    const path = await open({
      directory: true,
      title: "DVD-Ordner oder Ordner mit Videodateien wählen",
    });
    if (typeof path === "string") await analyze(path);
  }

  async function pickFile() {
    const path = await open({
      title: "ISO- oder Videodatei wählen",
      filters: [
        {
          name: "DVD-Abbild / Video",
          extensions: ["iso", "mkv", "mp4", "m4v", "avi", "mpg", "ts"],
        },
      ],
    });
    if (typeof path === "string") await analyze(path);
  }

  let progressText = $derived(
    progress.total > 0 ? `${progress.done} von ${progress.total}` : `${progress.done}`,
  );
</script>

<header class="head">
  <span class="eyebrow">Schritt 1 von 3</span>
  <h1>Neue Disc einlesen</h1>
</header>

<section class="card" aria-label="Quelle">
  <div class="row between">
    <h2>Quelle</h2>
    <div class="seg" role="group" aria-label="Quellart">
      <button type="button" aria-pressed={mode === "drive"} onclick={() => (mode = "drive")}>
        Laufwerk
      </button>
      <button type="button" aria-pressed={mode === "folder"} onclick={() => (mode = "folder")}>
        Ordner
      </button>
    </div>
  </div>
  {#if mode === "drive"}
    <DriveList {drives} {busy} onAnalyze={analyzeDrive} onEject={eject} />
  {:else}
    <div class="row">
      <button type="button" class="btn" onclick={pickFolder} disabled={busy}>
        Ordner wählen …
      </button>
      <button type="button" class="btn" onclick={pickFile} disabled={busy}>
        ISO- oder Videodatei …
      </button>
    </div>
  {/if}
  <p class="hint">
    Kopiergeschützte DVDs (CSS) werden entschlüsselt. Titel, bei denen das nicht gelingt, werden
    ausgegraut angezeigt.
  </p>
  {#if session.analysis}
    <div class="source">
      <span class="mono">{session.analysis.name}</span>
      <span class="muted">{session.analysis.path}</span>
    </div>
  {/if}
  {#if busy}
    <div class="row" role="status">
      <span>Analysiere Titel {progressText} …</span>
      <button type="button" class="btn" onclick={() => cancelAnalyze()}>Abbrechen</button>
    </div>
  {/if}
  {#if error}
    <p class="alert" role="alert">{error}</p>
  {/if}
  {#if session.analysis && session.analysis.warnings.length > 0}
    <ul class="warn">
      {#each session.analysis.warnings as w, i (i)}<li>{w}</li>{/each}
    </ul>
  {/if}
</section>

<section class="card" aria-label="Ziel">
  <h2>Ziel</h2>
  <label for="ziel" class="muted">Archiv-Ordner</label>
  <div class="row">
    <input
      id="ziel"
      class="path"
      type="text"
      bind:value={session.targetDir}
      placeholder="z. B. F:\Archiv"
    />
    <button type="button" class="btn" onclick={pickTarget}>Durchsuchen …</button>
  </div>
</section>

{#if session.analysis}
  <TitleTable
    bind:titles={session.analysis.titles}
    unreadable={session.analysis.unreadable ?? []}
  />
{/if}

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

<footer class="foot">
  <button
    type="button"
    class="secondary"
    disabled={!session.analysis || busy}
    onclick={() => (session.page = "match")}
  >
    Weiter: Serie erkennen
  </button>
  <button type="button" class="primary" disabled={!canExport} onclick={startExport}>
    {exporting ? "Exportiere …" : `Verlustfrei exportieren (${selected.length})`}
  </button>
</footer>

<style>
  .between {
    justify-content: space-between;
  }
  .seg {
    display: flex;
    padding: 3px;
    border-radius: 9px;
    background: var(--s2);
  }
  .seg button {
    min-height: 34px;
    padding: 0 14px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--mu);
    cursor: pointer;
  }
  .seg button[aria-pressed="true"] {
    background: var(--s1);
    color: var(--tx);
    font-weight: 600;
  }
  .hint {
    margin: 0;
    padding: 6px 10px;
    border-radius: var(--radius-control);
    background: var(--info-soft);
    color: var(--info);
    font-size: 12px;
    align-self: flex-start;
  }
  .path {
    flex-grow: 1;
    min-width: 0;
    min-height: 44px;
    box-sizing: border-box;
    padding: 0 12px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
    font-family: var(--font-mono);
    font-size: 13px;
  }
  .files {
    margin: 0;
    padding-left: 18px;
    font-size: 13px;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 10px;
  }
  .secondary {
    min-height: 44px;
    padding: 0 18px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    font-weight: 600;
    cursor: pointer;
  }
  .secondary:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .primary {
    min-height: 44px;
    padding: 0 20px;
    border: 0;
    border-radius: var(--radius-control);
    background: var(--ac);
    color: var(--on-ac);
    font-weight: 600;
    cursor: pointer;
  }
  .primary:disabled {
    opacity: 0.45;
    cursor: default;
  }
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
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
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
    opacity: 0.5;
    cursor: default;
  }
  .source {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 14px;
    border-radius: 10px;
    background: var(--s2);
  }
  .mono {
    font-family: var(--font-mono);
    font-weight: 500;
  }
  .muted {
    font-size: 13px;
    color: var(--mu);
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
    padding-left: 18px;
    color: var(--mu);
    font-size: 13px;
  }
</style>
