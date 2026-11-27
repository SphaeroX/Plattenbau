import { render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import FfmpegStatus from "../../src/lib/components/FfmpegStatus.svelte";

describe("FfmpegStatus", () => {
  it("zeigt Version und DVD-Unterstützung, wenn FFmpeg gefunden wurde", () => {
    render(FfmpegStatus, {
      status: {
        found: true,
        version: "9.1-full_build-www.gyan.dev",
        dvdVideo: true,
        hardwareEncoders: ["hevc_nvenc"],
        error: null,
      },
    });
    expect(screen.getByText("9.1-full_build-www.gyan.dev")).toBeTruthy();
    expect(screen.getByText("DVD-Lesen verfügbar: ja")).toBeTruthy();
    expect(screen.getByText(/hevc_nvenc/)).toBeTruthy();
  });

  it("meldet fehlende DVD-Unterstützung", () => {
    render(FfmpegStatus, {
      status: { found: true, version: "7.0", dvdVideo: false, hardwareEncoders: [], error: null },
    });
    expect(screen.getByText("DVD-Lesen verfügbar: nein")).toBeTruthy();
  });

  it("zeigt eine verständliche Meldung, wenn FFmpeg fehlt", () => {
    render(FfmpegStatus, {
      status: {
        found: false,
        version: null,
        dvdVideo: false,
        hardwareEncoders: [],
        error: "FFmpeg wurde nicht gefunden. Gesucht in: C:\\x",
      },
    });
    expect(screen.getByRole("alert").textContent).toContain("FFmpeg wurde nicht gefunden");
  });

  it("zeigt einen Ladezustand ohne Status", () => {
    render(FfmpegStatus, { status: null });
    expect(screen.getByText("FFmpeg wird geprüft …")).toBeTruthy();
  });
});
