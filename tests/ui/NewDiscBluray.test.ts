import { fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import NewDisc from "../../src/lib/pages/NewDisc.svelte";
import { session, resetSource } from "../../src/lib/session.svelte";
import type { BlurayStatus, SourceAnalysis, Title } from "../../src/lib/types";

const open = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: (...a: unknown[]) => open(...a) }));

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
  blurayStatus: vi.fn(),
  blurayKeydbUpdate: vi.fn().mockResolvedValue("ok"),
  bluraySetPlaylist: vi.fn().mockResolvedValue(undefined),
  getSettings: vi.fn().mockResolvedValue({ blurayLegalAck: false }),
  saveSettings: vi.fn().mockResolvedValue(undefined),
}));

import { analyzeSource, blurayStatus, getSettings, saveSettings } from "../../src/lib/api";

function title(n: number, patch: Partial<Title> = {}): Title {
  return {
    number: n,
    input: { kind: "blurayTitle", path: "E:\\", playlist: n },
    durationSecs: 450,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: true,
    bluray: {
      playlist: n,
      angles: 1,
      playitems: 4,
      clips: ["00001"],
      obfuscated: false,
    },
    ...patch,
  };
}

function analysis(patch: Partial<SourceAnalysis> = {}): SourceAnalysis {
  return {
    kind: "bluray",
    name: "FILM",
    path: "E:\\",
    titles: [title(800)],
    warnings: ["AACS-verschlüsselte Blu-ray erkannt."],
    unreadable: [],
    discId: "0123456789abcdef0123456789abcdef01234567",
    needsKey: false,
    bdplus: "none",
    obfuscation: null,
    mkbVersion: 82,
    ...patch,
  };
}

function status(patch: Partial<BlurayStatus> = {}): BlurayStatus {
  return {
    level: "aacs",
    libbluray: true,
    aacsDll: "C:\\App\\libaacs.dll",
    bdplusDll: null,
    keydb: {
      path: "C:\\Users\\x\\AppData\\Roaming\\aacs\\KEYDB.cfg",
      exists: true,
      entries: 10,
      withVuk: 10,
      withUnitKeys: 0,
      ageDays: 1,
    },
    bdplusVm: false,
    bdplusTables: 0,
    bdplusVmState: "missing",
    bdplusTableState: "missing",
    hints: [],
    lastDisc: null,
    makemkv: null,
    makemkvVersion: null,
    makemkvLicense: "unknown",
    decrypters: [],
    ...patch,
  };
}

describe("NewDisc – Blu-ray", () => {
  beforeEach(() => {
    resetSource();
    vi.mocked(blurayStatus).mockResolvedValue(status());
    vi.mocked(getSettings).mockResolvedValue({ blurayLegalAck: false } as never);
    vi.mocked(saveSettings).mockClear();
  });
  afterEach(() => resetSource());

  it("zeigt den Kopier-Hinweis und merkt das Wegklicken", async () => {
    render(NewDisc);
    expect(await screen.findByText(/eigenen Discs/)).toBeTruthy();
    await fireEvent.click(screen.getByText("Verstanden"));
    expect(saveSettings).toHaveBeenCalledWith(expect.objectContaining({ blurayLegalAck: true }));
    expect(screen.queryByText(/eigenen Discs/)).toBeNull();
  });

  it("zeigt keinen Hinweis, wenn er bereits bestätigt ist", async () => {
    vi.mocked(getSettings).mockResolvedValue({ blurayLegalAck: true } as never);
    render(NewDisc);
    await screen.findByText(/DVD- oder Blu-ray-Ordner/);
    expect(screen.queryByText(/eigenen Discs/)).toBeNull();
  });

  it("zeigt Disc-Art, MKB, BD+-Zustand, Stufe und Disc-ID", async () => {
    session.analysis = analysis({ bdplus: "neededButUnavailable" });
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    await screen.findByText("AACS");
    expect(screen.getByText("Blu-ray")).toBeTruthy();
    expect(screen.getByText("MKB 82")).toBeTruthy();
    expect(screen.getByText(/BD\+ ohne Material/)).toBeTruthy();
    expect(screen.getByText(/0123456789abcdef/)).toBeTruthy();
    expect(screen.getByText("AACS")).toBeTruthy();
  });

  it("kennzeichnet eine fremde disc.inf am Disc-Kopf", async () => {
    vi.mocked(blurayStatus).mockResolvedValue(
      status({
        lastDisc: {
          discId: "0123456789abcdef0123456789abcdef01234567",
          needsKey: false,
          reason: null,
          discInf: true,
        },
      }),
    );
    session.analysis = analysis();
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    expect(await screen.findByText("disc.inf")).toBeTruthy();
  });

  it("kennzeichnet UHD samt HDR-Format", async () => {
    session.analysis = analysis({
      uhd: {
        aacsVersion: 82,
        busEncryptionRisk: false,
        unitKeysKnown: false,
        libredrive: "available",
        hdr: "dolbyVision",
      },
    });
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    expect(await screen.findByText("UHD")).toBeTruthy();
    expect(screen.getByText("Dolby Vision")).toBeTruthy();
  });

  it("schlägt transparent lesen nach einem fehlenden Schlüssel vor", async () => {
    open.mockResolvedValue("E:\\");
    vi.mocked(blurayStatus).mockResolvedValue(
      status({
        decrypters: [{ kind: "xreveal", process: "Xreveal.exe" }],
      }),
    );
    vi.mocked(analyzeSource).mockRejectedValue(
      new Error("Für diese Blu-ray ist kein Schlüssel bekannt."),
    );
    render(NewDisc);
    await fireEvent.click(await screen.findByText(/Ordner wählen/));
    expect(await screen.findByText(/Hintergrund-Entschlüsseler ist aktiv/)).toBeTruthy();
    const calls = vi.mocked(analyzeSource).mock.calls.length;
    await fireEvent.click(screen.getByText("Transparent lesen"));
    expect(vi.mocked(analyzeSource).mock.calls.length).toBe(calls + 1);
  });

  it("sperrt den Export, wenn alle Titel auf einen Schlüssel warten", async () => {
    session.analysis = analysis({
      titles: [title(800, { needsKey: true }), title(801, { needsKey: true })],
      needsKey: true,
    });
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    const button = await screen.findByRole("button", { name: /Verlustfrei exportieren/ });
    expect((button as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("KEYDB aktualisieren")).toBeTruthy();
  });

  it("sperrt den Export bei Stufe keine", async () => {
    vi.mocked(blurayStatus).mockResolvedValue(status({ level: "none" }));
    session.analysis = analysis();
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    await screen.findByText("keine");
    const button = await screen.findByRole("button", { name: /Verlustfrei exportieren/ });
    expect((button as HTMLButtonElement).disabled).toBe(true);
  });

  it("gibt den Export mit Schlüssel und lesbarem Titel frei", async () => {
    session.analysis = analysis();
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    await screen.findByText("AACS");
    const button = await screen.findByRole("button", { name: /Verlustfrei exportieren/ });
    expect((button as HTMLButtonElement).disabled).toBe(false);
  });

  it("zeigt den BlurayProtected-Fehler mit Handlungsweg statt Titeln", async () => {
    vi.mocked(analyzeSource).mockRejectedValue(
      "Kein Schlüssel für Disc 0123456789abcdef0123456789abcdef01234567. Bitte KEYDB aktualisieren.",
    );
    open.mockResolvedValue("E:\\");
    render(NewDisc);
    await fireEvent.click(await screen.findByText("Ordner wählen …"));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("0123456789abcdef");
    expect(screen.getByText("KEYDB aktualisieren")).toBeTruthy();
    expect(screen.getByText("Einstellungen")).toBeTruthy();
  });

  it("nennt DVD und Blu-ray in den Quelltexten", () => {
    render(NewDisc);
    expect(screen.getByText(/DVD- oder Blu-ray-Ordner/)).toBeTruthy();
  });

  it("zeigt DVD-Strukturschutz samt Lücken-Hinweis", () => {
    session.analysis = analysis({
      kind: "dvd",
      structuralProtection: true,
      mkbVersion: null,
      bdplus: null,
    });
    session.targetDir = "F:\\Archiv";
    render(NewDisc);
    expect(screen.getByText("Strukturschutz")).toBeTruthy();
    expect(screen.getByText(/Lücken/)).toBeTruthy();
  });
});
