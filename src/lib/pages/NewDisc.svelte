<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onDestroy, onMount } from "svelte";

  import {
    analyzeSource,
    blurayBdplusFetch,
    blurayKeydbUpdate,
    blurayStatus,
    cancelAnalyze,
    cancelExport,
    ejectDrive,
    exportTitles,
    getSettings,
    listDrives,
    onAnalyzeProgress,
    onDrivesChanged,
    onExportProgress,
    saveSettings,
  } from "../api";
  import DriveList from "../components/DriveList.svelte";
  import ExportProgress from "../components/ExportProgress.svelte";
  import TitleTable from "../components/TitleTable.svelte";
  import UhdStatus from "../components/UhdStatus.svelte";
  import { session } from "../session.svelte";
  import type {
    BdPlusCode,
    BlurayLevel,
    BlurayStatus,
    DriveInfo,
    ExportProgressData,
  } from "../types";

  let mode: "drive" | "folder" = $state("drive");
  let drives: DriveInfo[] = $state([]);
  let busy = $state(false);
  let progress = $state({ done: 0, total: 0 });
  let error: string | null = $state(null);
  let exporting = $state(false);
  let exportProgress: ExportProgressData | null = $state(null);
  let exportedFiles: string[] = $state([]);
  let bluray = $state<BlurayStatus | null>(null);
  let lastPath: string | null = $state(null);
  let blurayNote: string | null = $state(null);
  let legalHint = $state(false);
  let bdplusBusy = $state(false);
  let bdplusNote: string | null = $state(null);
  let bdplusError: string | null = $state(null);

  function bdplusDate(code: BdPlusCode): string {
    return `${code.year.toString().padStart(4, "0")}-${code.month.toString().padStart(2, "0")}-${code.day.toString().padStart(2, "0")}`;
  }

  async function fetchBdplusTable() {
    const id = session.analysis?.discId;
    if (!id) return;
    bdplusBusy = true;
    bdplusNote = null;
    bdplusError = null;
    try {
      const saved = await blurayBdplusFetch(id);
      // Der Zustand oben stammt aus der Analyse; erst eine neue zeigt die Tabelle.
      bdplusNote = `${saved} Bitte die Disc neu analysieren.`;
    } catch (e) {
      bdplusError = String(e);
    } finally {
      bdplusBusy = false;
    }
  }
  let unlisten: (() => void)[] = [];

  onMount(async () => {
    unlisten.push(await onAnalyzeProgress((p) => (progress = p)));
    unlisten.push(await onExportProgress((p) => (exportProgress = p)));
    unlisten.push(await onDrivesChanged((d) => (drives = d)));
    drives = await listDrives();
    if (drives.length === 0) mode = "folder";
    bluray = await blurayStatus().catch(() => null);
    const settings = await getSettings().catch(() => null);
    legalHint = !!settings && !settings.blurayLegalAck;
  });

  async function dismissHint() {
    legalHint = false;
    try {
      const settings = await getSettings();
      settings.blurayLegalAck = true;
      await saveSettings(settings);
    } catch (e) {
      error = String(e);
    }
  }

  async function updateKeydb() {
    blurayNote = null;
    try {
      blurayNote = await blurayKeydbUpdate();
      bluray = await blurayStatus().catch(() => bluray);
    } catch (e) {
      error = String(e);
    }
  }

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
  let isBluray = $derived(session.analysis?.kind === "bluray");
  let discArt = $derived.by(() => {
    const kind = session.analysis?.kind;
    if (kind === "bdav") return "BDAV-Aufnahme";
    if (kind === "avchd") return "AVCHD";
    if (kind === "dvd") return "DVD";
    return null;
  });
  let levelTooLow = $derived(isBluray && (bluray?.level ?? "none") === "none");
  let allNeedKey = $derived(
    isBluray &&
      (session.analysis?.titles.length ?? 0) > 0 &&
      session.analysis!.titles.every((t) => t.needsKey),
  );
  let canExport = $derived(
    !busy &&
      !exporting &&
      selected.length > 0 &&
      session.targetDir !== "" &&
      !levelTooLow &&
      !allNeedKey,
  );

  const LEVELS: Record<BlurayLevel, string> = {
    none: "keine",
    metadataOnly: "nur Metadaten",
    aacs: "AACS",
    aacsBdPlus: "AACS+BD+",
    full: "vollständig",
    uhd: "UHD",
  };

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
    bdplusNote = null;
    bdplusError = null;
    lastPath = path;
    progress = { done: 0, total: 0 };
    try {
      session.analysis = await analyzeSource(path, name);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
      bluray = await blurayStatus().catch(() => bluray);
    }
  }

  async function pickFolder() {
    const path = await open({
      directory: true,
      title: "DVD- oder Blu-ray-Ordner wählen",
    });
    if (typeof path === "string") await analyze(path);
  }

  async function pickFile() {
    const path = await open({
      title: "ISO- oder Videodatei wählen",
      filters: [
        {
          name: "DVD-/Blu-ray-Abbild oder Video",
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

{#if legalHint}
  <section class="card hint" aria-label="Kopier-Hinweis">
    <p>
      Sie archivieren Ihre eigenen Discs – legale Privatkopien wie mit DVDFab. Die
      Schlüsseldatenbank und BD+-Material stammen aus der Community; keine Rechtsberatung.
    </p>
    <div class="row">
      <button type="button" class="btn" onclick={dismissHint}>Verstanden</button>
    </div>
  </section>
{/if}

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
  <p class="hint">DVD- oder Blu-ray-Ordner, ISO-Abbilder und Videodateien.</p>
  {#if session.analysis}
    <div class="source">
      <span class="mono">{session.analysis.name}</span>
      <span class="muted">{session.analysis.path}</span>
    </div>
    {#if isBluray}
      <dl class="disc">
        <dt>Disc-Art</dt>
        <dd>
          <span>Blu-ray</span>
          {#if session.analysis.threeD}
            <span class="chip" title="MVC: archiviert wird nur die Basis-View (2D)">3D</span>
          {/if}
          {#if session.analysis.uhd}
            <span class="chip">UHD</span>
            {#if session.analysis.uhd.hdr === "dolbyVision"}
              <span class="chip">Dolby Vision</span>
            {:else if session.analysis.uhd.hdr === "hdr10Plus"}
              <span class="chip">HDR10+</span>
            {:else if session.analysis.uhd.hdr === "hdr10" || session.analysis.uhd.hdr === "hlg"}
              <span class="chip">HDR</span>
            {/if}
          {/if}
          {#if session.analysis.mkbVersion !== null && session.analysis.mkbVersion !== undefined}
            <span class="mono">MKB {session.analysis.mkbVersion}</span>
          {/if}
          {#if bluray?.lastDisc?.discInf && !session.analysis.needsKey}
            <span
              class="chip"
              title="Die Disc-Wurzel enthält eine fremde disc.inf (Playlist-Hinweis)"
            >
              disc.inf
            </span>
          {/if}
        </dd>
        <dt>BD+</dt>
        <dd>
          {#if session.analysis.bdplus === "neededButUnavailable"}
            BD+ ohne Material – Bildfehler möglich
            {#if session.analysis.discId}
              <button class="secondary" disabled={bdplusBusy} onclick={fetchBdplusTable}>
                {bdplusBusy ? "holt Tabelle …" : "BD+-Tabelle holen"}
              </button>
            {/if}
            {#if bdplusNote}<span class="muted" role="status">{bdplusNote}</span>{/if}
            {#if bdplusError}<span class="alert" role="alert">{bdplusError}</span>{/if}
          {:else if session.analysis.bdplus === "vmReady" || session.analysis.bdplus === "tablesReady"}
            BD+ entschlüsselbar
          {:else}
            kein BD+
          {/if}
          {#if session.analysis.bdplusCode}
            <span class="mono" title="Aus dem SVM-Header, wie libbdplus">
              Gen {session.analysis.bdplusCode.generation} · {bdplusDate(
                session.analysis.bdplusCode,
              )}
            </span>
          {/if}
        </dd>
        <dt>Stufe</dt>
        <dd>{bluray ? LEVELS[bluray.level] : "wird geprüft …"}</dd>
        <dt>Disc-ID</dt>
        <dd class="mono">{session.analysis.discId ?? "unbekannt"}</dd>
      </dl>
    {:else if discArt}
      <dl class="disc">
        <dt>Disc-Art</dt>
        <dd>
          <span>{discArt}</span>
          {#if session.analysis.structuralProtection}
            <span class="chip err">Strukturschutz</span>
          {/if}
        </dd>
        {#if session.analysis.structuralProtection}
          <dt>Kopierschutz</dt>
          <dd>Beschädigte Stellen werden übersprungen, der Titel kann Lücken haben.</dd>
        {/if}
      </dl>
    {/if}
    {#if session.analysis.uhd}
      <UhdStatus uhd={session.analysis.uhd} />
    {/if}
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
  {#if bluray && bluray.decrypters.length > 0}
    <p class="alert" role="status">
      Ein Hintergrund-Entschlüsseler ist aktiv. Plattenbau nutzt zuerst den eigenen Weg; bei
      fehlendem Schlüssel kann transparent gelesen werden.
      {#if lastPath}
        <button type="button" class="btn" disabled={busy} onclick={() => analyze(lastPath!)}>
          Transparent lesen
        </button>
      {/if}
    </p>
  {/if}
  {#if isBluray || error}
    <div class="row">
      <button type="button" class="btn" onclick={updateKeydb}>KEYDB aktualisieren</button>
      <button type="button" class="btn" onclick={() => (session.page = "settings")}>
        Einstellungen
      </button>
      {#if blurayNote}<span class="muted" role="status">{blurayNote}</span>{/if}
    </div>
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
    empty={session.analysis.empty ?? []}
    discId={session.analysis.discId ?? null}
    bind:filter={session.titleFilter}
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
  <!-- Task_37: the main path (recognise, name, archive) is the yellow button on
       the right; the raw lossless export stays available but secondary. -->
  <button type="button" class="secondary raw" disabled={!canExport} onclick={startExport}>
    {#if exporting}
      Exportiere …
    {:else}
      <span>Rohmaterial exportieren ({selected.length})</span>
      <small>Verlustfrei exportieren, ohne Umwandlung, nach Titelnummer benannt</small>
    {/if}
  </button>
  <button
    type="button"
    class="primary"
    disabled={!session.analysis || busy}
    onclick={() => (session.page = "match")}
  >
    Weiter: Serie oder Film erkennen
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
  .raw {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 1px;
    padding: 6px 18px;
    text-align: left;
  }
  .raw small {
    font-weight: 400;
    font-size: 12px;
    color: var(--mu);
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
  .disc {
    margin: 0;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 14px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--s2);
    font-size: 13px;
  }
  .disc dt {
    color: var(--mu);
  }
  .disc dd {
    margin: 0;
  }
  .chip {
    display: inline-flex;
    margin-right: 8px;
    padding: 2px 9px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 600;
  }
  .chip.err {
    background: var(--err-soft);
    color: var(--err);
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
