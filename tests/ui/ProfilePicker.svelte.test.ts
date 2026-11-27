import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import ProfilePicker from "../../src/lib/components/ProfilePicker.svelte";
import { DEFAULT_PROFILE, formatSize } from "../../src/lib/profiles";
import type { HwEncoder, OutputProfile } from "../../src/lib/types";

describe("formatSize", () => {
  it("zeigt MB und GB mit deutschem Komma", () => {
    expect(formatSize(850)).toBe("ca. 850 MB");
    expect(formatSize(1640)).toBe("ca. 1,6 GB");
    expect(formatSize(null)).toBe("–");
  });
});

describe("ProfilePicker", () => {
  it("zeigt die drei Formate, H.265 ist empfohlen und vorausgewählt", () => {
    const props = $state({
      profile: { ...DEFAULT_PROFILE } as OutputProfile | null,
      hardware: ["nvenc"] as HwEncoder[],
      sizeMb: 1640,
    });
    render(ProfilePicker, props);
    expect(screen.getByRole("radio", { name: /Verlustfrei · MKV/ })).toBeTruthy();
    const h265 = screen.getByRole("radio", { name: /H\.265 · MKV/ });
    expect(h265.getAttribute("aria-checked")).toBe("true");
    expect(screen.getByText("Empfohlen")).toBeTruthy();
    expect(screen.getByText(/NVIDIA \(NVENC\)/)).toBeTruthy();
    expect(screen.getByText("ca. 1,6 GB")).toBeTruthy();
  });

  it("Formatwahl und Qualitätsstufe ändern das Profil", async () => {
    const props = $state({
      profile: { ...DEFAULT_PROFILE } as OutputProfile | null,
      hardware: [] as HwEncoder[],
      sizeMb: null,
    });
    render(ProfilePicker, props);
    await fireEvent.click(screen.getByRole("button", { name: "Klein" }));
    expect(props.profile!.quality).toBe("small");
    await fireEvent.click(screen.getByRole("radio", { name: /H\.264 · MP4/ }));
    expect(props.profile!.codec).toBe("h264");
    expect(props.profile!.container).toBe("mp4");
    expect(screen.getByText(/MP4 kann keine DVD-Untertitel/)).toBeTruthy();
    expect(screen.getByText(/CPU/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("radio", { name: /Verlustfrei · MKV/ }));
    expect(props.profile).toBeNull();
    expect((screen.getByRole("button", { name: "Klein" }) as HTMLButtonElement).disabled).toBe(
      true,
    );
  });

  it("Untertitel einbrennen ist nur bei MP4 wählbar", async () => {
    const props = $state({
      profile: { ...DEFAULT_PROFILE, codec: "h264", container: "mp4" } as OutputProfile | null,
      hardware: [] as HwEncoder[],
      sizeMb: null,
    });
    render(ProfilePicker, props);
    await fireEvent.click(screen.getByLabelText(/Erzwungene Untertitel einbrennen/));
    expect(props.profile!.burnForced).toBe(true);
  });
});
