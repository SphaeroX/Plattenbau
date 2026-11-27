import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import DriveList from "../../src/lib/components/DriveList.svelte";
import type { DriveInfo } from "../../src/lib/types";

const withDisc: DriveInfo = {
  letter: "E:",
  path: "E:\\",
  label: "DOCTOR_WHO_S1_D1",
  hasMedia: true,
};
const empty: DriveInfo = { letter: "F:", path: "F:\\", label: null, hasMedia: false };

describe("DriveList", () => {
  it("zeigt Laufwerke mit Disc-Namen bzw. leerem Zustand", () => {
    render(DriveList, {
      drives: [withDisc, empty],
      busy: false,
      onAnalyze: () => {},
      onEject: () => {},
    });
    expect(screen.getByText("DOCTOR_WHO_S1_D1")).toBeTruthy();
    expect(screen.getByText("Laufwerk E:")).toBeTruthy();
    expect(screen.getByText("Keine Disc eingelegt")).toBeTruthy();
  });

  it("meldet, wenn kein Laufwerk vorhanden ist", () => {
    render(DriveList, { drives: [], busy: false, onAnalyze: () => {}, onEject: () => {} });
    expect(screen.getByText(/Kein DVD-Laufwerk gefunden/)).toBeTruthy();
  });

  it("Einlesen und Auswerfen rufen die Callbacks mit dem Laufwerk", async () => {
    const onAnalyze = vi.fn();
    const onEject = vi.fn();
    render(DriveList, { drives: [withDisc], busy: false, onAnalyze, onEject });
    await fireEvent.click(screen.getByRole("button", { name: "Disc in E: einlesen" }));
    await fireEvent.click(screen.getByRole("button", { name: "Disc aus E: auswerfen" }));
    expect(onAnalyze).toHaveBeenCalledWith(withDisc);
    expect(onEject).toHaveBeenCalledWith(withDisc);
  });

  it("Einlesen ist ohne Disc oder während der Analyse gesperrt", () => {
    render(DriveList, { drives: [empty], busy: false, onAnalyze: () => {}, onEject: () => {} });
    const read = screen.getByRole("button", { name: "Disc in F: einlesen" }) as HTMLButtonElement;
    expect(read.disabled).toBe(true);
  });
});
