import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, expect, it, vi } from "vitest";

import Output from "../../src/lib/pages/Output.svelte";
import { session } from "../../src/lib/session.svelte";
import type { SourceAnalysis } from "../../src/lib/types";

vi.mock("../../src/lib/api", () => ({
  applyTrackRules: vi.fn().mockImplementation(async (t: unknown) => t),
  cancelExport: vi.fn(),
  encoderInfo: vi.fn().mockResolvedValue({ hardware: [] }),
  estimateSize: vi.fn().mockResolvedValue(0),
  queueAdd: vi.fn().mockResolvedValue(1),
  onExportProgress: vi.fn().mockResolvedValue(() => {}),
  previewTargets: vi.fn().mockResolvedValue([]),
}));

import { previewTargets, queueAdd } from "../../src/lib/api";

const dir = "F:\\Archiv\\Serien\\Two and a Half Men (2003)";

beforeEach(() => {
  vi.clearAllMocks();
  session.analysis = {
    kind: "dvd",
    name: "X",
    path: "E:\\",
    titles: [],
    warnings: [],
    unreadable: [],
  } as unknown as SourceAnalysis;
  session.selection = {
    kind: "series",
    provider: "tvmaze",
    id: "130",
    title: "Two and a Half Men",
    year: 2004,
    season: 2,
    disc: 1,
    series: null,
    movie: null,
  };
  session.plan = { items: [] } as never;
  session.targetDir = "F:\\Archiv";
  session.mediaDir = dir;
});

it("gibt den Zielordner an Vorschau und Warteschlange weiter", async () => {
  render(Output);
  await waitFor(() => expect(vi.mocked(previewTargets).mock.calls.at(-1)?.[0].mediaDir).toBe(dir));
  await fireEvent.click(screen.getByRole("button", { name: /Warteschlange/ }));
  await waitFor(() => expect(vi.mocked(queueAdd).mock.calls.at(-1)?.[0].mediaDir).toBe(dir));
});
