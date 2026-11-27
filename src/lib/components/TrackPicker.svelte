<script lang="ts">
  import { langName } from "../format";
  import type { AudioTrack, SubtitleTrack, Title, TrackSelection } from "../types";

  let { titles = $bindable() }: { titles: Title[] } = $props();

  // DVD titles of one disc share their stream layout; the first selected title is the reference.
  let ref = $derived(titles.find((t) => t.selected) ?? titles[0]);
  let sel: TrackSelection = $derived(
    ref?.tracks ?? {
      audio: ref?.audio.map((a) => a.streamIndex) ?? [],
      subtitles: ref?.subtitles.map((s) => s.streamIndex) ?? [],
      defaultAudio: ref?.audio[0]?.streamIndex ?? null,
      forcedSubtitles: [],
    },
  );

  const channels = (n: number) => (n >= 6 ? `${n - 1}.1` : n === 1 ? "1.0" : `${n}.0`);
  const audioLabel = (a: AudioTrack) =>
    [langName(a.lang), `${a.codec.toUpperCase()} ${channels(a.channels)}`, a.title]
      .filter(Boolean)
      .join(" · ");
  const subLabel = (s: SubtitleTrack) =>
    [
      langName(s.lang),
      s.codec === "dvd_subtitle" ? "DVD-Untertitel" : s.codec.toUpperCase(),
      s.forced ? "erzwungen" : null,
      s.title,
    ]
      .filter(Boolean)
      .join(" · ");

  /** Apply a new selection to every title that has these streams. */
  function apply(next: TrackSelection) {
    for (const t of titles) {
      const has = (i: number) =>
        t.audio.some((a) => a.streamIndex === i) || t.subtitles.some((s) => s.streamIndex === i);
      const audio = next.audio.filter(has);
      t.tracks = {
        audio,
        subtitles: next.subtitles.filter(has),
        defaultAudio:
          next.defaultAudio !== null && audio.includes(next.defaultAudio)
            ? next.defaultAudio
            : (audio[0] ?? null),
        forcedSubtitles: next.forcedSubtitles.filter(has),
      };
    }
  }

  function toggle(kind: "audio" | "subtitles", index: number) {
    const list = sel[kind].includes(index)
      ? sel[kind].filter((i) => i !== index)
      : [...sel[kind], index];
    const next = { ...sel, [kind]: list };
    if (kind === "audio" && (next.defaultAudio === null || !list.includes(next.defaultAudio))) {
      next.defaultAudio = list[0] ?? null;
    }
    if (kind === "subtitles") {
      const forced = ref?.subtitles.filter((s) => s.forced).map((s) => s.streamIndex) ?? [];
      next.forcedSubtitles = list.filter((i) => forced.includes(i));
    }
    apply(next);
  }
</script>

<section class="card" aria-label="Spuren">
  <h2>Spuren</h2>
  {#if !ref}
    <p class="muted">Keine Titel ausgewählt.</p>
  {:else}
    <fieldset>
      <legend>Ton</legend>
      {#each ref.audio as a (a.streamIndex)}
        <label class:dim={!sel.audio.includes(a.streamIndex)}>
          <input
            type="checkbox"
            checked={sel.audio.includes(a.streamIndex)}
            aria-label={audioLabel(a)}
            onchange={() => toggle("audio", a.streamIndex)}
          />
          <span>{audioLabel(a)}</span>
          {#if sel.defaultAudio === a.streamIndex}<span class="chip">Standard</span>{/if}
        </label>
      {/each}
    </fieldset>
    <fieldset>
      <legend>Untertitel</legend>
      {#if ref.subtitles.length === 0}<p class="muted">Keine Untertitel vorhanden.</p>{/if}
      {#each ref.subtitles as s (s.streamIndex)}
        <label class:dim={!sel.subtitles.includes(s.streamIndex)}>
          <input
            type="checkbox"
            checked={sel.subtitles.includes(s.streamIndex)}
            aria-label={subLabel(s)}
            onchange={() => toggle("subtitles", s.streamIndex)}
          />
          <span>{subLabel(s)}</span>
        </label>
      {/each}
    </fieldset>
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
  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  legend {
    padding: 0 0 6px;
    font-size: 12px;
    color: var(--mu);
  }
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
  }
  label.dim {
    color: var(--mu);
  }
  input {
    width: 18px;
    height: 18px;
    accent-color: var(--ac);
  }
  .chip {
    margin-left: auto;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--ac-soft);
    color: var(--ac-ink);
    font-size: 12px;
  }
  .muted {
    margin: 0;
    color: var(--mu);
    font-size: 13px;
  }
</style>
