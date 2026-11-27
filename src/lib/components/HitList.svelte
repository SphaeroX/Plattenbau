<script lang="ts">
  import type { SearchHit } from "../types";

  let {
    hits,
    selectedId,
    onPick,
  }: { hits: SearchHit[]; selectedId: string | null; onPick: (h: SearchHit) => void } = $props();

  const label = (h: SearchHit) => (h.year ? `${h.title} (${h.year})` : h.title);
</script>

{#if hits.length === 0}
  <p class="muted">Keine Treffer – Suchbegriff anpassen oder Typ ändern.</p>
{:else}
  <div class="grid" role="radiogroup" aria-label="Treffer">
    {#each hits as h (h.provider + h.id + h.kind)}
      <button
        type="button"
        role="radio"
        aria-checked={selectedId === h.id}
        aria-label={label(h)}
        class="hit"
        class:sel={selectedId === h.id}
        onclick={() => onPick(h)}
      >
        {#if h.poster}
          <img src={h.poster.previewUrl} alt={`Poster: ${label(h)}`} loading="lazy" />
        {:else}
          <div class="ph" aria-hidden="true">Kein Poster</div>
        {/if}
        <span class="info">
          <span class="title">{label(h)}</span>
          <span class="meta">
            <span>{h.kind === "series" ? "Serie" : "Film"}</span> · {h.provider.toUpperCase()}
          </span>
          {#if h.overview}<span class="ov">{h.overview}</span>{/if}
        </span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 12px;
  }
  .hit {
    display: flex;
    gap: 12px;
    padding: 10px;
    border-radius: 10px;
    border: 2px solid transparent;
    background: var(--s2);
    text-align: left;
    cursor: pointer;
  }
  .hit.sel {
    border-color: var(--ac);
  }
  img,
  .ph {
    flex: 0 0 64px;
    width: 64px;
    height: 96px;
    border-radius: 6px;
    object-fit: cover;
    background: var(--line);
  }
  .ph {
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 10px;
    color: var(--mu);
    text-align: center;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  .meta,
  .ov {
    font-size: 12px;
    color: var(--mu);
  }
  .ov {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .muted {
    margin: 0;
    color: var(--mu);
  }
</style>
