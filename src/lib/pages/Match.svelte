<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  import {
    exportDiscFixture,
    findMediaFolder,
    guessDisc,
    guessMediaKind,
    movieDetails,
    previewTargets,
    proposePlan,
    searchMedia,
    seasonDetails,
    seriesDetails,
  } from "../api";
  import HitList from "../components/HitList.svelte";
  import ManualMedia from "../components/ManualMedia.svelte";
  import MatchTable from "../components/MatchTable.svelte";
  import { CONFIDENT_KIND, kindLabel, kindMismatch, sortHits } from "../mediaKind";
  import { session } from "../session.svelte";
  import type {
    ExternalIds,
    KindGuess,
    MediaKind,
    MediaRef,
    SearchHit,
    TargetInfo,
  } from "../types";

  let query = $state("");
  let kind: MediaKind | "auto" = $state("auto");
  let season = $state(1);
  let disc = $state(1);
  let exported: string | null = $state(null);
  let hits: SearchHit[] = $state([]);
  let warnings: string[] = $state([]);
  let error: string | null = $state(null);
  let searching = $state(false);
  let loadingDetails = $state(false);
  let searched = $state(false);
  let proposing = $state(false);
  let targets: TargetInfo[] = $state([]);
  /** What the disc looks like (Task_35). */
  let kindGuess: KindGuess | null = $state(null);
  /** Hit of the other kind, waiting for the user's confirmation. */
  let pendingHit: SearchHit | null = $state(null);

  let media: MediaRef | null = $derived(
    session.selection
      ? {
          kind: session.selection.kind,
          title: session.selection.title,
          year: session.selection.year,
        }
      : null,
  );

  // Recompute archive paths whenever plan, target folder or selection change.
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

  /** Was session.mediaDir found in the archive (not typed)? */
  let mediaDirFound = $state(false);

  /** Reuse an existing series/movie folder of the archive (later seasons). */
  async function lookupMediaDir(m: MediaRef, ids: ExternalIds | null) {
    session.mediaDir = "";
    mediaDirFound = false;
    if (!session.targetDir || !ids) return;
    try {
      const found = await findMediaFolder(session.targetDir, m, ids);
      if (found) {
        session.mediaDir = found;
        mediaDirFound = true;
      }
    } catch {
      // No lookup: default folder name.
    }
  }

  /** Load the season (series) and propose a plan; `start` null = estimate from disc. */
  async function propose(start: number | null) {
    const sel = session.selection;
    const analysis = session.analysis;
    if (!sel || !analysis) return;
    proposing = true;
    error = null;
    try {
      let episodes = session.season?.episodes ?? [];
      if (sel.kind === "series" && sel.series) {
        if (!session.season || session.season.number !== season) {
          const r = await seasonDetails($state.snapshot(sel.series), season);
          session.season = r.season;
          session.fallbackTitles = r.fallbackTitles ?? [];
          warnings = [...warnings, ...r.warnings];
        }
        episodes = session.season?.episodes ?? [];
      }
      const r = await proposePlan({
        titles: $state.snapshot(analysis.titles),
        episodes: $state.snapshot(episodes),
        season,
        disc,
        startEpisode: start,
        movie: sel.kind === "movie",
        targetDir: session.targetDir || null,
        media: { kind: sel.kind, title: sel.title, year: sel.year },
        mediaDir: session.mediaDir || null,
        unreadable: $state.snapshot(analysis.unreadable ?? []),
      });
      session.plan = r.plan;
      session.startEpisode = r.startEpisode;
    } catch (e) {
      error = String(e);
    } finally {
      proposing = false;
    }
  }

  onMount(async () => {
    if (session.selection) {
      query = session.selection.title;
      kind = session.selection.kind;
      season = session.selection.season ?? 1;
      disc = session.selection.disc ?? 1;
      return;
    }
    if (session.analysis) {
      try {
        const g = await guessDisc(session.analysis.name);
        kindGuess = await guessMediaKind(
          session.analysis.name,
          $state.snapshot(session.analysis.titles),
        ).catch(() => null);
        query = g.query;
        if (g.season !== null) {
          season = g.season;
          kind = "series";
        } else if (kindGuess?.kind && kindGuess.confidence >= CONFIDENT_KIND) {
          kind = kindGuess.kind;
        }
        if (g.disc !== null) disc = g.disc;
        if (query) await search();
      } catch (e) {
        error = String(e);
      }
    }
  });

  async function search() {
    if (!query.trim()) return;
    searching = true;
    error = null;
    try {
      const r = await searchMedia(query.trim(), kind === "auto" ? null : kind);
      hits = sortHits(r.hits, kindGuess?.kind ?? null);
      warnings = r.warnings;
      searched = true;
    } catch (e) {
      error = String(e);
    } finally {
      searching = false;
    }
  }

  async function pick(h: SearchHit, confirmed = false) {
    if (!confirmed && kindMismatch(kindGuess, h.kind)) {
      pendingHit = h;
      return;
    }
    pendingHit = null;
    loadingDetails = true;
    error = null;
    try {
      if (h.kind === "series") {
        const r = await seriesDetails(h.provider, h.id);
        warnings = r.warnings;
        session.selection = {
          kind: "series",
          provider: h.provider,
          id: h.id,
          title: r.series.title,
          year: r.series.year,
          season,
          disc,
          series: r.series,
          movie: null,
          titleFallback: r.titleFallback ?? false,
        };
        session.season = null;
        session.fallbackTitles = [];
        session.plan = null;
        await lookupMediaDir(
          { kind: "series", title: r.series.title, year: r.series.year },
          r.series.ids ?? null,
        );
        await propose(null);
      } else {
        const r = await movieDetails(h.id);
        warnings = r.warnings;
        session.selection = {
          kind: "movie",
          provider: h.provider,
          id: h.id,
          title: r.movie.title,
          year: r.movie.year,
          season: null,
          disc: null,
          series: null,
          movie: r.movie,
        };
        session.season = null;
        session.fallbackTitles = [];
        session.plan = null;
        await lookupMediaDir(
          { kind: "movie", title: r.movie.title, year: r.movie.year },
          r.movie.ids ?? null,
        );
        await propose(null);
      }
    } catch (e) {
      error = String(e);
    } finally {
      loadingDetails = false;
    }
  }

  let manualOpen = $state(false);

  /** Keep the detected kind: search only that kind again. */
  async function followGuess() {
    if (!kindGuess?.kind) return;
    kind = kindGuess.kind;
    pendingHit = null;
    await search();
  }

  /** Series/movie named by hand – no search hit, no metadata (episodes numbered by hand). */
  async function applyManual(m: { kind: MediaKind; title: string; year: number | null }) {
    error = null;
    warnings = [];
    kind = m.kind;
    session.selection = {
      kind: m.kind,
      provider: "manual",
      id: `manual:${m.title}`,
      title: m.title,
      year: m.year,
      season: m.kind === "series" ? season : null,
      disc: m.kind === "series" ? disc : null,
      series: null,
      movie: null,
    };
    session.season = null;
    session.fallbackTitles = [];
    session.plan = null;
    session.mediaDir = "";
    mediaDirFound = false;
    manualOpen = false;
    await propose(null);
  }

  /** Save the disc structure (no paths, no texts) as a test case for bug reports. */
  async function exportFixture() {
    const a = session.analysis;
    if (!a) return;
    const path = await save({
      defaultPath: `${a.name}.json`,
      filters: [{ name: "JSON", extensions: ["json"] }],
    });
    if (!path) return;
    try {
      exported = await exportDiscFixture(
        $state.snapshot(a),
        $state.snapshot(session.season?.episodes ?? []),
        session.plan ? $state.snapshot(session.plan) : null,
        disc,
        path,
      );
      error = null;
    } catch (e) {
      error = String(e);
    }
  }

  // Keep season/disc of the selection in sync with the inputs.
  $effect(() => {
    const s = session.selection;
    if (s && s.kind === "series" && (s.season !== season || s.disc !== disc)) {
      s.season = season;
      s.disc = disc;
    }
  });

  let seasonOptions = $derived.by(() => {
    const known = session.selection?.series?.seasons.map((s) => s.number);
    if (known && known.length > 0) return known;
    // No metadata (named by hand): any season 0–30.
    return Array.from({ length: 31 }, (_, i) => i);
  });
</script>

<header class="head">
  <span class="eyebrow">Schritt 2 von 3</span>
  <h1>Serie oder Film erkennen &amp; zuordnen</h1>
</header>

{#if !session.analysis}
  <p class="muted">Bitte zuerst unter „Neue Disc“ eine Quelle einlesen.</p>
{:else}
  <section class="card" aria-label="Suche">
    <form
      class="row"
      onsubmit={(e) => {
        e.preventDefault();
        search();
      }}
    >
      <div class="field grow">
        <label for="suche">Suche (aus „{session.analysis.name}“)</label>
        <input id="suche" type="search" bind:value={query} />
      </div>
      <div class="field">
        <label for="typ">Typ</label>
        <select id="typ" bind:value={kind}>
          <option value="auto">Automatisch</option>
          <option value="series">Serie</option>
          <option value="movie">Film</option>
        </select>
      </div>
      <div class="field small">
        <label for="staffel">Staffel</label>
        <select id="staffel" bind:value={season} disabled={kind === "movie"}>
          {#each seasonOptions as n (n)}<option value={n}>{n === 0 ? "Specials" : n}</option>{/each}
        </select>
      </div>
      <div class="field small">
        <label for="disc">Disc</label>
        <input
          id="disc"
          type="number"
          min="1"
          max="99"
          bind:value={disc}
          disabled={kind === "movie"}
        />
      </div>
      <button type="submit" class="btn" disabled={searching}>
        {searching ? "Suche …" : "Suchen"}
      </button>
    </form>

    {#if kindGuess?.kind && kindGuess.confidence >= CONFIDENT_KIND}
      <p class="guess" role="status">
        Erkannt: {kindLabel(kindGuess.kind)} – {kindGuess.reason}
      </p>
    {/if}
    {#if error}<p class="alert" role="alert">{error}</p>{/if}
    {#each warnings as w, i (i)}<p class="warn">{w}</p>{/each}
    {#if pendingHit && kindGuess?.kind}
      <div class="alert mismatch" role="alert">
        <p>
          „{pendingHit.title}“ ist ein{pendingHit.kind === "series" ? "e Serie" : " Film"}, die Disc
          sieht aber nach {kindGuess.kind === "series" ? "einer Serie" : "einem Film"} aus: {kindGuess.reason}
        </p>
        <div class="row">
          <button type="button" class="btn" onclick={() => pick(pendingHit!, true)}>
            Trotzdem als {kindLabel(pendingHit.kind)} übernehmen
          </button>
          <button type="button" class="btn" onclick={followGuess}>
            Als {kindLabel(kindGuess.kind)} behandeln
          </button>
        </div>
      </div>
    {/if}

    {#if searched}
      <HitList {hits} selectedId={session.selection?.id ?? null} onPick={pick} />
    {/if}
    {#if loadingDetails}<p class="muted" role="status">Lade Details …</p>{/if}

    <details class="manual" bind:open={manualOpen}>
      <summary>Nicht gefunden? Serie oder Film von Hand benennen</summary>
      <p class="muted small">
        Ohne Online-Daten: Episoden werden ab der ersten Episode durchnummeriert, Titel lassen sich
        in der Zuordnung eintippen.
      </p>
      <ManualMedia
        initialTitle={session.selection?.title ?? query}
        initialKind={kind === "movie" ? "movie" : "series"}
        onApply={applyManual}
      />
    </details>
  </section>

  {#if session.selection}
    <section class="card" aria-label="Auswahl">
      <h2>
        Ausgewählt: {session.selection.title}{session.selection.year
          ? ` (${session.selection.year})`
          : ""}
      </h2>
      <p class="muted">
        {#if session.selection.kind === "series"}
          Serie · Staffel {session.selection.season} · Disc {session.selection.disc}
        {:else}
          Film
        {/if}
        {#if session.selection.provider === "manual"}
          · von Hand benannt (ohne Metadaten){/if}
      </p>
      {#if session.selection.titleFallback}
        <p class="hint">
          Kein Serientitel in der bevorzugten Sprache gefunden – der englische Titel wird verwendet.
        </p>
      {/if}
      {#if session.selection.kind === "series" && session.fallbackTitles.length > 0}
        <p class="hint">
          Folge {session.fallbackTitles.join(", ")}: kein Titel in der bevorzugten Sprache, Titel
          aus der Ersatzsprache.
        </p>
      {/if}
      <div class="field grow">
        <label for="zielordner">Zielordner</label>
        <input
          id="zielordner"
          type="text"
          bind:value={session.mediaDir}
          oninput={() => (mediaDirFound = false)}
          onchange={() => propose(null)}
          placeholder={`Standard: ${session.selection.title}${session.selection.year ? ` (${session.selection.year})` : ""}`}
        />
        <span class="muted">
          {#if mediaDirFound}
            Vorhandener Ordner im Archiv erkannt – neue Staffeln landen dort.
          {:else}
            Leer = Standardname. Ordnername unter „{session.selection.kind === "series"
              ? "Serien"
              : "Filme"}“ oder ein vollständiger Pfad.
          {/if}
        </span>
      </div>
    </section>
  {/if}
  {#if session.selection}
    <section class="card" aria-label="Startepisode">
      <div class="row">
        {#if session.selection.kind === "series"}
          <div class="field small">
            <label for="start">Erste Episode auf dieser Disc</label>
            <input id="start" type="number" min="1" bind:value={session.startEpisode} />
          </div>
          <button
            type="button"
            class="ghost"
            disabled={proposing}
            onclick={() => propose(session.startEpisode)}
          >
            Neu vorschlagen
          </button>
          <button type="button" class="ghost" disabled={proposing} onclick={() => propose(null)}>
            Aus Disc-Nummer schätzen
          </button>
        {/if}
        {#if proposing}<span class="muted" role="status">Erstelle Vorschlag …</span>{/if}
      </div>
    </section>
  {/if}

  {#if session.plan && session.selection}
    <MatchTable
      bind:plan={session.plan}
      episodes={session.season?.episodes ?? []}
      {season}
      movie={session.selection.kind === "movie"}
      {targets}
    />
    <footer class="foot">
      <button type="button" class="ghost" onclick={() => (session.page = "newDisc")}>Zurück</button>
      <button type="button" class="btn" onclick={() => (session.page = "output")}>
        Weiter: Ausgabe wählen
      </button>
    </footer>
  {/if}
  <p class="fixture">
    <button type="button" class="ghost" onclick={exportFixture}>
      Disc-Struktur speichern (für Fehlerberichte)
    </button>
    {#if exported}<span role="status" aria-label="Export">Gespeichert: {exported}</span>{/if}
  </p>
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
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1 1 120px;
  }
  .field.grow {
    flex: 3 1 260px;
  }
  .field.small {
    flex: 0 1 100px;
  }
  label {
    font-size: 13px;
    color: var(--mu);
  }
  input,
  select {
    min-height: 44px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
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
  .muted {
    margin: 0;
    color: var(--mu);
  }
  .hint {
    margin: 0;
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
  .manual summary {
    cursor: pointer;
    font-size: 13px;
    color: var(--ac-ink);
  }
  .manual[open] {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .small {
    font-size: 13px;
  }
  .fixture {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-size: 12px;
    color: var(--mu);
  }
  .foot {
    display: flex;
    justify-content: space-between;
    gap: 10px;
  }
  .alert {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
  .guess {
    margin: 0;
    color: var(--mu);
  }
  .mismatch p {
    margin: 0 0 8px;
  }
  .mismatch .row {
    display: flex;
    gap: 8px;
  }
  .warn {
    margin: 0;
    padding: 8px 12px;
    border-radius: var(--radius-control);
    background: var(--info-soft);
    color: var(--info);
    font-size: 13px;
  }
</style>
