<script lang="ts">
  import { session, type Page } from "../session.svelte";

  const items: { page: Page; label: string; icon: string }[] = [
    {
      page: "newDisc",
      label: "Neue Disc",
      icon: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm0 6.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z",
    },
    { page: "match", label: "Zuordnung", icon: "M4 6h10M4 12h16M4 18h12" },
    { page: "output", label: "Ausgabe", icon: "M5 8h14M5 16h14" },
    { page: "queue", label: "Warteschlange", icon: "M4 5h16M4 12h16M4 19h16" },
    {
      page: "settings",
      label: "Einstellungen",
      icon: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 3v3M12 18v3M3 12h3M18 12h3",
    },
  ];
</script>

<nav aria-label="Hauptnavigation">
  <div class="brand">
    <svg width="28" height="28" viewBox="0 0 28 28" aria-hidden="true">
      <rect x="2" y="2" width="11" height="11" rx="2" fill="var(--ac)" />
      <rect
        x="15"
        y="2"
        width="11"
        height="11"
        rx="2"
        fill="none"
        stroke="var(--mu)"
        stroke-width="1.6"
      />
      <rect
        x="2"
        y="15"
        width="11"
        height="11"
        rx="2"
        fill="none"
        stroke="var(--mu)"
        stroke-width="1.6"
      />
      <rect
        x="15"
        y="15"
        width="11"
        height="11"
        rx="2"
        fill="none"
        stroke="var(--mu)"
        stroke-width="1.6"
      />
    </svg>
    <span>Plattenbau</span>
  </div>
  {#each items as item (item.page)}
    <button
      type="button"
      class="item"
      class:active={session.page === item.page}
      aria-current={session.page === item.page ? "page" : undefined}
      onclick={() => (session.page = item.page)}
    >
      <svg
        width="18"
        height="18"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        stroke-width="1.8"
        stroke-linecap="round"
        aria-hidden="true"
      >
        <path d={item.icon} />
      </svg>
      {item.label}
    </button>
  {/each}
  <div class="grow"></div>
  <button type="button" class="item theme" onclick={() => (session.light = !session.light)}>
    <svg
      width="18"
      height="18"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="1.8"
      aria-hidden="true"
    >
      <path d="M12 3a9 9 0 1 0 9 9 7 7 0 0 1-9-9z" />
    </svg>
    {session.light ? "Dunkles Design" : "Helles Design"}
  </button>
  <span class="attribution">Metadaten: TMDB · TVmaze · Fanart.tv</span>
</nav>

<style>
  nav {
    flex: 1 1 232px;
    max-width: 100%;
    box-sizing: border-box;
    padding: 20px 14px;
    background: var(--s1);
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px 20px;
    font-family: var(--font-head);
    font-weight: 700;
    font-size: 19px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-control);
    background: transparent;
    color: var(--mu);
    text-align: left;
    cursor: pointer;
  }
  .item:hover {
    color: var(--tx);
  }
  .item.active {
    background: var(--ac-soft);
    color: var(--tx);
    font-weight: 600;
  }
  .item.active svg {
    stroke: var(--ac-ink);
  }
  .theme {
    border: 1px solid var(--line);
    color: var(--tx);
  }
  .grow {
    flex-grow: 1;
    min-height: 24px;
  }
  .attribution {
    padding: 8px 12px 0;
    font-size: 11px;
    color: var(--mu);
  }
</style>
