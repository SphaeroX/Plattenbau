import { render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import NewDisc from "../../src/lib/pages/NewDisc.svelte";
import { session, resetSource } from "../../src/lib/session.svelte";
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
  blurayKeydbUpdate: vi.fn().mockResolvedValue("ok"),
  blurayBdplusFetch: vi.fn().mockResolvedValue("ok"),
  bluraySetPlaylist: vi.fn().mockResolvedValue(undefined),
  getSettings: vi.fn().mockResolvedValue({ blurayLegalAck: true }),
  saveSettings: vi.fn().mockResolvedValue(undefined),
}));

const warning = "BDAV (Recorder-Aufnahme) erkannt: Archiviert wird die Clipfolge.";

function title(): Title {
  return {
    number: 1,
    input: { kind: "bluraySegments", files: ["E:\\BDAV\\STREAM\\00001.m2ts"] },
    durationSecs: 1800,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: true,
  };
}

function analysis(patch: Partial<SourceAnalysis> = {}): SourceAnalysis {
  return {
    kind: "bdav",
    name: "RECORDER",
    path: "E:\\",
    titles: [title()],
    warnings: [warning],
    unreadable: [],
    ...patch,
  };
}

describe("NewDisc – BDAV und AVCHD", () => {
  beforeEach(() => {
    resetSource();
    session.page = "newDisc";
    session.targetDir = "F:\\Archiv";
  });
  afterEach(() => resetSource());

  it("zeigt eine BDAV-Aufnahme samt Warnung", async () => {
    session.analysis = analysis();
    render(NewDisc);
    expect(await screen.findByText("BDAV-Aufnahme")).toBeTruthy();
    expect(screen.getByText(warning)).toBeTruthy();
  });

  it("zeigt AVCHD als Disc-Art", async () => {
    session.analysis = analysis({ kind: "avchd", warnings: [] });
    render(NewDisc);
    expect(await screen.findByText("AVCHD")).toBeTruthy();
  });
});
