<script lang="ts">
  let {
    armed,
    pendingSecs,
    onToggle,
    onAbort,
  }: {
    armed: boolean;
    /** Seconds until Windows shuts down; `null` = nothing scheduled. */
    pendingSecs: number | null;
    onToggle: (armed: boolean) => void;
    onAbort: () => void;
  } = $props();

  // Counts down locally from the moment the shutdown was scheduled.
  let left = $state<number | null>(null);
  $effect(() => {
    left = pendingSecs;
    if (pendingSecs === null) return;
    const t = setInterval(() => {
      if (left !== null && left > 0) left -= 1;
    }, 1000);
    return () => clearInterval(t);
  });
</script>

<label
  class="toggle"
  title="Fährt Windows herunter, sobald alle Aufträge fertig sind. Gilt nur einmal und muss jedes Mal neu gesetzt werden."
>
  <input
    type="checkbox"
    checked={armed}
    onchange={(e) => onToggle((e.currentTarget as HTMLInputElement).checked)}
  />
  Nach Abschluss herunterfahren
</label>

{#if left !== null}
  <div class="alert" role="alert">
    <span>Die Warteschlange ist fertig – der Rechner fährt in {left} s herunter.</span>
    <button type="button" class="ghost" onclick={() => onAbort()}>Herunterfahren abbrechen</button>
  </div>
{/if}

<style>
  .toggle {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    font-size: 13px;
    color: var(--mu);
    cursor: pointer;
  }
  .toggle input {
    width: 18px;
    height: 18px;
    accent-color: var(--ac);
  }
  .alert {
    flex-basis: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--err-soft);
    color: var(--err);
  }
  .ghost {
    min-height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-control);
    border: 1px solid var(--line);
    background: transparent;
    cursor: pointer;
  }
</style>
