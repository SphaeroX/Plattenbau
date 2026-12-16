import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import QueuePage from "../../src/lib/pages/QueuePage.svelte";
import { session } from "../../src/lib/session.svelte";
import type { IsoProgressData, Job, Queue, Title, TitleInput } from "../../src/lib/types";

const save = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: (...a: unknown[]) => save(...a) }));

let progressListener: ((p: IsoProgressData) => void) | null = null;

vi.mock("../../src/lib/api", () => ({
  onQueueChanged: vi.fn().mockResolvedValue(() => {}),
  queueGet: vi.fn(() => Promise.resolve(currentQueue)),
  queueCancel: vi.fn(),
  queueMove: vi.fn(),
  queuePause: vi.fn(),
  queueRemove: vi.fn(),
  queueRemoveFinished: vi.fn().mockResolvedValue(0),
  queueRetry: vi.fn(),
  queueRetryRescue: vi.fn(),
  queueRetryRescueSectors: vi.fn(),
  saveReport: vi.fn(),
  exportIso: vi.fn(),
  cancelIso: vi.fn(),
  onIsoProgress: vi.fn((cb: (p: IsoProgressData) => void) => {
    progressListener = cb;
    return Promise.resolve(() => {});
  }),
}));

import { cancelIso, exportIso } from "../../src/lib/api";

let currentQueue: Queue = { paused: false, jobs: [] };

function input(kind: "blurayFolder" | "blurayIso" | "file"): TitleInput {
  if (kind === "blurayFolder") return { kind: "blurayTitle", path: "E:\\Filme\\Film", playlist: 1 };
  if (kind === "blurayIso")
    return { kind: "blurayTitle", path: "E:\\Filme\\Film.iso", playlist: 1 };
  return { kind: "file", path: "E:\\Filme\\Film.mkv" };
}

function job(id: number, status: Job["status"], extra: Partial<Job> = {}): Job {
  const title = { number: 1, durationSecs: 5400, input: input("blurayFolder") } as unknown as Title;
  return {
    id,
    label: `Film ${id}`,
    fromDrive: false,
    items: [{ title, range: null, output: `F:\\Archiv\\Film ${id}\\Film.mkv`, episode: null }],
    profile: null,
    metadata: null,
    status,
    readNext: 1,
    encodeNext: 1,
    staged: [null],
    itemPercent: 0,
    etaSecs: null,
    error: null,
    warnings: [],
    log: [],
    ...extra,
  };
}

function backupJob(
  id: number,
  status: Job["status"],
  kind: "blurayFolder" | "blurayIso" | "file" = "blurayFolder",
): Job {
  const j = job(id, status, { backup: true });
  j.items[0]!.title = { number: 1, durationSecs: 5400, input: input(kind) } as unknown as Title;
  return j;
}

function useQueue(jobs: Job[]) {
  currentQueue = { paused: false, jobs };
  session.queue = structuredClone(currentQueue);
}

beforeEach(() => {
  vi.clearAllMocks();
  progressListener = null;
  useQueue([]);
});

describe("ISO-Export in der Warteschlange", () => {
  it("zeigt „Als ISO sichern“ nur bei fertigen Blu-ray-Ordner-Quellen", async () => {
    useQueue([
      backupJob(1, "done"),
      backupJob(2, "encoding"),
      backupJob(3, "done", "blurayIso"),
      backupJob(4, "done", "file"),
    ]);
    render(QueuePage);
    // The finished backup job (output under "Film 1") gets the button; the
    // running one and the ISO/file sources do not.
    await waitFor(() =>
      expect(screen.getAllByRole("button", { name: "Als ISO sichern" })).toHaveLength(1),
    );
  });

  it("zeigt den Knopf auch bei einem fertigen Blu-ray-Ordner-Job ohne Backup", async () => {
    useQueue([job(1, "done")]);
    render(QueuePage);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Als ISO sichern" })).toBeTruthy(),
    );
  });

  it("schlägt ein Ziel vor und ruft exportIso mit Quell- und Zielpfad", async () => {
    vi.mocked(exportIso).mockResolvedValue("ISO gespeichert: Film.iso (1,0 GB).");
    save.mockResolvedValue("F:\\Archiv\\Film 1\\Film.iso");
    useQueue([backupJob(1, "done")]);
    render(QueuePage);
    await fireEvent.click(await screen.findByRole("button", { name: "Als ISO sichern" }));
    await waitFor(() =>
      expect(vi.mocked(exportIso)).toHaveBeenCalledWith(
        "F:\\Archiv\\Film 1\\.plattenbau-backup",
        "F:\\Archiv\\Film 1\\Film.iso",
      ),
    );
    expect(save.mock.calls[0]![0].defaultPath).toBe("F:\\Archiv\\Film 1\\.plattenbau-backup.iso");
    expect((await screen.findByRole("status")).textContent).toContain("ISO gespeichert: Film.iso");
  });

  it("setzt die Fortschrittsanzeige aus dem Event und bricht ab", async () => {
    let resolveExport: (s: string) => void = () => {};
    vi.mocked(exportIso).mockReturnValue(
      new Promise((resolve) => {
        resolveExport = resolve;
      }),
    );
    save.mockResolvedValue("F:\\Archiv\\Film 1.iso");
    useQueue([backupJob(1, "done")]);
    render(QueuePage);
    await fireEvent.click(await screen.findByRole("button", { name: "Als ISO sichern" }));
    await waitFor(() => expect(vi.mocked(exportIso)).toHaveBeenCalledOnce());
    await waitFor(() => expect(progressListener).not.toBeNull());
    progressListener!({ written: 50, total: 100 });
    await waitFor(() =>
      expect(
        screen.getByRole("progressbar", { name: "ISO-Fortschritt" }).getAttribute("aria-valuenow"),
      ).toBe("50"),
    );
    expect(screen.getByText("50 %")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Abbrechen" }));
    await waitFor(() => expect(vi.mocked(cancelIso)).toHaveBeenCalledOnce());
    resolveExport("ISO gespeichert: Film 1.iso (1,0 GB).");
  });

  it("zeigt Fehler deutsch an", async () => {
    vi.mocked(exportIso).mockRejectedValue("Keine Blu-ray-Struktur (BDMV) im Quellordner");
    save.mockResolvedValue("F:\\Archiv\\Film 1.iso");
    useQueue([backupJob(1, "done")]);
    render(QueuePage);
    await fireEvent.click(await screen.findByRole("button", { name: "Als ISO sichern" }));
    expect((await screen.findByRole("alert")).textContent).toContain(
      "Keine Blu-ray-Struktur (BDMV) im Quellordner",
    );
  });
});
