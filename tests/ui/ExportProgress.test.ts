import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import ExportProgress from "../../src/lib/components/ExportProgress.svelte";
import { formatEta } from "../../src/lib/format";

describe("formatEta", () => {
  it("formatiert Restzeiten verständlich", () => {
    expect(formatEta(null)).toBe("Restzeit wird berechnet …");
    expect(formatEta(20)).toBe("Restzeit unter 1 min");
    expect(formatEta(130)).toBe("Restzeit ca. 2 min");
    expect(formatEta(4320)).toBe("Restzeit ca. 1 h 12 min");
  });
});

describe("ExportProgress", () => {
  const progress = {
    index: 1,
    count: 4,
    titleNumber: 2,
    percent: 62.4,
    etaSecs: 130,
    speed: 3.1,
    done: false,
  };

  it("zeigt Titel, Prozent und Restzeit", () => {
    render(ExportProgress, { progress, onCancel: () => {} });
    expect(screen.getByText("Titel 2 (2 von 4)")).toBeTruthy();
    expect(screen.getByText("62 %")).toBeTruthy();
    expect(screen.getByText(/Restzeit ca. 2 min/)).toBeTruthy();
    const bar = screen.getByRole("progressbar");
    expect(bar.getAttribute("aria-valuenow")).toBe("62");
  });

  it("Abbrechen ruft den Callback", async () => {
    const onCancel = vi.fn();
    render(ExportProgress, { progress, onCancel });
    await fireEvent.click(screen.getByRole("button", { name: "Abbrechen" }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});
