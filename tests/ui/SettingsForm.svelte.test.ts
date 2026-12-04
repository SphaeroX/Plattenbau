import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import SettingsForm from "../../src/lib/components/SettingsForm.svelte";
import { DEFAULT_PROFILE } from "../../src/lib/profiles";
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
    tracks: { audioLangs: ["ger", "eng"], subtitleLangs: ["ger", "eng"], dropCommentary: true },
    workDir: "",
    parallelEncodes: 1,
    flagRules: { minSecs: 120, duplicateToleranceSecs: 1, playAllTolerance: 0.02 },
    defaultProfile: { ...DEFAULT_PROFILE },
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

function props(s: Settings, extra = {}) {
  const p = $state({
    settings: s,
    errors: [] as string[],
    keyCheck: null,
    onTestKeys: () => {},
    onVerify: () => {},
    verifyText: null,
    ...extra,
  });
  return p;
}

describe("SettingsForm", () => {
  it("zeigt die Namensvorschau und aktualisiert sie live", async () => {
    render(SettingsForm, props(settings()));
    expect(
      screen.getByText(
        "Serien\\Doctor Who (2005)\\Season 01\\Doctor Who (2005) - S01E01 - Rose.mkv",
      ),
    ).toBeTruthy();
    const input = screen.getByLabelText("Vorlage Serien") as HTMLInputElement;
    await fireEvent.input(input, { target: { value: "{serie} S{staffel:02}E{episode:02}" } });
    expect(
      screen.getByText("Serien\\Doctor Who (2005)\\Season 01\\Doctor Who S01E01.mkv"),
    ).toBeTruthy();
  });

  it("meldet ungültige Vorlagen sofort", async () => {
    render(SettingsForm, props(settings()));
    const input = screen.getByLabelText("Vorlage Serien") as HTMLInputElement;
    await fireEvent.input(input, { target: { value: "{serie} {quatsch}" } });
    expect(screen.getByText(/Unbekannter Platzhalter \{quatsch\}/)).toBeTruthy();
  });

  it("Sprachen als Liste, Standardformat und Komfort", async () => {
    const p = props(settings());
    render(SettingsForm, p);
    const audio = screen.getByLabelText("Tonsprachen") as HTMLInputElement;
    expect(audio.value).toBe("ger, eng");
    await fireEvent.input(audio, { target: { value: "eng, fre" } });
    expect(p.settings.tracks.audioLangs).toEqual(["eng", "fre"]);
    await fireEvent.change(screen.getByLabelText("Standardformat"), { target: { value: "remux" } });
    expect(p.settings.defaultProfile).toBeNull();
    await fireEvent.click(screen.getByLabelText(/Disc nach dem Einlesen auswerfen/));
    expect(p.settings.autoEject).toBe(false);
  });

  it("Testen-Knopf und Fehlerliste", async () => {
    const onTestKeys = vi.fn();
    render(
      SettingsForm,
      props(settings(), {
        onTestKeys,
        errors: ["Parallele Kodierungen müssen zwischen 1 und 4 liegen."],
        keyCheck: { tmdb: "Der API-Schlüssel für TMDB ist ungültig.", fanart: null },
      }),
    );
    await fireEvent.click(screen.getByRole("button", { name: "Schlüssel testen" }));
    expect(onTestKeys).toHaveBeenCalledOnce();
    expect(screen.getByText(/zwischen 1 und 4/)).toBeTruthy();
    expect(screen.getByText(/TMDB ist ungültig/)).toBeTruthy();
  });
});

describe("Jahr im Ordnernamen", () => {
  it("lässt sich abschalten", async () => {
    const s = settings();
    const p = props(s);
    render(SettingsForm, p);
    const box = screen.getByLabelText("Jahr im Serien- und Filmordner") as HTMLInputElement;
    expect(box.checked).toBe(true);
    await fireEvent.click(box);
    expect(p.settings.naming.folderYear).toBe(false);
  });
});

describe("Zusatzdateien je Episode", () => {
  it("sind ohne Eintrag eingeschaltet und lassen sich einzeln abschalten", async () => {
    const p = props(settings());
    render(SettingsForm, p);
    const nfo = screen.getByLabelText(/Infodatei \(\.nfo\) je Episode/) as HTMLInputElement;
    const thumb = screen.getByLabelText(/Vorschaubild \(\.jpg\) je Episode/) as HTMLInputElement;
    expect(nfo.checked).toBe(true);
    expect(thumb.checked).toBe(true);
    await fireEvent.click(thumb);
    expect(p.settings.sidecars).toEqual({ episodeNfo: true, episodeThumbs: false });
    await fireEvent.click(nfo);
    expect(p.settings.sidecars).toEqual({ episodeNfo: false, episodeThumbs: false });
  });
});
