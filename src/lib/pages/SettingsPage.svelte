<script lang="ts">
  import { onMount } from "svelte";

  import {
    blurayDiagnostics,
    blurayKeydbUpdate,
    blurayStatus,
    getSettings,
    saveSettings,
    testApiKeys,
    verifyArchive,
  } from "../api";
  import BlurayStatus from "../components/BlurayStatus.svelte";
  import FfmpegStatus from "../components/FfmpegStatus.svelte";
  import SettingsForm from "../components/SettingsForm.svelte";
  import type { BlurayStatus as BlurayStatusData, FfmpegStatusData, Settings } from "../types";

  let { status }: { status: FfmpegStatusData | null } = $props();

  let settings: Settings | null = $state(null);
  let bluray: BlurayStatusData | null = $state(null);
  let blurayError: string | null = $state(null);
  let errors: string[] = $state([]);
  let saved = $state(false);
  let keyCheck: { tmdb: string | null; fanart: string | null } | null = $state(null);
  let verifyText: string | null = $state(null);

  onMount(async () => {
    // Not awaited: the Blu-ray check starts processes and must not delay the form.
    void loadBluray();
    try {
      settings = await getSettings();
    } catch (e) {
      errors = [String(e)];
    }
  });

  async function loadBluray() {
    try {
      bluray = await blurayStatus();
      blurayError = null;
    } catch (e) {
      blurayError = String(e);
    }
  }

  async function refreshKeydb(): Promise<string> {
    const message = await blurayKeydbUpdate();
    bluray = await blurayStatus().catch(() => bluray);
    return message;
  }

  /** Support report: file always, clipboard best effort. */
  async function copyDiagnostics(anonymize: boolean): Promise<string> {
    const text = await blurayDiagnostics(anonymize);
    try {
      await navigator.clipboard.writeText(text);
      return "Diagnose kopiert und unter %APPDATA%\\diagnostics.txt gespeichert.";
    } catch {
      return "Diagnose unter %APPDATA%\\diagnostics.txt gespeichert.";
    }
  }

  /** Show the one-time legal hint on the next start again. */
  async function showHintAgain() {
    if (!settings) return;
    settings.blurayLegalAck = false;
    try {
      await saveSettings($state.snapshot(settings));
      saved = true;
    } catch (e) {
      errors = String(e).split("\n");
    }
  }

  async function save() {
    if (!settings) return;
    saved = false;
    try {
      await saveSettings($state.snapshot(settings));
      errors = [];
      saved = true;
    } catch (e) {
      errors = String(e).split("\n");
    }
  }

  async function testKeys() {
    if (!settings) return;
    keyCheck = null;
    try {
      keyCheck = await testApiKeys(settings.tmdbApiKey, settings.fanartApiKey);
    } catch (e) {
      errors = [String(e)];
    }
  }

  async function verify() {
    if (!settings?.targetDir) {
      verifyText = "Bitte zuerst den Standard-Archivordner eintragen.";
      return;
    }
    verifyText = "Prüfe Archiv …";
    try {
      const issues = await verifyArchive(settings.targetDir);
      verifyText =
        issues.length === 0
          ? "Alles in Ordnung – alle Prüfsummen stimmen."
          : issues
              .map((i) => `${i.kind === "missing" ? "Fehlt" : "Verändert"}: ${i.path}`)
              .join(" · ");
    } catch (e) {
      verifyText = String(e);
    }
  }
</script>

<header class="head">
  <h1>Einstellungen</h1>
  <div class="row">
    {#if saved}<span class="ok" role="status">Gespeichert</span>{/if}
    <button type="button" class="btn" disabled={!settings} onclick={save}>Speichern</button>
  </div>
</header>

<FfmpegStatus {status} />
<BlurayStatus
  status={bluray}
  loadError={blurayError}
  onUpdateKeydb={refreshKeydb}
  onCopyDiagnostics={copyDiagnostics}
/>
<div class="row">
  <button type="button" class="btn" disabled={!settings} onclick={showHintAgain}>
    Kopier-Hinweis erneut zeigen
  </button>
</div>

{#if settings}
  <SettingsForm
    bind:settings
    {errors}
    {keyCheck}
    onTestKeys={testKeys}
    onVerify={verify}
    {verifyText}
  />
{:else if errors.length > 0}
  <p class="alert" role="alert">{errors.join(" ")}</p>
{/if}

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  h1 {
    margin: 0;
    font-family: var(--font-head);
    font-size: 30px;
    font-weight: 600;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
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
  .ok {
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
