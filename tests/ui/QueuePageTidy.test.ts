import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import QueuePage from "../../src/lib/pages/QueuePage.svelte";
import { session } from "../../src/lib/session.svelte";
import type { Job, Queue, Title } from "../../src/lib/types";

const done: Job = {
  id: 1,
  label: "Disc 1",
  fromDrive: false,
  items: [
    {
      title: { number: 1, durationSecs: 60 } as unknown as Title,
      range: null,
      output: "F:/A/x.mkv",
      episode: null,
    },
  ],
  profile: null,
  metadata: null,
  status: "done",
  readNext: 1,
  encodeNext: 1,
  staged: [null],
  itemPercent: 0,
  etaSecs: null,
  error: null,
  warnings: [],
  log: [],
};
const queue: Queue = { paused: false, jobs: [done] };

vi.mock("../../src/lib/api", () => ({
  onQueueChanged: vi.fn().mockResolvedValue(() => {}),
  queueGet: vi.fn(() => Promise.resolve(queue)),
  queueCancel: vi.fn(),
  queueMove: vi.fn(),
  queuePause: vi.fn(),
  queueRemove: vi.fn(),
  queueRemoveFinished: vi.fn().mockResolvedValue(1),
  queueRetry: vi.fn(),
  queueRetryRescue: vi.fn(),
  queueRetryRescueSectors: vi.fn(),
  saveReport: vi.fn(),
}));

import { queueRemoveFinished } from "../../src/lib/api";

describe("QueuePage: Aufräumen", () => {
  it("ruft den Befehl zum Entfernen der fertigen Aufträge", async () => {
    session.queue = structuredClone(queue);
    render(QueuePage);
    await fireEvent.click(await screen.findByRole("button", { name: "Aufräumen (1 fertig)" }));
    await waitFor(() => expect(queueRemoveFinished).toHaveBeenCalledOnce());
  });
});
