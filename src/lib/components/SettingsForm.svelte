<script lang="ts">
  import { previewName, templateError } from "../naming";
  import { DEFAULT_PROFILE, QUALITIES } from "../profiles";
  import type { Settings, SidecarOptions } from "../types";

  let {
    settings = $bindable(),
    errors,
    keyCheck,
    onTestKeys,
    onVerify,
    verifyText,
  }: {
    settings: Settings;
    errors: string[];
    keyCheck: { tmdb: string | null; fanart: string | null } | null;
    onTestKeys: () => void;
    onVerify: () => void;
    verifyText: string | null;
  } = $props();

  let preview = $derived(previewName(settings.naming));
  let seriesErr = $derived(templateError(settings.naming.seriesTemplate));
  let movieErr = $derived(templateError(settings.naming.movieTemplate));

  const list = (v: string[]) => v.join(", ");
  const parse = (v: string) =>
    v
      .split(/[,\s]+/)
      .map((x) => x.trim().toLowerCase())
      .filter(Boolean);

  let sidecars = $derived<SidecarOptions>(
    settings.sidecars ?? { episodeNfo: true, episodeThumbs: true },
  );
  function setSidecar(key: keyof SidecarOptions, on: boolean) {
    settings.sidecars = { ...sidecars, [key]: on };
  }

  let formatValue = $derived(
    settings.defaultProfile === null
      ? "remux"
      : settings.defaultProfile.codec === "h265"
        ? "h265"
        : "h264",
  );
  function setFormat(v: string) {
    if (v === "remux") settings.defaultProfile = null;
    else if (v === "h265")
      settings.defaultProfile = {
        ...(settings.defaultProfile ?? DEFAULT_PROFILE),
        codec: "h265",
        container: "mkv",
      };
    else
      settings.defaultProfile = {
        ...(settings.defaultProfile ?? DEFAULT_PROFILE),
        codec: "h264",
        container: "mp4",
      };
  }
</script>

{#if errors.length > 0}
  <div class="alert" role="alert">
    {#each errors as e, i (i)}<p>{e}</p>{/each}
  </div>
{/if}

<section class="card" aria-label="Allgemein">
  <h2>Allgemein</h2>
  <label class="field">
    <span>Standard-Archivordner</span>
    <input type="text" bind:value={settings.targetDir} placeholder="z. B. F:\Archiv" />
  </label>
  <label class="field">
    <span>Arbeitsordner für Disc-Kopien (leer = automatisch)</span>
    <input type="text" bind:value={settings.workDir} />
  </label>
  <label class="field small">
    <span>Parallele Kodierungen</span>
    <input type="number" min="1" max="4" bind:value={settings.parallelEncodes} />
  </label>
</section>

<section class="card" aria-label="Metadaten">
  <h2>Metadaten</h2>
  <label class="field">
    <span>TMDB-API-Schlüssel (kostenlos auf themoviedb.org)</span>
    <input type="password" autocomplete="off" bind:value={settings.tmdbApiKey} />
  </label>
  {#if keyCheck}
    <p class={keyCheck.tmdb ? "bad" : "good"}>TMDB: {keyCheck.tmdb ?? "Schlüssel funktioniert"}</p>
  {/if}
  <label class="field">
    <span>Fanart.tv-Schlüssel (optional, für Logos und Banner)</span>
    <input type="password" autocomplete="off" bind:value={settings.fanartApiKey} />
  </label>
  {#if keyCheck && settings.fanartApiKey}
    <p class={keyCheck.fanart ? "bad" : "good"}>
      Fanart.tv: {keyCheck.fanart ?? "Schlüssel funktioniert"}
    </p>
  {/if}
  <div class="row">
    <button type="button" class="ghost" onclick={onTestKeys}>Schlüssel testen</button>
    <label class="field small">
      <span>Sprache</span>
      <select bind:value={settings.metadataLanguage}>
        <option value="de-DE">Deutsch</option>
        <option value="en-US">English</option>
        <option value="fr-FR">Français</option>
      </select>
    </label>
    <label class="field small">
      <span>Ersatzsprache</span>
      <select bind:value={settings.fallbackLanguage}>
        <option value="en-US">English</option>
        <option value="de-DE">Deutsch</option>
      </select>
    </label>
  </div>
</section>

<section class="card" aria-label="Benennung">
  <h2>Benennung</h2>
  <label class="field">
    <span>Serien-Episoden</span>
    <input type="text" aria-label="Vorlage Serien" bind:value={settings.naming.seriesTemplate} />
  </label>
  {#if seriesErr}<p class="bad">{seriesErr}</p>{/if}
  <label class="field">
    <span>Filme</span>
    <input type="text" aria-label="Vorlage Filme" bind:value={settings.naming.movieTemplate} />
  </label>
  {#if movieErr}<p class="bad">{movieErr}</p>{/if}
  <div class="row">
    <label class="field small">
      <span>Ordner Serien</span><input type="text" bind:value={settings.naming.seriesDir} />
    </label>
    <label class="field small">
      <span>Ordner Filme</span><input type="text" bind:value={settings.naming.moviesDir} />
    </label>
  </div>
  <label class="check">
    <input
      type="checkbox"
      aria-label="Jahr im Serien- und Filmordner"
      checked={settings.naming.folderYear !== false}
      onchange={(e) => (settings.naming.folderYear = e.currentTarget.checked)}
    />
    <span>Jahr im Serien- und Filmordner (z. B. „Lost (2004)“ statt „Lost“)</span>
  </label>
  <p class="muted">Vorschau:</p>
  <p class="mono">{preview.series}</p>
  <p class="mono">{preview.movie}</p>
</section>

<section class="card" aria-label="Spuren und Ausgabe">
  <h2>Spuren &amp; Ausgabe</h2>
  <label class="field">
    <span>Tonsprachen (Reihenfolge = Priorität)</span>
    <input
      type="text"
      aria-label="Tonsprachen"
      value={list(settings.tracks.audioLangs)}
      oninput={(e) => (settings.tracks.audioLangs = parse(e.currentTarget.value))}
    />
  </label>
  <label class="field">
    <span>Untertitelsprachen</span>
    <input
      type="text"
      aria-label="Untertitelsprachen"
      value={list(settings.tracks.subtitleLangs)}
      oninput={(e) => (settings.tracks.subtitleLangs = parse(e.currentTarget.value))}
    />
  </label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.tracks.dropCommentary} /> Kommentarspuren weglassen
  </label>
  <div class="row">
    <label class="field small">
      <span>Standardformat</span>
      <select
        aria-label="Standardformat"
        value={formatValue}
        onchange={(e) => setFormat(e.currentTarget.value)}
      >
        <option value="remux">Verlustfrei · MKV</option>
        <option value="h265">H.265 · MKV</option>
        <option value="h264">H.264 · MP4</option>
      </select>
    </label>
    {#if settings.defaultProfile}
      <label class="field small">
        <span>Qualität</span>
        <select bind:value={settings.defaultProfile.quality}>
          {#each QUALITIES as q (q.value)}<option value={q.value}>{q.label}</option>{/each}
        </select>
      </label>
      <label class="field small">
        <span>Encoder</span>
        <select bind:value={settings.defaultProfile.encoder}>
          <option value="auto">Automatisch</option>
          <option value="cpu">CPU</option>
          <option value="nvenc">NVIDIA (NVENC)</option>
          <option value="qsv">Intel (Quick Sync)</option>
          <option value="amf">AMD (AMF)</option>
        </select>
      </label>
    {/if}
  </div>
</section>

<section class="card" aria-label="Komfort">
  <h2>Komfort</h2>
  <label class="check">
    <input type="checkbox" bind:checked={settings.notify} /> Windows-Benachrichtigung, wenn ein Job fertig
    ist
  </label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.autoEject} /> Disc nach dem Einlesen auswerfen
  </label>
  <label class="check">
    <input
      type="checkbox"
      checked={sidecars.episodeNfo}
      onchange={(e) => setSidecar("episodeNfo", e.currentTarget.checked)}
    /> Infodatei (.nfo) je Episode schreiben
  </label>
  <label class="check">
    <input
      type="checkbox"
      checked={sidecars.episodeThumbs}
      onchange={(e) => setSidecar("episodeThumbs", e.currentTarget.checked)}
    /> Vorschaubild (.jpg) je Episode schreiben
  </label>
  <p class="muted">
    Jellyfin holt Titel und Bilder auch selbst. Ordnerbilder und <code>tvshow.nfo</code> im Serienordner
    bleiben immer erhalten.
  </p>
</section>

<section class="card" aria-label="Erweitert">
  <h2>Erweitert</h2>
  <label class="field">
    <span>FFmpeg-Ordner (leer = mitgelieferte Version)</span>
    <input type="text" bind:value={settings.ffmpegDir} />
  </label>
  <label class="field small">
    <span>Titel kürzer als (Sekunden) gelten als „Kurz“</span>
    <input type="number" min="0" bind:value={settings.flagRules.minSecs} />
  </label>
  <div class="row">
    <button type="button" class="ghost" onclick={onVerify}>Archiv prüfen</button>
    {#if verifyText}<span class="muted">{verifyText}</span>{/if}
  </div>
</section>

<section class="card" aria-label="Blu-ray">
  <h2>Blu-ray</h2>
  <label class="field">
    <span>Blu-ray-Entschlüsselung</span>
    <select aria-label="Blu-ray-Entschlüsselung" bind:value={settings.blurayBackend}>
      <option value="auto">Automatisch (frei zuerst, MakeMKV als Ausweichweg)</option>
      <option value="libbluray">Nur freier Weg (libaacs/libbdplus)</option>
      <option value="makemkv">Nur MakeMKV</option>
    </select>
  </label>
  <label class="field">
    <span>KEYDB-Pfad (leer = Standardablage)</span>
    <input type="text" aria-label="KEYDB-Pfad" bind:value={settings.blurayKeydbPath} />
  </label>
  <label class="field">
    <span>KEYDB-Quelldatenbank (URL)</span>
    <input type="text" aria-label="KEYDB-Quelldatenbank" bind:value={settings.blurayKeydbUrl} />
  </label>
  <label class="check">
    <input
      type="checkbox"
      aria-label="KEYDB beim Einlegen aktualisieren"
      bind:checked={settings.blurayAutoUpdate}
    /> KEYDB beim Einlegen aktualisieren
  </label>
  <label class="check">
    <input
      type="checkbox"
      aria-label="BD+ ohne VM/Tabellen zulassen"
      bind:checked={settings.blurayAllowBdplusRisk}
    /> BD+ ohne VM/Tabellen zulassen (Bildfehler möglich)
  </label>
</section>

<section class="card" aria-label="Über">
  <h2>Über Plattenbau</h2>
  <p class="muted">
    This product uses the TMDB API but is not endorsed or certified by TMDB. Daten auch von TVmaze
    (CC BY-SA) und Fanart.tv.
  </p>
  <p class="muted">
    Videoverarbeitung mit FFmpeg (GPL v3, gyan.dev-Build) – Lizenz liegt der Installation bei.
    Plattenbau umgeht keinen Kopierschutz.
  </p>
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
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  /* Flex basis only in horizontal rows – in the column card it would become a height. */
  .row .field {
    flex: 1 1 260px;
  }
  .row .field.small {
    flex: 0 1 200px;
  }
  .field.small {
    max-width: 320px;
  }
  .field span {
    font-size: 13px;
    color: var(--mu);
  }
  input[type="text"],
  input[type="password"],
  input[type="number"],
  select {
    min-height: 44px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
  }
  .check input {
    width: 18px;
    height: 18px;
    accent-color: var(--ac);
  }
  .ghost {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
  p {
    margin: 0;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 12px;
  }
  .muted {
    color: var(--mu);
    font-size: 13px;
  }
  .bad {
    color: var(--err);
    font-size: 13px;
  }
  .good {
    color: var(--ok);
    font-size: 13px;
  }
  .alert {
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
</style>
