import type { AppSettings } from "@/api/types";

type ThemePreset = {
  bg: string;
  elevated: string;
  surface: string;
  surfaceHover: string;
  border: string;
  borderStrong: string;
  text: string;
  muted: string;
  dim: string;
  scrollbar: string;
  titlebar: string;
};

const presets: Record<string, ThemePreset> = {
  dark: {
    bg: "#080a0e",
    elevated: "#0d1117",
    surface: "rgba(255, 255, 255, 0.045)",
    surfaceHover: "rgba(255, 255, 255, 0.075)",
    border: "rgba(255, 255, 255, 0.08)",
    borderStrong: "rgba(255, 255, 255, 0.14)",
    text: "#e9eff7",
    muted: "#8b98aa",
    dim: "#5f6b7a",
    scrollbar: "rgba(255, 255, 255, 0.1)",
    titlebar: "rgba(9, 12, 17, 0.72)",
  },
  midnight: {
    bg: "#070b18",
    elevated: "#0b1224",
    surface: "rgba(148, 163, 255, 0.07)",
    surfaceHover: "rgba(148, 163, 255, 0.11)",
    border: "rgba(148, 163, 255, 0.12)",
    borderStrong: "rgba(148, 163, 255, 0.2)",
    text: "#edf1ff",
    muted: "#98a6c9",
    dim: "#6e7b9c",
    scrollbar: "rgba(148, 163, 255, 0.16)",
    titlebar: "rgba(7, 11, 24, 0.72)",
  },
  light: {
    bg: "#eef2f8",
    elevated: "#ffffff",
    surface: "rgba(15, 23, 42, 0.045)",
    surfaceHover: "rgba(15, 23, 42, 0.075)",
    border: "rgba(15, 23, 42, 0.1)",
    borderStrong: "rgba(15, 23, 42, 0.16)",
    text: "#111827",
    muted: "#475569",
    dim: "#7c8ba1",
    scrollbar: "rgba(15, 23, 42, 0.14)",
    titlebar: "rgba(255, 255, 255, 0.7)",
  },
};

function hexToRgb(hex: string): [number, number, number] | null {
  const value = hex.trim();
  const short = /^#?([a-f\d])([a-f\d])([a-f\d])$/i.exec(value);
  if (short) {
    return [
      parseInt(short[1] + short[1], 16),
      parseInt(short[2] + short[2], 16),
      parseInt(short[3] + short[3], 16),
    ];
  }
  const long = /^#?([a-f\d]{2})([a-f\d]{2})([a-f\d]{2})$/i.exec(value);
  if (!long) return null;
  return [
    parseInt(long[1], 16),
    parseInt(long[2], 16),
    parseInt(long[3], 16),
  ];
}

export function applyTheme(settings: Pick<
  AppSettings,
  "theme" | "accent" | "backgroundImage" | "backgroundOpacity" | "rounded" | "fontShadow"
>) {
  const root = document.documentElement;
  const preset = presets[settings.theme] ?? presets.dark;
  const accent = settings.accent || "#5eead4";
  const accentRgb = hexToRgb(accent) ?? [94, 234, 212];
  const accentSoft = `rgba(${accentRgb[0]}, ${accentRgb[1]}, ${accentRgb[2]}, 0.12)`;
  const accentLine = `rgba(${accentRgb[0]}, ${accentRgb[1]}, ${accentRgb[2]}, 0.24)`;

  const vars: Record<string, string> = {
    "--bg": preset.bg,
    "--bg-elevated": preset.elevated,
    "--surface": preset.surface,
    "--surface-hover": preset.surfaceHover,
    "--border": preset.border,
    "--border-strong": preset.borderStrong,
    "--text": preset.text,
    "--text-muted": preset.muted,
    "--text-dim": preset.dim,
    "--titlebar-bg": preset.titlebar,
    "--accent": accent,
    "--accent-strong": accent,
    "--accent-soft": accentSoft,
    "--accent-line": accentLine,
    "--radius-lg": settings.rounded ? "20px" : "8px",
    "--radius-md": settings.rounded ? "14px" : "6px",
    "--radius-sm": settings.rounded ? "10px" : "4px",
    "--app-bg-image": settings.backgroundImage
      ? `url("${settings.backgroundImage}")`
      : "none",
    "--app-bg-opacity": String(
      settings.backgroundImage ? settings.backgroundOpacity : 0,
    ),
    "--text-shadow": settings.fontShadow
      ? "0 1px 2px rgba(0, 0, 0, 0.55)"
      : "none",
  };

  for (const [key, value] of Object.entries(vars)) {
    root.style.setProperty(key, value);
  }
  root.dataset.theme = settings.theme;
  root.style.colorScheme = settings.theme === "light" ? "light" : "dark";
}
