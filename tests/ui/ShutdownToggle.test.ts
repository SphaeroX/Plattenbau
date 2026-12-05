import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import ShutdownToggle from "../../src/lib/components/ShutdownToggle.svelte";

describe("ShutdownToggle", () => {
  it("Kästchen meldet An und Aus", async () => {
    const onToggle = vi.fn();
    render(ShutdownToggle, { armed: false, pendingSecs: null, onToggle, onAbort: vi.fn() });
    const box = screen.getByRole("checkbox", { name: /Nach Abschluss herunterfahren/ });
    expect((box as HTMLInputElement).checked).toBe(false);
    await fireEvent.click(box);
    expect(onToggle).toHaveBeenCalledWith(true);
  });

  it("zeigt den gesetzten Haken", () => {
    render(ShutdownToggle, { armed: true, pendingSecs: null, onToggle: vi.fn(), onAbort: vi.fn() });
    const box = screen.getByRole("checkbox", { name: /Nach Abschluss herunterfahren/ });
    expect((box as HTMLInputElement).checked).toBe(true);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("geplantes Herunterfahren lässt sich abbrechen", async () => {
    const onAbort = vi.fn();
    render(ShutdownToggle, { armed: false, pendingSecs: 60, onToggle: vi.fn(), onAbort });
    expect(screen.getByRole("alert").textContent).toMatch(/fährt in 60 s herunter/);
    await fireEvent.click(screen.getByRole("button", { name: "Herunterfahren abbrechen" }));
    expect(onAbort).toHaveBeenCalled();
  });
});
