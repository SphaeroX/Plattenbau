import { fireEvent, render, screen } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import NewDisc from "../../src/lib/pages/NewDisc.svelte";
import { resetSource, session } from "../../src/lib/session.svelte";
import type { SourceAnalysis, Title } from "../../src/lib/types";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

vi.mock("../../src/lib/api", () => ({
  analyzeSource: vi.fn(),
  cancelAnalyze: vi.fn(),
  cancelExport: vi.fn(),
  ejectDrive: vi.fn(),
  exportTitles: vi.fn(),
  listDrives: vi.fn().mockResolvedValue([]),
  onAnalyzeProgress: vi.fn().mockResolvedValue(() => {}),
  onDrivesChanged: vi.fn().mockResolvedValue(() => {}),
  onExportProgress: vi.fn().mockResolvedValue(() => {}),
  blurayStatus: vi.fn().mockResolvedValue(null),
  blurayKeydbUpdate: vi.fn(),
  bluraySetPlaylist: vi.fn(),
  getSettings: vi.fn().mockResolvedValue({ blurayLegalAck: false }),
  saveSettings: vi.fn(),
}));

const title = (n: number): Title =>
  ({
    number: n,
    input: { kind: "dvdTitle", path: "E:\\", title: n },
    durationSecs: 2700,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: true,
  }) as Title;

const analysis = {
  kind: "dvd",
  name: "SHOW_S1_D1",
  path: "E:\\",
  titles: [title(1), title(2), title(3)],
  warnings: [],
  unreadable: [],
} as unknown as SourceAnalysis;

function footerButtons(): HTMLButtonElement[] {
  return Array.from(document.querySelectorAll("footer.foot button"));
}

beforeEach(() => {
  resetSource();
  session.page = "newDisc";
  session.targetDir = "";
});

describe("Knöpfe auf „Neue Disc“", () => {
  it("zeigt den Hauptweg rechts als gelben Hauptknopf", async () => {
    session.analysis = structuredClone(analysis);
    render(NewDisc);
    const [left, right] = footerButtons();
    expect(right!.textContent).toContain("Weiter: Serie oder Film erkennen");
    expect(right!.classList.contains("primary")).toBe(true);
    expect(left!.textContent).toContain("Rohmaterial exportieren (3)");
    expect(left!.classList.contains("secondary")).toBe(true);
  });

  it("erklärt, was der Direktexport tut", async () => {
    session.analysis = structuredClone(analysis);
    render(NewDisc);
    const raw = screen.getByRole("button", { name: /Rohmaterial exportieren/ });
    expect(raw.textContent).toMatch(/ohne Umwandlung/);
  });

  it("Weiter braucht nur die Analyse, keinen Zielordner", async () => {
    session.analysis = structuredClone(analysis);
    render(NewDisc);
    const next = screen.getByRole("button", { name: /Weiter: Serie oder Film erkennen/ });
    expect((next as HTMLButtonElement).disabled).toBe(false);
    expect(
      (screen.getByRole("button", { name: /Rohmaterial exportieren/ }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
    await fireEvent.click(next);
    expect(session.page).toBe("match");
  });

  it("ohne Analyse sind beide Knöpfe gesperrt", () => {
    render(NewDisc);
    expect(footerButtons().every((b) => b.disabled)).toBe(true);
  });
});

describe("Titelfilter auf „Neue Disc“ (Task_38)", () => {
  it("merkt sich den Filter im session-Zustand", async () => {
    session.analysis = structuredClone(analysis);
    const { unmount } = render(NewDisc);
    await fireEvent.click(screen.getByRole("button", { name: "Doppelte ausblenden" }));
    expect(session.titleFilter.hideDuplicates).toBe(true);
    unmount();
    render(NewDisc);
    expect(
      screen.getByRole("button", { name: "Doppelte ausblenden" }).getAttribute("aria-pressed"),
    ).toBe("true");
    session.titleFilter = { ...session.titleFilter, hideDuplicates: false };
  });
});
