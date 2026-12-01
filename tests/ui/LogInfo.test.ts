import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import LogInfo from "../../src/lib/components/LogInfo.svelte";

describe("LogInfo", () => {
  it("zeigt den Pfad der Protokolldatei und erklärt, wozu sie dient", () => {
    render(LogInfo, {
      path: "C:\\Users\\dan\\AppData\\Local\\de.plattenbau.app\\logs\\plattenbau.log",
      onOpen: () => {},
    });
    expect(
      screen.getByText("C:\\Users\\dan\\AppData\\Local\\de.plattenbau.app\\logs\\plattenbau.log"),
    ).toBeTruthy();
    expect(screen.getByText(/scheitert oder hängt/)).toBeTruthy();
  });

  it("öffnet den Ordner auf Knopfdruck", async () => {
    const onOpen = vi.fn();
    render(LogInfo, { path: "C:\\logs\\plattenbau.log", onOpen });
    await fireEvent.click(screen.getByRole("button", { name: "Protokollordner öffnen" }));
    expect(onOpen).toHaveBeenCalledOnce();
  });

  it("zeigt nichts, solange der Pfad unbekannt ist", () => {
    const { container } = render(LogInfo, { path: null, onOpen: () => {} });
    expect(container.querySelector("section")).toBeNull();
  });

  it("zeigt einen Fehler beim Öffnen an", () => {
    render(LogInfo, {
      path: "C:\\logs\\plattenbau.log",
      onOpen: () => {},
      error: "Explorer konnte nicht gestartet werden",
    });
    expect(screen.getByRole("alert").textContent).toContain("Explorer konnte nicht gestartet");
  });
});
