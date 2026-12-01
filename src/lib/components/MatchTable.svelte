<script lang="ts">
  import { formatDuration } from "../format";
  import {
    assignmentLabel,
    assignmentOptions,
    assignmentToValue,
    isConfident,
    MANUAL_EPISODE,
    nextEpisodeNumber,
    valueToAssignment,
    withCustomTitle,
    withEpisodeNumber,
  } from "../plan";
  import type { Assignment, Episode, MatchPlan } from "../types";

  let {
    plan = $bindable(),
    episodes,
    season,
    movie,
    targets = [],
  }: {
    plan: MatchPlan;
    episodes: Episode[];
    season: number;
    movie: boolean;
    targets?: { path: string | null; exists: boolean }[];
  } = $props();

  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

  let options = $derived(assignmentOptions(episodes, season, movie));

  function deviation(secs: number | null): string {
    if (secs === null) return "–";
    const sign = secs >= 0 ? "+" : "−";
    const a = Math.round(Math.abs(secs));
    return `${sign}${Math.floor(a / 60)}:${String(a % 60).padStart(2, "0")}`;
  }

  function change(i: number, value: string) {
    const item = plan.items[i];
    if (!item) return;
    item.assignment =
      value === MANUAL_EPISODE
        ? { kind: "episodes", season, numbers: [nextEpisodeNumber(plan.items, i)] }
        : valueToAssignment(value, season, `Extra ${i + 1}`);
    item.confidence = 1; // confirmed by the user
  }

  /** Replace the assignment of row `i` with a hand-edited one. */
  function edit(i: number, f: (a: Assignment) => Assignment) {
    const item = plan.items[i];
    if (!item) return;
    item.assignment = f(item.assignment);
    item.confidence = 1;
  }

  /** Dropdown entries for one row; a hand-typed episode number gets its own entry. */
  function rowOptions(a: Assignment) {
    const value = assignmentToValue(a);
    if (a.kind === "unreadable" || options.some((o) => o.value === value)) return options;
    return [{ value, label: assignmentLabel(a, episodes) }, ...options];
  }

  /** Metadata title(s) of the episodes, shown as placeholder for the own title. */
  function metaTitle(a: Assignment): string {
    if (a.kind !== "episodes" && a.kind !== "namedEpisodes") return "";
    return a.numbers
      .map((n) => episodes.find((e) => e.season === a.season && e.number === n)?.title)
      .filter((t): t is string => !!t)
      .join(" / ");
  }

  const titleLabel = (n: number, part: number | null) =>
    `${String(n).padStart(2, "0")}${part ? ` · Teil ${part}` : ""}`;
</script>

<section class="card" aria-label="Zuordnung prüfen">
  <header>
    <div>
      <h2>Zuordnung prüfen</h2>
      <span class="muted">
        Vorschlag nach Laufzeit und Disc-Nummer – bitte bestätigen oder korrigieren
      </span>
    </div>
    <div class="legend">
      <span><span class="dot ok"></span>sicher</span>
      <span><span class="dot warn"></span>prüfen</span>
    </div>
  </header>
  <div class="scroll">
    <table>
      <thead>
        <tr>
          <th scope="col">DVD-Titel</th>
          <th scope="col">Laufzeit</th>
          <th scope="col">Zuordnung</th>
          <th scope="col">Abweichung</th>
          {#if targets.length > 0}<th scope="col">Datei im Archiv</th>{/if}
        </tr>
      </thead>
      <tbody>
        {#each plan.items as item, i (item.titleNumber + "-" + (item.part ?? 0) + "-" + i)}
          {@const label = titleLabel(item.titleNumber, item.part)}
          {@const a = item.assignment}
          <tr class:unreadable={a.kind === "unreadable"} aria-disabled={a.kind === "unreadable"}>
            <td class="mono">{label}</td>
            <td class="mono">
              {a.kind === "unreadable" ? "–" : formatDuration(item.durationSecs)}
            </td>
            <td>
              {#if a.kind === "unreadable"}
                <div class="sel">
                  <span class="dot off" role="img" aria-label="nicht lesbar"></span>
                  <div class="why">
                    <strong>Nicht lesbar</strong>
                    <span>{a.reason}</span>
                  </div>
                </div>
              {:else}
                <div class="sel">
                  {#if isConfident(item.confidence)}
                    <span class="dot ok" role="img" aria-label="sicher"></span>
                  {:else}
                    <span class="dot warn" role="img" aria-label="bitte prüfen"></span>
                  {/if}
                  <select
                    aria-label={`Zuordnung für Titel ${label}`}
                    value={assignmentToValue(a)}
                    onchange={(e) => change(i, e.currentTarget.value)}
                  >
                    {#each rowOptions(a) as o (o.value)}<option value={o.value}>
                        {o.label}
                      </option>{/each}
                  </select>
                </div>
                {#if a.kind === "episodes" || a.kind === "namedEpisodes"}
                  <div class="manual">
                    <input
                      class="num"
                      type="number"
                      min="0"
                      aria-label={`Episodennummer für Titel ${label}`}
                      title="Episodennummer von Hand"
                      value={a.numbers[0] ?? ""}
                      oninput={(e) => {
                        const n = Number(e.currentTarget.value);
                        if (Number.isInteger(n) && n >= 0 && e.currentTarget.value !== "") {
                          edit(i, (x) => withEpisodeNumber(x, n));
                        }
                      }}
                    />
                    <input
                      class="name"
                      type="text"
                      aria-label={`Episodentitel für Titel ${label}`}
                      placeholder={metaTitle(a) || "Eigener Episodentitel"}
                      value={a.kind === "namedEpisodes" ? a.title : ""}
                      oninput={(e) => {
                        const v = e.currentTarget.value;
                        edit(i, (x) => withCustomTitle(x, v));
                      }}
                    />
                  </div>
                {:else if a.kind === "extra"}
                  <div class="manual">
                    <input
                      class="name"
                      type="text"
                      aria-label={`Name für Titel ${label}`}
                      value={a.name}
                      oninput={(e) => {
                        const v = e.currentTarget.value;
                        edit(i, (x) => withCustomTitle(x, v));
                      }}
                    />
                  </div>
                {/if}
              {/if}
            </td>
            <td class="muted">{deviation(item.deviationSecs)}</td>
            {#if targets.length > 0}
              {@const tg = targets[i]}
              <td class="target">
                {#if tg?.path}
                  <span class="mono small" title={tg.path}>{fileName(tg.path)}</span>
                  {#if tg.exists}<span class="chip">existiert bereits</span>{/if}
                {:else}
                  <span class="muted">wird nicht exportiert</span>
                {/if}
              </td>
            {/if}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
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
    align-items: center;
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
  .legend {
    display: flex;
    gap: 12px;
    font-size: 12px;
    color: var(--mu);
  }
  .legend > span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .dot {
    display: inline-block;
    flex: 0 0 10px;
    width: 10px;
    height: 10px;
  }
  .dot.ok {
    border-radius: 50%;
    background: var(--ok);
  }
  .dot.warn {
    border-radius: 2px;
    background: var(--ac);
  }
  .dot.off {
    border-radius: 50%;
    border: 2px solid var(--mu);
    box-sizing: border-box;
  }
  tr.unreadable td {
    color: var(--mu);
    background: var(--s2);
  }
  .why {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .why strong {
    font-weight: 600;
  }
  .manual {
    display: flex;
    gap: 6px;
    margin-top: 6px;
    padding-left: 18px;
  }
  .manual input {
    min-height: 32px;
    box-sizing: border-box;
    padding: 0 8px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
    font-size: 13px;
  }
  .manual .num {
    width: 64px;
  }
  .manual .name {
    flex: 1 1 auto;
    min-width: 200px;
  }
  .scroll {
    overflow-x: auto;
  }
  table {
    width: 100%;
    min-width: 680px;
    border-collapse: collapse;
    font-size: 13px;
  }
  th {
    text-align: left;
    font-weight: 500;
    color: var(--mu);
    padding: 10px 8px;
  }
  th:first-child,
  td:first-child {
    padding-left: var(--space-card);
  }
  td {
    padding: 8px;
    border-top: 1px solid var(--line);
  }
  .mono {
    font-family: var(--font-mono);
  }
  .small {
    font-size: 12px;
  }
  .target {
    max-width: 380px;
  }
  .target .mono {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chip {
    display: inline-block;
    margin-top: 2px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--ac-soft);
    color: var(--ac-ink);
    font-size: 11px;
  }
  .sel {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  select {
    min-height: 38px;
    min-width: 280px;
    padding: 0 8px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
  }
</style>
