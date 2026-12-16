<script lang="ts">
  import type { BlurayStatus, DriveProfile, UhdInfo } from "../types";
  import UhdStatus from "./UhdStatus.svelte";

  let {
    status,
    uhd = null,
    driveProfile = null,
    loadError = null,
    onUpdateKeydb,
    onOpenSettings,
    onCopyDiagnostics,
  }: {
    status: BlurayStatus | null;
    uhd?: UhdInfo | null;
    driveProfile?: DriveProfile | null;
    /** Why the status could not be read; without it `null` means "still loading". */
    loadError?: string | null;
    onUpdateKeydb?: () => Promise<unknown>;
    onOpenSettings?: () => void;
    onCopyDiagnostics?: (anonymize: boolean) => Promise<string>;
  } = $props();

  const LEVELS: Record<string, string> = {
    none: "keine",
    metadataOnly: "nur Metadaten",
    aacs: "AACS",
    aacsBdPlus: "AACS+BD+",
    full: "vollständig",
    uhd: "UHD",
  };

  let busy = $state(false);
  let error: string | null = $state(null);
  let note: string | null = $state(null);
  let anonymize = $state(true);

  async function copyDiagnostics() {
    if (!onCopyDiagnostics) return;
    busy = true;
    error = null;
    note = null;
    try {
      note = (await onCopyDiagnostics(anonymize)) || "Diagnose kopiert.";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function update() {
    if (!onUpdateKeydb) return;
    busy = true;
    error = null;
    note = null;
    try {
      note = String(await onUpdateKeydb());
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  let foreign = $derived(
    !!status?.keydb.path && !/\\aacs\\/i.test(status.keydb.path.replace(/\//g, "\\")),
  );
  let keydbLine = $derived(
    status
      ? `${status.keydb.entries.toLocaleString("de-DE")} Einträge · ${status.keydb.withVuk.toLocaleString("de-DE")} mit VUK${
          status.keydb.ageDays !== null ? ` · vor ${status.keydb.ageDays} Tagen` : ""
        }`
      : "",
  );
</script>

<section class="card" aria-label="Blu-ray-Status">
  <header>
    <h2>Blu-ray</h2>
    {#if status}
      <span class="chip" class:ok={status.level === "full"} class:err={status.level === "none"}>
        {LEVELS[status.level] ?? status.level}
      </span>
    {/if}
  </header>

  {#if status === null}
    {#if loadError}
      <p class="alert" role="alert">
        Blu-ray-Status konnte nicht ermittelt werden: {loadError}
      </p>
    {:else}
      <p class="muted">Blu-ray-Status wird geprüft …</p>
    {/if}
  {:else}
    <dl>
      <dt>libbluray</dt>
      <dd>
        <span class="chip" class:ok={status.libbluray} class:err={!status.libbluray}>
          {status.libbluray ? "enthalten" : "fehlt"}
        </span>
      </dd>
      <dt>libaacs</dt>
      <dd class="mono">{status.aacsDll ?? "fehlt"}</dd>
      <dt>libbdplus</dt>
      <dd class="mono">{status.bdplusDll ?? "fehlt"}</dd>
      <dt>KEYDB</dt>
      <dd>
        {#if !status.keydb.exists || status.keydb.entries === 0}
          <span class="chip err">Keine KEYDB gefunden</span>
        {:else}
          <span class="mono">{status.keydb.path}</span>
          <span class="muted">{keydbLine}</span>
          {#if foreign}<span class="chip">Fremde Datei</span>{/if}
        {/if}
      </dd>
      <dt>MakeMKV</dt>
      <dd>
        {#if status.makemkv}
          <span class="mono">{status.makemkv}</span>
          <span class="chip" class:err={status.makemkvLicense === "expired"}>
            {status.makemkvVersion ?? "Version unbekannt"} ·
            {status.makemkvLicense === "registered"
              ? "registriert"
              : status.makemkvLicense === "trial"
                ? "Testversion"
                : status.makemkvLicense === "expired"
                  ? "abgelaufen"
                  : "Lizenz unbekannt"}
          </span>
        {:else}
          <span class="muted">nicht gefunden (optional)</span>
        {/if}
      </dd>
      <dt>BD+</dt>
      <dd>
        {#if status.bdplusVmState === "ready"}
          <span class="chip ok">BD+-VM bereit</span>
        {:else if typeof status.bdplusTableState === "object"}
          <span class="chip ok">
            {status.bdplusTableState.ready} Konvertierungstabellen
          </span>
        {:else}
          <span class="chip err">VM und Tabellen fehlen</span>
        {/if}
      </dd>
      <dt>Hintergrund</dt>
      <dd>
        {#if status.decrypters.length === 0}
          <span class="muted">kein Entschlüsseler aktiv</span>
        {:else}
          {#each status.decrypters as d (d.process)}
            <span class="chip ok">
              {d.kind === "anyDvd"
                ? "AnyDVD HD"
                : d.kind === "passkey"
                  ? "DVDFab Passkey"
                  : d.kind === "xreveal"
                    ? "Xreveal"
                    : "DVDFab"}
            </span>
          {/each}
        {/if}
      </dd>
    </dl>

    <UhdStatus {uhd} {driveProfile} />

    <p class="muted">
      BD+-Material gehört nach <span class="mono">%APPDATA%\bdplus</span> (VM als
      <span class="mono">vm0</span> mit <span class="mono">BUDA.xml</span>, Tabellen als
      <span class="mono">convtab\*.bin</span>).
    </p>

    {#if status.lastDisc}
      <p class="alert" role="alert">
        Letzte Disc: <span class="mono">{status.lastDisc.discId ?? "ohne Disc-ID"}</span>
        {#if status.lastDisc.discInf}<span class="chip">disc.inf</span>{/if}
        {status.lastDisc.reason ?? (status.lastDisc.needsKey ? "Schlüssel fehlt." : "")}
      </p>
    {/if}

    {#each status.hints as hint, i (i)}
      <p class="alert" role="alert">{hint}</p>
    {/each}

    {#if error}<p class="alert" role="alert">{error}</p>{/if}
    {#if note}<p class="note" role="status">{note}</p>{/if}

    <div class="row">
      <button type="button" class="ghost" disabled={busy} onclick={update}>
        {busy ? "Aktualisiere …" : "Aktualisieren"}
      </button>
      {#if onOpenSettings}
        <button type="button" class="ghost" onclick={onOpenSettings}>Einstellungen</button>
      {/if}
      {#if onCopyDiagnostics}
        <button type="button" class="ghost" disabled={busy} onclick={copyDiagnostics}>
          Diagnose kopieren
        </button>
        <label class="check">
          <input type="checkbox" bind:checked={anonymize} />
          Anonymisieren
        </label>
      {/if}
    </div>
  {/if}
</section>

<style>
  .card {
    padding: var(--space-card);
    border-radius: var(--radius-card);
    background: var(--s1);
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 16px;
    font-size: 13px;
  }
  dt {
    color: var(--mu);
  }
  dd {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: baseline;
  }
  .mono {
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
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
  .note {
    margin: 0;
    color: var(--ok);
    font-size: 13px;
  }
  .chip {
    display: inline-flex;
    padding: 3px 10px;
    border-radius: 999px;
    background: var(--s2);
    font-size: 12px;
    font-weight: 600;
  }
  .chip.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .chip.err {
    background: var(--err-soft);
    color: var(--err);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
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
  .ghost:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    align-self: center;
    font-size: 13px;
    color: var(--mu);
    cursor: pointer;
  }
</style>
