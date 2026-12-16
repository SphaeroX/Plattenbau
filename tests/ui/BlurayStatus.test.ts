import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import BlurayStatus from "../../src/lib/components/BlurayStatus.svelte";
import type { BlurayStatus as Status, UhdInfo } from "../../src/lib/types";

function status(patch: Partial<Status> = {}): Status {
  return {
    level: "full",
    libbluray: true,
    aacsDll: "C:\\App\\libaacs.dll",
    bdplusDll: "C:\\App\\libbdplus.dll",
    keydb: {
      path: "C:\\Users\\x\\AppData\\Roaming\\aacs\\KEYDB.cfg",
      exists: true,
      entries: 190816,
      withVuk: 120000,
      withUnitKeys: 300,
      ageDays: 3,
    },
    bdplusVm: true,
    bdplusTables: 0,
    bdplusVmState: "ready",
    bdplusTableState: "missing",
    hints: [],
    lastDisc: null,
    makemkv: null,
    makemkvVersion: null,
    makemkvLicense: "unknown",
    decrypters: [],
    ...patch,
  };
}

function uhd(patch: Partial<UhdInfo> = {}): UhdInfo {
  return {
    mkbVersion: 82,
    busEncryptionRisk: false,
    unitKeysKnown: false,
    busEncryptionEnabled: true,
    readDataKeyCached: false,
    busEncryptionCapable: true,
    libredrive: "unknown",
    hdr: null,
    ...patch,
  };
}

describe("BlurayStatus", () => {
  it("zeigt Stufe, KEYDB und BD+-Zustand im Klartext", () => {
    render(BlurayStatus, { status: status() });
    expect(screen.getByText("vollständig")).toBeTruthy();
    expect(screen.getByText(/190\.816 Einträge/)).toBeTruthy();
    expect(screen.getByText(/120\.000 mit VUK/)).toBeTruthy();
    expect(screen.getByText(/vor 3 Tagen/)).toBeTruthy();
    expect(screen.getByText(/BD\+-VM bereit/)).toBeTruthy();
  });

  it.each([
    ["none", "keine"],
    ["metadataOnly", "nur Metadaten"],
    ["aacs", "AACS"],
    ["aacsBdPlus", "AACS+BD+"],
  ] as const)("zeigt die Stufe %s als %s", (level, label) => {
    render(BlurayStatus, { status: status({ level }) });
    expect(screen.getByText(label)).toBeTruthy();
  });

  it("warnt bei fehlendem libbluray und fehlenden DLLs", () => {
    render(BlurayStatus, {
      status: status({
        level: "none",
        libbluray: false,
        aacsDll: null,
        bdplusDll: null,
        hints: [
          "FFmpeg enthält kein libbluray – bitte den Plattenbau-FFmpeg verwenden.",
          "libaacs.dll fehlt – Blu-rays bleiben im Metadatenmodus.",
        ],
      }),
    });
    const alerts = screen.getAllByRole("alert").map((a) => a.textContent);
    expect(alerts.join(" ")).toContain("libbluray");
    expect(alerts.join(" ")).toContain("libaacs.dll");
  });

  it("meldet eine fehlende oder VUK-lose KEYDB", () => {
    render(BlurayStatus, {
      status: status({
        level: "metadataOnly",
        keydb: { ...status().keydb, exists: false, entries: 0, withVuk: 0, ageDays: null },
        hints: ["Keine KEYDB gefunden – bitte Schlüsseldatenbank einrichten."],
      }),
    });
    expect(screen.getByText("Keine KEYDB gefunden")).toBeTruthy();
    expect(screen.getByRole("alert").textContent).toContain("KEYDB");
  });

  it("zeigt eine fremde KEYDB-Datei als solche", () => {
    render(BlurayStatus, {
      status: status({ keydb: { ...status().keydb, path: "D:\\FindVUK\\KEYDB.cfg" } }),
    });
    expect(screen.getByText("Fremde Datei")).toBeTruthy();
  });

  it("zeigt den letzten Disc-Fehler samt Disc-ID", () => {
    render(BlurayStatus, {
      status: status({
        lastDisc: {
          discId: "0123456789abcdef0123456789abcdef01234567",
          needsKey: true,
          reason: "Kein VUK für diese Disc.",
          discInf: false,
        },
      }),
    });
    expect(screen.getByText(/0123456789abcdef/)).toBeTruthy();
    expect(screen.getByText(/Kein VUK/)).toBeTruthy();
  });

  it("aktualisiert die KEYDB über den Knopf und meldet Fehler", async () => {
    const onUpdateKeydb = vi.fn().mockRejectedValue(new Error("HTTP 503"));
    render(BlurayStatus, { status: status(), onUpdateKeydb });
    await fireEvent.click(screen.getByText("Aktualisieren"));
    expect(onUpdateKeydb).toHaveBeenCalled();
    expect((await screen.findByRole("alert")).textContent).toContain("HTTP 503");
  });

  it("öffnet die Einstellungen", async () => {
    const onOpenSettings = vi.fn();
    render(BlurayStatus, { status: status(), onOpenSettings });
    await fireEvent.click(screen.getByText("Einstellungen"));
    expect(onOpenSettings).toHaveBeenCalled();
  });

  it("zeigt einen Ladezustand ohne Status", () => {
    render(BlurayStatus, { status: null });
    expect(screen.getByText("Blu-ray-Status wird geprüft …")).toBeTruthy();
  });

  it("zeigt einen Fehler statt endlos zu laden", () => {
    render(BlurayStatus, { status: null, loadError: "FFmpeg wurde nicht gefunden." });
    expect(screen.queryByText("Blu-ray-Status wird geprüft …")).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("FFmpeg wurde nicht gefunden.");
  });

  it("kopiert die Diagnose standardmäßig anonymisiert", async () => {
    const onCopyDiagnostics = vi.fn().mockResolvedValue("Diagnose gespeichert.");
    render(BlurayStatus, { status: status(), onCopyDiagnostics });
    await fireEvent.click(screen.getByText("Diagnose kopieren"));
    expect(onCopyDiagnostics).toHaveBeenCalledWith(true);
    expect((await screen.findByRole("status")).textContent).toContain("gespeichert");
  });

  it("kopiert auf Wunsch ungekürzt", async () => {
    const onCopyDiagnostics = vi.fn().mockResolvedValue("ok");
    render(BlurayStatus, { status: status(), onCopyDiagnostics });
    await fireEvent.click(screen.getByLabelText("Anonymisieren"));
    await fireEvent.click(screen.getByText("Diagnose kopieren"));
    expect(onCopyDiagnostics).toHaveBeenCalledWith(false);
  });

  it("zeigt einen aktiven Hintergrund-Entschlüsseler und den Hinweis", () => {
    render(BlurayStatus, {
      status: status({
        decrypters: [{ kind: "xreveal", process: "Xreveal.exe" }],
        hints: ["Hintergrund-Entschlüsseler aktiv (Xreveal)."],
      }),
    });
    expect(screen.getByText("Xreveal")).toBeTruthy();
    expect(screen.getByText(/Hintergrund-Entschlüsseler aktiv/)).toBeTruthy();
  });

  it("zeigt Laufwerk, LibreDrive und Bus Encryption getrennt", () => {
    render(BlurayStatus, {
      status: status(),
      uhd: uhd({
        mkbVersion: 82,
        busEncryptionEnabled: true,
        readDataKeyCached: false,
        busEncryptionCapable: null,
        libredrive: "possibleNotEnabled",
      }),
    });
    expect(screen.getByText("Laufwerk")).toBeTruthy();
    expect(screen.getByText("MKB 82")).toBeTruthy();
    expect(screen.getAllByText("BEE ja").length).toBeGreaterThan(0);
    expect(screen.getByText("AACS2/BEE-fähig ja")).toBeTruthy();
    expect(screen.getByText("LibreDrive")).toBeTruthy();
    expect(screen.getByText("Possible, not yet enabled")).toBeTruthy();
    expect(screen.getByText("Bus Encryption")).toBeTruthy();
    expect(screen.getByText("RDK-Cache nein")).toBeTruthy();
    expect(screen.getByText("Laufwerk BEE-fähig unbekannt")).toBeTruthy();
    expect(screen.queryByText(/UHD-fähig/)).toBeNull();
  });

  it.each([
    ["enabled", "Enabled"],
    ["possibleNotEnabled", "Possible, not yet enabled"],
    ["possiblePatchedFirmware", "Possible (mit gepatchter Firmware)"],
    ["unavailable", "Nicht verfügbar"],
    ["unknown", "Unbekannt"],
  ] as const)("mappt den LibreDrive-Zustand %s auf %s", (libredrive, label) => {
    render(BlurayStatus, { status: status(), uhd: uhd({ libredrive }) });
    expect(screen.getByText(label)).toBeTruthy();
  });

  it("lässt unbekannte Achsenwerte als unbekannt stehen", () => {
    render(BlurayStatus, {
      status: status(),
      uhd: uhd({
        mkbVersion: null,
        busEncryptionEnabled: null,
        readDataKeyCached: undefined,
        busEncryptionCapable: null,
        libredrive: "unknown",
      }),
    });
    expect(screen.getByText("AACS-Version unbekannt")).toBeTruthy();
    expect(screen.getByText("MKB unbekannt")).toBeTruthy();
    expect(screen.getByText("AACS2/BEE-fähig unbekannt")).toBeTruthy();
    expect(screen.getAllByText("BEE unbekannt").length).toBeGreaterThan(0);
    expect(screen.getByText("RDK-Cache unbekannt")).toBeTruthy();
    expect(screen.getByText("Laufwerk BEE-fähig unbekannt")).toBeTruthy();
    expect(screen.getByText("Unbekannt")).toBeTruthy();
  });

  it("kennzeichnet eine disc.inf der letzten Disc", () => {
    render(BlurayStatus, {
      status: status({
        lastDisc: {
          discId: "0123456789abcdef",
          needsKey: true,
          reason: "Schlüssel fehlt.",
          discInf: true,
        },
      }),
    });
    expect(screen.getByText("disc.inf")).toBeTruthy();
  });
});
