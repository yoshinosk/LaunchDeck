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
  windowGlass: string;
  sidebarGlass: string;
  windowBorder: string;
};

const presets: Record<string, ThemePreset> = {
  dark: {
    bg: "#1c1c1e",
    elevated: "#2c2c2e",
    surface: "rgba(255, 255, 255, 0.06)",
    surfaceHover: "rgba(255, 255, 255, 0.10)",
    border: "rgba(255, 255, 255, 0.08)",
    borderStrong: "rgba(255, 255, 255, 0.14)",
    text: "#f5f5f7",
    muted: "rgba(235, 235, 245, 0.62)",
    dim: "rgba(235, 235, 245, 0.34)",
    scrollbar: "rgba(255, 255, 255, 0.18)",
    titlebar: "rgba(255, 255, 255, 0.015)",
    windowGlass: "rgba(28, 28, 32, 0.40)",
    sidebarGlass: "rgba(255, 255, 255, 0.045)",
    windowBorder: "rgba(255, 255, 255, 0.14)",
  },
  midnight: {
    bg: "#171a21",
    elevated: "#252a35",
    surface: "rgba(255, 255, 255, 0.06)",
    surfaceHover: "rgba(255, 255, 255, 0.10)",
    border: "rgba(255, 255, 255, 0.09)",
    borderStrong: "rgba(255, 255, 255, 0.15)",
    text: "#f2f5fb",
    muted: "rgba(226, 232, 248, 0.62)",
    dim: "rgba(226, 232, 248, 0.34)",
    scrollbar: "rgba(255, 255, 255, 0.18)",
    titlebar: "rgba(255, 255, 255, 0.015)",
    windowGlass: "rgba(24, 27, 36, 0.40)",
    sidebarGlass: "rgba(255, 255, 255, 0.045)",
    windowBorder: "rgba(255, 255, 255, 0.14)",
  },
  light: {
    bg: "#f2f2f5",
    elevated: "#ffffff",
    surface: "rgba(0, 0, 0, 0.04)",
    surfaceHover: "rgba(0, 0, 0, 0.07)",
    border: "rgba(0, 0, 0, 0.09)",
    borderStrong: "rgba(0, 0, 0, 0.14)",
    text: "#1d1d1f",
    muted: "rgba(60, 60, 67, 0.64)",
    dim: "rgba(60, 60, 67, 0.38)",
    scrollbar: "rgba(0, 0, 0, 0.2)",
    titlebar: "rgba(255, 255, 255, 0.02)",
    windowGlass: "rgba(244, 244, 248, 0.50)",
    sidebarGlass: "rgba(255, 255, 255, 0.26)",
    windowBorder: "rgba(0, 0, 0, 0.12)",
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
  const accent = settings.accent || "#0a84ff";
  const accentRgb = hexToRgb(accent) ?? [10, 132, 255];
  const accentSoft = `rgba(${accentRgb[0]}, ${accentRgb[1]}, ${accentRgb[2]}, 0.16)`;
  const accentLine = `rgba(${accentRgb[0]}, ${accentRgb[1]}, ${accentRgb[2]}, 0.34)`;

  const vars: Record<string, string> = {
    "--bg": preset.bg,
    "--bg-elevated": preset.elevated,
    "--panel": preset.elevated,
    "--surface": preset.surface,
    "--surface-hover": preset.surfaceHover,
    "--border": preset.border,
    "--border-strong": preset.borderStrong,
    "--text": preset.text,
    "--text-muted": preset.muted,
    "--text-dim": preset.dim,
    "--scrollbar": preset.scrollbar,
    "--titlebar-bg": preset.titlebar,
    "--window-glass": preset.windowGlass,
    "--sidebar-glass": preset.sidebarGlass,
    "--window-border": preset.windowBorder,
    "--accent": accent,
    "--accent-strong": accent,
    "--accent-soft": accentSoft,
    "--accent-line": accentLine,
    "--radius-lg": settings.rounded ? "16px" : "8px",
    "--radius-md": settings.rounded ? "11px" : "6px",
    "--radius-sm": settings.rounded ? "8px" : "4px",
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