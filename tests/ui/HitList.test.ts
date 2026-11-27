import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import HitList from "../../src/lib/components/HitList.svelte";
import type { SearchHit } from "../../src/lib/types";

const poster = {
  url: "https://img/original/p.jpg",
  previewUrl: "https://img/w342/p.jpg",
  kind: "poster" as const,
  lang: null,
  source: "tmdb",
};

const hits: SearchHit[] = [
  {
    id: "57243",
    provider: "tmdb",
    kind: "series",
    title: "Doctor Who",
    originalTitle: "Doctor Who",
    year: 2005,
    overview: "Neue Serie.",
    poster,
  },
  {
    id: "121",
    provider: "tmdb",
    kind: "series",
    title: "Doctor Who",
    originalTitle: "Doctor Who",
    year: 1963,
    overview: "",
    poster: null,
  },
];

describe("HitList", () => {
  it("zeigt Treffer mit Jahr, Art und Poster-Vorschau", () => {
    render(HitList, { hits, selectedId: null, onPick: () => {} });
    expect(screen.getByRole("radio", { name: /Doctor Who \(2005\)/ })).toBeTruthy();
    expect(screen.getByRole("radio", { name: /Doctor Who \(1963\)/ })).toBeTruthy();
    const img = screen.getByAltText("Poster: Doctor Who (2005)") as HTMLImageElement;
    expect(img.src).toBe("https://img/w342/p.jpg");
    expect(screen.getAllByText("Serie").length).toBe(2);
  });

  it("markiert die Auswahl und meldet Klicks", async () => {
    const onPick = vi.fn();
    render(HitList, { hits, selectedId: "121", onPick });
    const sel = screen.getByRole("radio", { name: /1963/ });
    expect(sel.getAttribute("aria-checked")).toBe("true");
    await fireEvent.click(screen.getByRole("radio", { name: /2005/ }));
    expect(onPick).toHaveBeenCalledWith(hits[0]);
  });

  it("zeigt einen leeren Zustand", () => {
    render(HitList, { hits: [], selectedId: null, onPick: () => {} });
    expect(screen.getByText(/Keine Treffer/)).toBeTruthy();
  });
});
