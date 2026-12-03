import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import QueueView from "../../src/lib/components/QueueView.svelte";
import type { Job, Queue, Title } from "../../src/lib/types";

const title = { number: 1, durationSecs: 2700 } as unknown as Title;

function job(id: number, extra: Partial<Job> = {}): Job {
  return {
    id,
    label: `Disc ${id}`,
    fromDrive: true,
    items: [{ title, range: null, output: "F:\\A\\Film.mkv", episode: null }],
    profile: null,
    metadata: null,
    status: "failed",
    readNext: 0,
    encodeNext: 0,
    staged: [null],
    itemPercent: 0,
    etaSecs: null,
    error: "Lesefehler bei 0:41:12 von 1:32:00",
    warnings: [],
    log: [],
    ...extra,
  };
}

const noop = () => {};
const props = (queue: Queue, onRescueSectors = vi.fn()) => ({
  queue,
  onPause: noop,
  onCancel: noop,
  onRemove: noop,
  onMove: noop,
  onRetry: noop,
  onRescue: noop,
  onRescueSectors,
});

describe("Sektorgenaue Rettung in der Warteschlange", () => {
  it("bietet „Sektorgenau retten“ bei Lesefehlern an", async () => {
    const onRescueSectors = vi.fn();
    render(
      QueueView,
      props(
        {
          paused: false,
          jobs: [job(1, { rescuable: true }), job(2, { error: "Platte voll" })],
        },
        onRescueSectors,
      ),
    );
    expect(screen.queryByRole("button", { name: "Job 2 sektorgenau retten" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Job 1 sektorgenau retten" }));
    expect(onRescueSectors).toHaveBeenCalledWith(1);
  });

  it("bietet es auch an, wenn der Lückenmodus schon lief", () => {
    render(
      QueueView,
      props({
        paused: false,
        jobs: [job(4, { rescue: true, error: "Zu viele Lücken" })],
      }),
    );
    expect(screen.getByRole("button", { name: "Job 4 sektorgenau retten" })).toBeTruthy();
  });

  it("zeigt die sektorgenaue Rettung am Job", () => {
    render(
      QueueView,
      props({
        paused: false,
        jobs: [job(3, { status: "reading", error: null, rescue: true, rescueSectors: true })],
      }),
    );
    expect(screen.getByText("Sektorgenau")).toBeTruthy();
    expect(screen.queryByText("Rettungsmodus")).toBeNull();
  });
});
