<script lang="ts">
  import { bluraySetPlaylist } from "../api";
  import { flagLabel, formatDuration, langList } from "../format";
  import { NO_FILTER, applyFilter, filterActive, hiddenSelected } from "../titleFilter";
  import type { TitleFilter } from "../titleFilter";
  import type { Title, UnreadableTitle } from "../types";

  let {
    titles = $bindable(),
    unreadable = [],
    empty = [],
    discId = null,
    filter = $bindable({ ...NO_FILTER }),
  }: {
    titles: Title[];
    unreadable?: UnreadableTitle[];
    /** Empty filler titles of the disc: shown neutrally, nothing to back up. */
    empty?: UnreadableTitle[];
    discId?: string | null;
    filter?: TitleFilter;
  } = $props();

  let selectedCount = $derived(titles.filter((t) => t.selected).length);
  let visible = $derived(applyFilter(titles, filter));
  let hiddenCount = $derived(titles.length - visible.size);
  let hiddenSel = $derived(hiddenSelected(titles, visible));

  /** "Alle" / "Keine": only the titles the filter shows. */
  function selectVisible(on: boolean) {
    for (const t of titles) if (visible.has(t.number)) t.selected = on;
  }

  /** Number input → minutes or `null` when empty. */
  function minutes(e: Event): number | null {
    const v = (e.currentTarget as HTMLInputElement).value.trim();
    const n = Number(v.replace(",", "."));
    return v === "" || !Number.isFinite(n) ? null : n;
  }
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
        kind: "unreadable" | "empty";
        item: UnreadableTitle;
        number: number;
      };
  let rows: Row[] = $derived(
    [
      ...titles
        .map((t, index): Row => ({ kind: "title", index, number: t.number }))
        .filter((r) => visible.has(r.number)),
      ...unreadable.map((item): Row => ({ kind: "unreadable", item, number: item.number })),
      ...(filter.hideShort ? [] : empty).map((item): Row => ({
        kind: "empty",
        item,
        number: item.number,
      })),
    ].sort((a, b) => a.number - b.number),
  );
</script>

<section class="card" aria-label="Gefundene Titel">
  <header>
    <h2>Gefundene Titel</h2>
    <span class="muted">
      {titles.length} Titel · {selectedCount} ausgewählt{unreadable.length > 0
        ? ` · ${unreadable.length} nicht lesbar`
        : ""}{empty.length > 0 ? ` · ${empty.length} leer` : ""}{hiddenCount > 0
        ? ` · ${hiddenCount} ausgeblendet`
        : ""}
    </span>
  </header>
  <div class="filters" role="group" aria-label="Auswahl und Filter">
    <button type="button" class="ghost" onclick={() => selectVisible(true)}>Alle</button>
    <button type="button" class="ghost" onclick={() => selectVisible(false)}>Keine</button>
    <span class="sep"></span>
    <label class="num">
      Mindestens (min)
      <input
        type="number"
        min="0"
        value={filter.minMins ?? ""}
        oninput={(e) => (filter = { ...filter, minMins: minutes(e) })}
      />
    </label>
    <label class="num">
      Höchstens (min)
      <input
        type="number"
        min="0"
        value={filter.maxMins ?? ""}
        oninput={(e) => (filter = { ...filter, maxMins: minutes(e) })}
      />
    </label>
    <button
      type="button"
      class="toggle"
      aria-pressed={filter.hideDuplicates}
      onclick={() => (filter = { ...filter, hideDuplicates: !filter.hideDuplicates })}
    >
      Doppelte ausblenden
    </button>
    <button
      type="button"
      class="toggle"
      aria-pressed={filter.hideShort}
      onclick={() => (filter = { ...filter, hideShort: !filter.hideShort })}
    >
      Kurze ausblenden
    </button>
    <button
      type="button"
      class="toggle"
      aria-pressed={filter.hidePlayAll}
      onclick={() => (filter = { ...filter, hidePlayAll: !filter.hidePlayAll })}
    >
      Play-All ausblenden
    </button>
    {#if filterActive(filter)}
      <button type="button" class="ghost" onclick={() => (filter = { ...NO_FILTER })}>
        Filter zurücksetzen
      </button>
    {/if}
  </div>
  {#if hiddenSel > 0}
    <p class="hidden-warn" role="status">
      {hiddenSel === 1
        ? "1 ausgewählter Titel ausgeblendet"
        : `${hiddenSel} ausgewählte Titel ausgeblendet`} – wird trotzdem exportiert.
    </p>
  {/if}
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
                {#if t.bluray && t.bluray.angles > 1}
                  <span
                    class="chip info"
                    title="Gesichert wird der erste Blickwinkel (Hauptfassung)"
                  >
                    {t.bluray.angles} Blickwinkel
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
                {#if t.rescue}
                  <span class="chip warn" title={t.rescue}>Wird gerettet</span>
                {/if}
                {#each t.flags as f, fi (fi)}
                  <span class="chip">{flagLabel(f)}</span>
                {/each}
              </td>
            </tr>
          {:else}
            {@const u = row.item}
            <tr class={row.kind} aria-disabled="true">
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
                {#if row.kind === "empty"}
                  <span class="chip">Leer</span>
                {:else}
                  <span class="chip bad">Nicht lesbar</span>
                {/if}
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
  tr.unreadable td,
  tr.empty td {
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
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 0 0 10px;
  }
  .sep {
    width: 1px;
    height: 20px;
    background: var(--line);
  }
  .num {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--mu);
  }
  .num input {
    width: 64px;
    min-height: 28px;
    padding: 0 6px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    color: inherit;
  }
  .toggle {
    min-height: 28px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: transparent;
    color: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .toggle[aria-pressed="true"] {
    border-color: var(--ac-ink);
    background: var(--ac-soft);
    color: var(--ac-ink);
  }
  .hidden-warn {
    margin: 0 0 10px;
    font-size: 12px;
    color: var(--ac-ink);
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
