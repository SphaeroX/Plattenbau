import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, expect, it, vi } from "vitest";

import Output from "../../src/lib/pages/Output.svelte";
import { session } from "../../src/lib/session.svelte";
import type { SourceAnalysis } from "../../src/lib/types";

vi.mock("../../src/lib/api", () => ({
  applyTrackRules: vi.fn().mockImplementation(async (t: unknown) => t),
  blurayStatus: vi.fn(),
  cancelExport: vi.fn(),
  encoderInfo: vi.fn().mockResolvedValue({ hardware: [] }),
  estimateSize: vi.fn().mockResolvedValue(0),
  getSettings: vi.fn(),
  queueAdd: vi.fn().mockResolvedValue(1),
  onExportProgress: vi.fn().mockResolvedValue(() => {}),
  previewTargets: vi.fn().mockResolvedValue([]),
}));

import { blurayStatus, getSettings, queueAdd } from "../../src/lib/api";

function makemkvStatus(exe: string | null) {
  return { makemkv: exe } as never;
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(blurayStatus).mockResolvedValue(
    makemkvStatus("C:\\Program Files\\MakeMKV\\makemkvcon64.exe"),
  );
  vi.mocked(getSettings).mockResolvedValue({ blurayBackend: "auto" } as never);
  session.analysis = {
    kind: "bluray",
    name: "Film",
    path: "E:\\",
    titles: [],
    warnings: [],
    unreadable: [],
  } as unknown as SourceAnalysis;
  session.selection = {
    kind: "movie",
    provider: "tmdb",
    id: "1",
    title: "Film",
    year: 2000,
    season: 0,
    disc: 1,
    series: null,
    movie: null,
  } as never;
  session.plan = { items: [] } as never;
  session.targetDir = "F:\\Archiv";
  session.mediaDir = "";
});

it("erlaubt das Disc-Backup mit MakeMKV und reicht backup: true weiter", async () => {
  vi.mocked(getSettings).mockResolvedValue({ blurayBackend: "makemkv" } as never);
  render(Output);
  const box = (await screen.findByLabelText(
    "Vollständiges Disc-Backup (nur mit MakeMKV)",
  )) as HTMLInputElement;
  await waitFor(() => expect(box.disabled).toBe(false));
  await fireEvent.click(box);
  expect(box.checked).toBe(true);
  await fireEvent.click(screen.getByRole("button", { name: /Warteschlange/ }));
  await waitFor(() =>
    expect(vi.mocked(queueAdd)).toHaveBeenCalledWith(expect.objectContaining({ backup: true })),
  );
});

it("graut das Disc-Backup bei libbluray aus und erklärt warum", async () => {
  vi.mocked(getSettings).mockResolvedValue({ blurayBackend: "libbluray" } as never);
  render(Output);
  const box = (await screen.findByLabelText(
    "Vollständiges Disc-Backup (nur mit MakeMKV)",
  )) as HTMLInputElement;
  await waitFor(() => expect(box.disabled).toBe(true));
  expect(screen.getByText(/Backend „libbluray“/)).toBeTruthy();
  expect(box.checked).toBe(false);
});

it("graut das Disc-Backup ohne gefundenes MakeMKV aus", async () => {
  vi.mocked(blurayStatus).mockResolvedValue(makemkvStatus(null));
  render(Output);
  const box = (await screen.findByLabelText(
    "Vollständiges Disc-Backup (nur mit MakeMKV)",
  )) as HTMLInputElement;
  await waitFor(() => expect(box.disabled).toBe(true));
  expect(screen.getByText(/MakeMKV.*nicht gefunden/)).toBeTruthy();
});

it("graut das Disc-Backup für ein Blu-ray-ISO aus", async () => {
  vi.mocked(getSettings).mockResolvedValue({ blurayBackend: "makemkv" } as never);
  session.analysis = { ...session.analysis!, path: "D:\\Abbilder\\Film.ISO" } as SourceAnalysis;
  render(Output);
  const box = (await screen.findByLabelText(
    "Vollständiges Disc-Backup (nur mit MakeMKV)",
  )) as HTMLInputElement;
  await waitFor(() => expect(blurayStatus).toHaveBeenCalled());
  expect(box.disabled).toBe(true);
  expect(screen.getByText(/keine ISO-Abbilder/)).toBeTruthy();
});

it("graut das Disc-Backup für einen Disc-Ordner auf der Festplatte aus", async () => {
  vi.mocked(getSettings).mockResolvedValue({ blurayBackend: "makemkv" } as never);
  session.analysis = { ...session.analysis!, path: "D:\\Rips\\Film" } as SourceAnalysis;
  render(Output);
  const box = (await screen.findByLabelText(
    "Vollständiges Disc-Backup (nur mit MakeMKV)",
  )) as HTMLInputElement;
  await waitFor(() => expect(blurayStatus).toHaveBeenCalled());
  expect(box.disabled).toBe(true);
  expect(screen.getByText(/nur direkt vom Laufwerk/)).toBeTruthy();
});
