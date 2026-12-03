import { fireEvent, render, screen, within } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import QueueView from "../../src/lib/components/QueueView.svelte";
import { displayOrder, isCollapsed } from "../../src/lib/queue";
import type { Job, Queue, Title } from "../../src/lib/types";

const title = { number: 1, durationSecs: 2700 } as unknown as Title;

function job(id: number, status: Job["status"]): Job {
  return {
    id,
    label: `Disc ${id}`,
    fromDrive: false,
    items: [{ title, range: null, output: `F:/A/Folge ${id}.mkv`, episode: null }],
    profile: null,
    metadata: null,
    status,
    readNext: 0,
    encodeNext: 0,
    staged: [null],
    itemPercent: 0,
    etaSecs: null,
    error: null,
    warnings: [],
    log: [],
  };
}

const noop = () => {};
const props = (queue: Queue, extra = {}) => ({
  queue,
  onPause: noop,
  onCancel: noop,
  onRemove: noop,
  onMove: noop,
  onRetry: noop,
  ...extra,
});

const headings = () => screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent);

describe("Warteschlange: Logik", () => {
  it("zeigt die neuesten zuerst, ohne die Liste zu verändern", () => {
    const jobs = [job(1, "done"), job(2, "encoding"), job(3, "waiting")];
    expect(displayOrder(jobs).map((j) => j.id)).toEqual([3, 2, 1]);
    expect(jobs.map((j) => j.id)).toEqual([1, 2, 3]);
  });

  it("klappt nur fertige Aufträge ein, solange sie nicht aufgeklappt sind", () => {
    expect(isCollapsed(job(1, "done"), new Set())).toBe(true);
    expect(isCollapsed(job(1, "done"), new Set([1]))).toBe(false);
    expect(isCollapsed(job(2, "failed"), new Set())).toBe(false);
    expect(isCollapsed(job(3, "encoding"), new Set())).toBe(false);
  });
});

describe("Warteschlange: Ansicht", () => {
  it("neueste oben", () => {
    render(QueueView, props({ paused: false, jobs: [job(1, "done"), job(2, "waiting")] }));
    expect(headings()).toEqual(["Disc 2", "Disc 1"]);
  });

  it("fertige sind eingeklappt und lassen sich aufklappen", async () => {
    render(QueueView, props({ paused: false, jobs: [job(1, "done"), job(2, "waiting")] }));
    expect(screen.queryByText("Folge 1.mkv")).toBeNull();
    expect(screen.getByText("Folge 2.mkv")).toBeTruthy();
    const toggle = screen.getByRole("button", { name: "Job 1 aufklappen" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    await fireEvent.click(toggle);
    expect(screen.getByText("Folge 1.mkv")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Job 1 einklappen" }));
    expect(screen.queryByText("Folge 1.mkv")).toBeNull();
  });

  it("Aufräumen erscheint nur mit fertigen Aufträgen und ruft den Befehl", async () => {
    const onRemoveFinished = vi.fn();
    const { unmount } = render(
      QueueView,
      props({ paused: false, jobs: [job(1, "waiting")] }, { onRemoveFinished }),
    );
    expect(screen.queryByRole("button", { name: /Aufräumen/ })).toBeNull();
    unmount();
    render(
      QueueView,
      props(
        { paused: false, jobs: [job(1, "done"), job(2, "done"), job(3, "failed")] },
        { onRemoveFinished },
      ),
    );
    await fireEvent.click(screen.getByRole("button", { name: "Aufräumen (2 fertig)" }));
    expect(onRemoveFinished).toHaveBeenCalledOnce();
  });

  it("Verschieben wirkt in der umgedrehten Ansicht richtig herum", async () => {
    const onMove = vi.fn();
    render(
      QueueView,
      props({ paused: false, jobs: [job(1, "waiting"), job(2, "waiting")] }, { onMove }),
    );
    // Display: Disc 2 on top. Its "up" is disabled, "down" moves it earlier in the list.
    const top = screen.getAllByRole("article")[0]!;
    expect(within(top).getByRole("heading").textContent).toBe("Disc 2");
    expect(
      (screen.getByRole("button", { name: "Job 2 nach oben" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    await fireEvent.click(screen.getByRole("button", { name: "Job 2 nach unten" }));
    expect(onMove).toHaveBeenLastCalledWith(2, -1);
    await fireEvent.click(screen.getByRole("button", { name: "Job 1 nach oben" }));
    expect(onMove).toHaveBeenLastCalledWith(1, 1);
    expect(
      (screen.getByRole("button", { name: "Job 1 nach unten" }) as HTMLButtonElement).disabled,
    ).toBe(true);
  });
});
