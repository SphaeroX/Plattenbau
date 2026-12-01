<script lang="ts">
  import type { MediaKind } from "../types";

  let {
    initialTitle = "",
    initialKind = "series",
    onApply,
  }: {
    initialTitle?: string;
    initialKind?: MediaKind;
    onApply: (m: { kind: MediaKind; title: string; year: number | null }) => void;
  } = $props();

  // Start values only; the user edits freely afterwards.
  // svelte-ignore state_referenced_locally
  let kind: MediaKind = $state(initialKind);
  // svelte-ignore state_referenced_locally
  let title = $state(initialTitle);
  let year = $state("");

  let yearNumber = $derived(/^\d{4}$/.test(year.trim()) ? Number(year.trim()) : null);
  let yearInvalid = $derived(year.trim() !== "" && yearNumber === null);

  function apply(e: SubmitEvent) {
    e.preventDefault();
    if (!title.trim() || yearInvalid) return;
    onApply({ kind, title: title.trim(), year: yearNumber });
  }
</script>

<form class="row" aria-label="Von Hand benennen" onsubmit={apply}>
  <div class="field small">
    <label for="manual-kind">Art</label>
    <select id="manual-kind" bind:value={kind}>
      <option value="series">Serie</option>
      <option value="movie">Film</option>
    </select>
  </div>
  <div class="field grow">
    <label for="manual-title">Titel</label>
    <input id="manual-title" type="text" bind:value={title} />
  </div>
  <div class="field small">
    <label for="manual-year">Jahr (optional)</label>
    <input
      id="manual-year"
      type="text"
      inputmode="numeric"
      maxlength="4"
      bind:value={year}
      aria-invalid={yearInvalid}
    />
  </div>
  <button type="submit" class="ghost" disabled={!title.trim() || yearInvalid}>Übernehmen</button>
</form>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .field.grow {
    flex: 3 1 240px;
  }
  .field.small {
    flex: 0 1 120px;
  }
  label {
    font-size: 13px;
    color: var(--mu);
  }
  input,
  select {
    min-height: 44px;
    box-sizing: border-box;
    padding: 0 10px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: var(--s2);
  }
  input[aria-invalid="true"] {
    border-color: var(--err);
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
    cursor: default;
    opacity: 0.5;
  }
</style>
