<script lang="ts">
  import { onMount } from "svelte";

  import { ffmpegStatus, getSettings } from "./lib/api";
  import FfmpegStatus from "./lib/components/FfmpegStatus.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Match from "./lib/pages/Match.svelte";
  import NewDisc from "./lib/pages/NewDisc.svelte";
  import Output from "./lib/pages/Output.svelte";
  import QueuePage from "./lib/pages/QueuePage.svelte";
  import SettingsPage from "./lib/pages/SettingsPage.svelte";
  import { session } from "./lib/session.svelte";
  import type { FfmpegStatusData } from "./lib/types";

  let status: FfmpegStatusData | null = $state(null);

  onMount(async () => {
    // Defaults from the settings (archive folder, output profile).
    getSettings()
      .then((s) => {
        if (!session.targetDir) session.targetDir = s.targetDir;
        session.profile = s.defaultProfile;
      })
      .catch(() => {});
    try {
      status = await ffmpegStatus();
    } catch (e) {
      status = {
        found: false,
        version: null,
        dvdVideo: false,
        css: false,
        hardwareEncoders: [],
        error: String(e),
      };
    }
  });
</script>

<div class="pb shell" class:light={session.light}>
  <Sidebar />
  <main>
    {#if status && (!status.found || !status.dvdVideo)}
      <FfmpegStatus {status} />
    {/if}
    {#if session.page === "newDisc"}
      <NewDisc />
    {:else if session.page === "match"}
      <Match />
    {:else if session.page === "output"}
      <Output />
    {:else if session.page === "queue"}
      <QueuePage />
    {:else if session.page === "settings"}
      <SettingsPage {status} />
    {:else}
      <p class="muted">Dieser Bereich ist noch in Arbeit.</p>
    {/if}
  </main>
</div>

<style>
  .shell {
    min-height: 100vh;
    display: flex;
    flex-wrap: wrap;
    background: var(--bg);
    color: var(--tx);
  }
  main {
    flex: 999 1 560px;
    min-width: 0;
    box-sizing: border-box;
    padding: 28px 36px 36px;
    display: flex;
    flex-direction: column;
    gap: 22px;
  }
  .muted {
    color: var(--mu);
  }
</style>
