import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import Sidebar from "../../src/lib/components/Sidebar.svelte";
import { session } from "../../src/lib/session.svelte";
import type { Job, Queue, Title } from "../../src/lib/types";

let push: ((q: Queue) => void) | null = null;
vi.mock("../../src/lib/api", () => ({
  queueGet: vi.fn(() => Promise.resolve({ paused: false, jobs: [] })),
  onQueueChanged: vi.fn((cb: (q: Queue) => void) => {
    push = cb;
    return Promise.resolve(() => {});
  }),
}));

const title = { number: 1, durationSecs: 60 } as unknown as Title;
const running: Job = {
  id: 1,
  label: "Disc 1",
  fromDrive: false,
  items: [{ title, range: null, output: "a.mkv", episode: null }],
  profile: null,
  metadata: null,
  status: "encoding",
  readNext: 0,
  encodeNext: 0,
  staged: [null],
  itemPercent: 42,
  etaSecs: null,
  error: null,
  warnings: [],
  log: [],
};

beforeEach(() => {
  session.page = "settings";
  session.queue = { paused: false, jobs: [] };
});

describe("Sidebar: laufender Auftrag", () => {
  it("zeigt im Leerlauf keinen Block", async () => {
    render(Sidebar);
    await waitFor(() => expect(push).not.toBeNull());
    expect(screen.queryByRole("progressbar")).toBeNull();
  });

  it("zeigt Text und Balken, auch wenn das Update auf einer anderen Seite kommt", async () => {
    render(Sidebar);
    await waitFor(() => expect(push).not.toBeNull());
    push!({ paused: false, jobs: [running, { ...running, id: 2, status: "waiting" }] });
    const bar = await screen.findByRole("progressbar", { name: /Warteschlange/ });
    expect(bar.getAttribute("aria-valuenow")).toBe("42");
    expect(screen.getByText("Kodieren · Disc 1")).toBeTruthy();
    expect(screen.getByText(/42 %/)).toBeTruthy();
    expect(screen.getByText(/\+1 wartend/)).toBeTruthy();
  });

  it("Klick auf den Block wechselt zur Warteschlange", async () => {
    session.queue = { paused: false, jobs: [running] };
    render(Sidebar);
    await fireEvent.click(await screen.findByRole("button", { name: /Kodieren · Disc 1/ }));
    expect(session.page).toBe("queue");
  });
});
