import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import SettingsForm from "../../src/lib/components/SettingsForm.svelte";
import type { Settings } from "../../src/lib/types";

function settings(): Settings {
  return {
    tmdbApiKey: "",
    fanartApiKey: "",
    metadataLanguage: "de-DE",
    fallbackLanguage: "en-US",
    targetDir: "F:\\Archiv",
    ffmpegDir: "",
    naming: {
      seriesTemplate: "{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}",
      movieTemplate: "{titel} ({jahr})",
      seriesDir: "Serien",
      moviesDir: "Filme",
    },
    tracks: { audioLangs: ["ger"], subtitleLangs: ["ger"], dropCommentary: true },
    workDir: "",
    parallelEncodes: 1,
    flagRules: { minSecs: 120, duplicateToleranceSecs: 1, playAllTolerance: 0.02 },
    defaultProfile: null,
    notify: true,
    autoEject: true,
    blurayKeydbPath: "",
    blurayKeydbUrl: "https://example.test/keydb",
    blurayAutoUpdate: false,
    blurayAllowBdplusRisk: true,
    blurayLegalAck: false,
    blurayBackend: "auto",
  };
}

const noop = () => {};

function props(s: Settings) {
  return {
    settings: s,
    errors: [] as string[],
    keyCheck: null,
    onTestKeys: noop,
    onVerify: noop,
    verifyText: null,
  };
}

describe("SettingsForm – Blu-ray", () => {
  it("zeigt KEYDB-Pfad, URL und Auto-Update", () => {
    render(SettingsForm, props(settings()));
    expect(screen.getByLabelText("KEYDB-Pfad")).toBeTruthy();
    expect(screen.getByLabelText("KEYDB-Quelldatenbank")).toBeTruthy();
    expect(screen.getByLabelText("KEYDB beim Einlegen aktualisieren")).toBeTruthy();
  });

  it("schaltet das BD+-Risiko um", async () => {
    const p = props(settings());
    render(SettingsForm, p);
    const box = screen.getByLabelText("BD+ ohne VM/Tabellen zulassen") as HTMLInputElement;
    expect(box.checked).toBe(true);
    await fireEvent.click(box);
    expect(p.settings.blurayAllowBdplusRisk).toBe(false);
  });

  it("speichert Pfad und URL in den Einstellungen", async () => {
    const p = props(settings());
    render(SettingsForm, p);
    const path = screen.getByLabelText("KEYDB-Pfad") as HTMLInputElement;
    await fireEvent.input(path, { target: { value: "D:\\KEYDB.cfg" } });
    expect(p.settings.blurayKeydbPath).toBe("D:\\KEYDB.cfg");
    const url = screen.getByLabelText("KEYDB-Quelldatenbank") as HTMLInputElement;
    await fireEvent.input(url, { target: { value: "https://mirror.test/k" } });
    expect(p.settings.blurayKeydbUrl).toBe("https://mirror.test/k");
  });

  it("bietet einen KEYDB-Abruf nur über die Statuskarte an", () => {
    render(SettingsForm, props(settings()));
    expect(screen.queryByText("Aktualisieren")).toBeNull();
    expect(vi.isMockFunction(noop)).toBe(false);
  });

  it("erlaubt die Wahl des Entschlüsselungs-Backends", async () => {
    const p = props(settings());
    render(SettingsForm, p);
    const sel = screen.getByLabelText("Blu-ray-Entschlüsselung") as HTMLSelectElement;
    expect(sel.value).toBe("auto");
    await fireEvent.change(sel, { target: { value: "makemkv" } });
    expect(p.settings.blurayBackend).toBe("makemkv");
  });
});
