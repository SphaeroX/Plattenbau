<script lang="ts">
  import { onMount } from "svelte";

  import {
    applyTrackRules,
    blurayStatus,
    cancelExport,
    encoderInfo,
    estimateSize,
    getSettings,
    queueAdd,
    onExportProgress,
    previewTargets,
  } from "../api";
  import ExportProgress from "../components/ExportProgress.svelte";
  import ProfilePicker from "../components/ProfilePicker.svelte";
  import TrackPicker from "../components/TrackPicker.svelte";
  import { session } from "../session.svelte";
  import type {
    BlurayBackend,
    Collision,
    ExportProgressData,
    HwEncoder,
    MediaRef,
    TargetInfo,
  } from "../types";

  let exporting = $state(false);
  let exportProgress: ExportProgressData | null = $state(null);
  let exportedFiles: string[] = $state([]);
  let warnings: string[] = $state([]);
  let error: string | null = $state(null);
  let targets: TargetInfo[] = $state([]);
  let collision: Collision = $state("skip");
  let hardware: HwEncoder[] = $state([]);
  let sizeMb: number | null = $state(null);
  let backupDisc = $state(false);
  let blurayBackend = $state<BlurayBackend>("auto");
  let makemkvFound = $state(false);
  let blurayChecked = $state(false);

  // Das Backup liest direkt vom Laufwerk (Laufwerkswurzel wie „E:\“); ein
  // Blu-ray-ISO oder Disc-Ordner wird zwar als `bluray`/`dvd` analysiert, geht aber nicht.
  let backupSourceOk = $derived(
    (session.analysis?.kind === "bluray" || session.analysis?.kind === "dvd") &&
      /^[A-Za-z]:\\?$/.test(session.analysis?.path ?? ""),
  );
  let backupAllowed = $derived(
    backupSourceOk && blurayBackend !== "libbluray" && (!blurayChecked || makemkvFound),
  );
  let backupNote = $derived.by(() => {
    if (!backupSourceOk) {
      return "Vollständiges Disc-Backup geht nur direkt vom Laufwerk (keine Disc-Ordner, keine ISO-Abbilder).";
    }
    if (blurayBackend === "libbluray") {
      return "Vollständiges Disc-Backup ist mit dem Backend „libbluray“ nicht möglich. Bitte in den Einstellungen MakeMKV wählen oder „Automatisch“ lassen.";
    }
    if (blurayChecked && !makemkvFound) {
      return "Vollständiges Disc-Backup braucht MakeMKV, aber makemkvcon wurde nicht gefunden. Bitte MakeMKV installieren.";
    }
    if (!blurayChecked) {
      return "MakeMKV-Erkennung derzeit nicht verfügbar – beim Start des Auftrags wird MakeMKV erneut geprüft.";
    }
    return null;
  });

  $effect(() => {
    if (!backupAllowed) backupDisc = false;
  });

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
    void (async () => {
      try {
        const settings = await getSettings();
        blurayBackend = settings.blurayBackend;
      } catch {
        // Keep the default; the core validates again on start.
      }
      try {
        const status = await blurayStatus();
        makemkvFound = !!status.makemkv;
        blurayChecked = true;
      } catch {
        blurayChecked = false;
      }
    })();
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

  /** Not reactive: numbers the archive previews. */
  let previewSeq = 0;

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
    // Answers come from a background task and may arrive out of order:
    // only the newest request may set the preview.
    const seq = ++previewSeq;
    previewTargets({ plan, targetDir, media: m, mediaDir, episodes, profile })
      .then((t) => {
        if (seq === previewSeq) targets = t;
      })
      .catch(() => {
        if (seq === previewSeq) targets = [];
      });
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
        backup: backupDisc && backupAllowed,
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

  <section class="card" aria-label="Disc-Backup">
    <label class="check">
      <input type="checkbox" bind:checked={backupDisc} disabled={!backupAllowed} />
      Vollständiges Disc-Backup (nur mit MakeMKV)
    </label>
    <p class="muted">
      Schreibt die komplette Disc-Struktur (BDMV bzw. VIDEO_TS) mit Menüs, Extras und 3D-Tracks
      entschlüsselt in einen versteckten Ordner im Archiv. Sehr groß und in Jellyfin nicht sichtbar.
    </p>
    {#if backupNote}<p class="warn">{backupNote}</p>{/if}
  </section>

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
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    cursor: pointer;
  }
  .check input:disabled {
    cursor: default;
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
