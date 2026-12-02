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
const props = (queue: Queue, onRescue = vi.fn()) => ({
  queue,
  onPause: noop,
  onCancel: noop,
  onRemove: noop,
  onMove: noop,
  onRetry: noop,
  onRescue,
});

describe("Rettungsmodus in der Warteschlange", () => {
  it("bietet „Mit Lücken retten“ nur bei Lesefehlern an", async () => {
    const onRescue = vi.fn();
    render(
      QueueView,
      props(
        {
          paused: false,
          jobs: [job(1, { rescuable: true }), job(2, { error: "Platte voll" })],
        },
        onRescue,
      ),
    );
    expect(screen.queryByRole("button", { name: "Job 2 mit Lücken retten" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Job 1 mit Lücken retten" }));
    expect(onRescue).toHaveBeenCalledWith(1);
  });

  it("zeigt den Rettungsmodus am Job", () => {
    render(
      QueueView,
      props({
        paused: false,
        jobs: [job(3, { status: "encoding", error: null, rescue: true })],
      }),
    );
    expect(screen.getByText("Rettungsmodus")).toBeTruthy();
  });
});
