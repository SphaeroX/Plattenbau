import type { HwEncoder, OutputProfile, Quality } from "./types";

/** Recommended default: H.265 in MKV, high quality, automatic encoder. */
export const DEFAULT_PROFILE: OutputProfile = {
  codec: "h265",
  container: "mkv",
  quality: "high",
  encoder: "auto",
  deinterlace: "auto",
  burnForced: false,
};

export const QUALITIES: { value: Quality; label: string }[] = [
  { value: "high", label: "Hoch" },
  { value: "medium", label: "Mittel" },
  { value: "small", label: "Klein" },
];

const HW_LABEL: Record<HwEncoder, string> = {
  nvenc: "NVIDIA (NVENC)",
  qsv: "Intel (Quick Sync)",
  amf: "AMD (AMF)",
};

/** Mirrors `choose_encoder` for display. */
export function encoderLabel(p: OutputProfile, hardware: HwEncoder[]): string {
  const order: HwEncoder[] = ["nvenc", "qsv", "amf"];
  const hw =
    p.encoder === "auto"
      ? order.find((h) => hardware.includes(h))
      : p.encoder === "cpu"
        ? undefined
        : hardware.includes(p.encoder)
          ? p.encoder
          : undefined;
  return hw ? `Grafikkarte: ${HW_LABEL[hw]}` : "CPU (keine Hardware-Beschleunigung verfügbar)";
}

export function formatSize(mb: number | null): string {
  if (mb === null || !Number.isFinite(mb)) return "–";
  if (mb < 1000) return `ca. ${Math.round(mb)} MB`;
  return `ca. ${(mb / 1000).toFixed(1).replace(".", ",")} GB`;
}
