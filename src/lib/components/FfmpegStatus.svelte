<script lang="ts">
  import type { FfmpegStatusData } from "../types";

  let { status }: { status: FfmpegStatusData | null } = $props();
</script>

<section class="card" aria-label="FFmpeg-Status">
  <h2>FFmpeg</h2>
  {#if status === null}
    <p class="muted">FFmpeg wird geprüft …</p>
  {:else if !status.found}
    <p class="alert" role="alert">{status.error ?? "FFmpeg wurde nicht gefunden."}</p>
  {:else}
    <dl>
      <dt>Version</dt>
      <dd class="mono">{status.version}</dd>
      <dt>DVD</dt>
      <dd>
        <span class="chip" class:ok={status.dvdVideo} class:err={!status.dvdVideo}>
          DVD-Lesen verfügbar: {status.dvdVideo ? "ja" : "nein"}
        </span>
      </dd>
      <dt>Kopierschutz</dt>
      <dd>
        <span class="chip" class:ok={status.css} class:err={!status.css}>
          CSS-Entschlüsselung: {status.css ? "ja" : "nein"}
        </span>
      </dd>
      <dt>Hardware-Encoder</dt>
      <dd>
        {status.hardwareEncoders.length > 0
          ? status.hardwareEncoders.join(", ")
          : "keine in FFmpeg enthalten – CPU wird genutzt"}
      </dd>
    </dl>
    {#if !status.css}
      <p class="alert" role="alert">
        Dieser FFmpeg-Build kann geschützte DVDs nicht entschlüsseln. Legen Sie eine libdvdcss-DLL
        (libdvdcss-2.dll) in den FFmpeg-Ordner oder nutzen Sie den mitgelieferten Build.
      </p>
    {/if}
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
  }
  .mono {
    font-family: var(--font-mono);
  }
  .muted {
    margin: 0;
    color: var(--mu);
  }
  .alert {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
  .chip {
    display: inline-flex;
    padding: 3px 10px;
    border-radius: 999px;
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
</style>
