<script lang="ts">
  import { bluraySetPlaylist } from "../api";
  import { flagLabel, formatDuration, langList } from "../format";
  import type { Title, UnreadableTitle } from "../types";

  let {
    titles = $bindable(),
    unreadable = [],
    discId = null,
  }: { titles: Title[]; unreadable?: UnreadableTitle[]; discId?: string | null } = $props();

  let selectedCount = $derived(titles.filter((t) => t.selected).length);
  let remembered = $state<number | null>(null);
  let rememberError: string | null = $state(null);

  const verdictLabel = {
    confirmed: "bestätigt",
    suspected: "verdächtig",
    alternative: "Alternative",
  } as const;

  async function remember(playlist: number) {
    if (!discId) return;
    rememberError = null;
    try {
      await bluraySetPlaylist(discId, playlist);
      remembered = playlist;
    } catch (e) {
      rememberError = String(e);
    }
  }

  /** Readable titles (by index, for binding) and unreadable ones, in title order. */
  type Row =
    | { kind: "title"; index: number; number: number }
    | {
        kind: "unreadable";
        item: UnreadableTitle;
        number: number;
      };
  let rows: Row[] = $derived(
    [
      ...titles.map((t, index): Row => ({ kind: "title", index, number: t.number })),
      ...unreadable.map((item): Row => ({ kind: "unreadable", item, number: item.number })),
    ].sort((a, b) => a.number - b.number),
  );
</script>

<section class="card" aria-label="Gefundene Titel">
  <header>
    <h2>Gefundene Titel</h2>
    <span class="muted">
      {titles.length} Titel · {selectedCount} ausgewählt{unreadable.length > 0
        ? ` · ${unreadable.length} nicht lesbar`
        : ""}
    </span>
  </header>
  <div class="scroll">
    <table>
      <thead>
        <tr>
          <th scope="col" class="check"><span class="sr-only">Auswahl</span></th>
          <th scope="col">Titel</th>
          <th scope="col">Playlist</th>
          <th scope="col">Segmente</th>
          <th scope="col">Laufzeit</th>
          <th scope="col">Kapitel</th>
          <th scope="col">Ton</th>
          <th scope="col">Untertitel</th>
          <th scope="col">Hinweis</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.kind + row.number)}
          {#if row.kind === "title"}
            {@const t = titles[row.index]!}
            <tr class:dim={!t.selected}>
              <td class="check">
                <input
                  type="checkbox"
                  bind:checked={titles[row.index]!.selected}
                  aria-label={`Titel ${t.number} auswählen`}
                />
              </td>
              <td class="mono">{String(t.number).padStart(2, "0")}</td>
              <td class="mono">
                {t.bluray ? String(t.bluray.playlist).padStart(5, "0") : t.makemkv ? "MKV" : "-"}
              </td>
              <td>{t.bluray ? t.bluray.playitems : (t.makemkv?.source ?? "-")}</td>
              <td class="mono">{formatDuration(t.durationSecs)}</td>
              <td>{t.chapters.length}</td>
              <td>{langList(t.audio.map((a) => a.lang))}</td>
              <td>{langList(t.subtitles.map((s) => s.lang))}</td>
              <td>
                {#if t.obfuscation}
                  <span class="chip" class:bad={t.obfuscation === "alternative"}>
                    {verdictLabel[t.obfuscation]}
                  </span>
                {/if}
                {#if t.bdplusRisk}
                  <span class="chip warn" title="BD+ ohne VM/Tabellen: Bildfehler möglich">
                    BD+ Risiko
                  </span>
                {/if}
                {#if t.transparent}
                  <span
                    class="chip info"
                    title="Über einen Hintergrund-Entschlüsseler gelesen, ohne Kapitel"
                  >
                    Transparent
                  </span>
                {/if}
                {#if t.bluray && discId}
                  <button
                    type="button"
                    class="ghost"
                    aria-label={`Playlist ${t.bluray.playlist} als richtig merken`}
                    onclick={() => remember(t.bluray!.playlist)}
                  >
                    {remembered === t.bluray.playlist ? "Gemerkt" : "Merken"}
                  </button>
                {/if}
                {#each t.flags as f, fi (fi)}
                  <span class="chip">{flagLabel(f)}</span>
                {/each}
              </td>
            </tr>
          {:else}
            {@const u = row.item}
            <tr class="unreadable" aria-disabled="true">
              <td class="check">
                <input
                  type="checkbox"
                  checked={false}
                  disabled
                  aria-label={`Titel ${u.number} auswählen`}
                />
              </td>
              <td class="mono">{String(u.number).padStart(2, "0")}</td>
              <td class="mono">–</td>
              <td>–</td>
              <td class="mono">–</td>
              <td colspan="3" class="name">{u.name}</td>
              <td>
                <span class="chip bad">Nicht lesbar</span>
                <span class="reason">{u.reason}</span>
              </td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
  {#if rememberError}<p class="alert" role="alert">{rememberError}</p>{/if}
</section>

<style>
  .card {
    border-radius: var(--radius-card);
    background: var(--s1);
    border: 1px solid var(--line);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    padding: 16px var(--space-card);
    border-bottom: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
  .muted {
    font-size: 13px;
    color: var(--mu);
  }
  .scroll {
    overflow-x: auto;
  }
  table {
    width: 100%;
    min-width: 720px;
    border-collapse: collapse;
    font-size: 13px;
  }
  th {
    text-align: left;
    font-weight: 500;
    color: var(--mu);
    padding: 10px 8px;
  }
  td {
    padding: 10px 8px;
    border-top: 1px solid var(--line);
  }
  .check {
    padding-left: var(--space-card);
    width: 40px;
  }
  input[type="checkbox"] {
    width: 18px;
    height: 18px;
    accent-color: var(--ac);
  }
  tr.dim {
    color: var(--mu);
  }
  tr.unreadable td {
    color: var(--mu);
    background: var(--s2);
  }
  .name {
    overflow-wrap: anywhere;
  }
  .reason {
    display: block;
    margin-top: 4px;
    font-size: 12px;
  }
  .chip.bad {
    background: var(--err-soft);
    color: var(--err);
  }
  .chip.warn {
    background: var(--warn-soft, var(--info-soft));
    color: var(--warn, var(--info));
  }
  .chip.info {
    background: var(--info-soft);
    color: var(--info);
  }
  .ghost {
    min-height: 28px;
    padding: 0 8px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    color: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .alert {
    margin: 0;
    padding: 10px var(--space-card);
    background: var(--err-soft);
    color: var(--err);
  }
  .mono {
    font-family: var(--font-mono);
  }
  .chip {
    display: inline-block;
    margin-right: 4px;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--s2);
    color: var(--mu);
    font-size: 12px;
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
  }
</style>
