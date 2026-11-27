<script lang="ts">
  import { DEFAULT_PROFILE, QUALITIES, encoderLabel, formatSize } from "../profiles";
  import type { HwEncoder, OutputProfile } from "../types";

  let {
    profile = $bindable(),
    hardware,
    sizeMb,
  }: { profile: OutputProfile | null; hardware: HwEncoder[]; sizeMb: number | null } = $props();

  type Kind = "remux" | "h265" | "h264";
  const kinds: { kind: Kind; tag: string; name: string; desc: string }[] = [
    {
      kind: "remux",
      tag: "Archiv",
      name: "Verlustfrei · MKV",
      desc: "Original-Bild und -Ton 1:1, alle Kapitel. Am schnellsten, aber groß.",
    },
    {
      kind: "h265",
      tag: "Empfohlen",
      name: "H.265 · MKV",
      desc: "Sehr gute Qualität bei kleiner Datei, ideal für Jellyfin/Kodi.",
    },
    {
      kind: "h264",
      tag: "Kompatibel",
      name: "H.264 · MP4",
      desc: "Läuft auf fast jedem Gerät, Datei etwas größer.",
    },
  ];

  let current: Kind = $derived(
    profile === null ? "remux" : profile.codec === "h265" ? "h265" : "h264",
  );

  function pick(k: Kind) {
    if (k === "remux") profile = null;
    else if (k === "h265")
      profile = { ...(profile ?? DEFAULT_PROFILE), codec: "h265", container: "mkv" };
    else profile = { ...(profile ?? DEFAULT_PROFILE), codec: "h264", container: "mp4" };
  }
</script>

<section class="wrap" aria-label="Format">
  <h2>Format</h2>
  <div class="cards" role="radiogroup" aria-label="Ausgabeformat">
    {#each kinds as k (k.kind)}
      <button
        type="button"
        role="radio"
        aria-checked={current === k.kind}
        aria-label={`${k.name} – ${k.tag}`}
        class="card"
        class:sel={current === k.kind}
        onclick={() => pick(k.kind)}
      >
        <span class="tag">{k.tag}</span>
        <span class="name">{k.name}</span>
        <span class="desc">{k.desc}</span>
      </button>
    {/each}
  </div>

  <div class="panel">
    <div class="row">
      <span class="muted">Qualität</span>
      <div class="seg" role="group" aria-label="Qualitätsstufe">
        {#each QUALITIES as q (q.value)}
          <button
            type="button"
            aria-pressed={profile?.quality === q.value}
            disabled={profile === null}
            onclick={() => profile && (profile.quality = q.value)}
          >
            {q.label}
          </button>
        {/each}
      </div>
    </div>
    <dl>
      <dt>Encoder</dt>
      <dd>{profile ? encoderLabel(profile, hardware) : "keiner – Daten werden nur kopiert"}</dd>
      <dt>Deinterlacing</dt>
      <dd>{profile ? "Automatisch (bei Halbbildern)" : "nicht nötig"}</dd>
      <dt>Geschätzte Größe</dt>
      <dd>{formatSize(sizeMb)}</dd>
    </dl>
    {#if profile?.container === "mp4"}
      <p class="hint">
        MP4 kann keine DVD-Untertitel speichern – sie werden weggelassen oder (erzwungene)
        eingebrannt.
      </p>
      <label class="check">
        <input type="checkbox" bind:checked={profile.burnForced} />
        Erzwungene Untertitel einbrennen
      </label>
    {/if}
  </div>
</section>

<style>
  .wrap {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 12px;
  }
  .card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 16px;
    border-radius: var(--radius-card);
    border: 2px solid var(--line);
    background: var(--s1);
    text-align: left;
    cursor: pointer;
  }
  .card.sel {
    border-color: var(--ac);
  }
  .tag {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ac-ink);
  }
  .name {
    font-family: var(--font-head);
    font-size: 18px;
    font-weight: 600;
  }
  .desc {
    font-size: 13px;
    color: var(--mu);
  }
  .panel {
    padding: var(--space-card);
    border-radius: var(--radius-card);
    background: var(--s1);
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }
  .seg {
    display: flex;
    padding: 3px;
    border-radius: 9px;
    background: var(--s2);
  }
  .seg button {
    min-height: 38px;
    min-width: 80px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    cursor: pointer;
  }
  .seg button[aria-pressed="true"] {
    background: var(--s1);
    font-weight: 600;
  }
  .seg button:disabled {
    opacity: 0.45;
    cursor: default;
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
  .hint {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--info-soft);
    color: var(--info);
    font-size: 13px;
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
  .muted {
    color: var(--mu);
    font-size: 13px;
  }
</style>
