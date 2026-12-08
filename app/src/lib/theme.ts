// A theme is one JSON file: `tokens` become --jojo-* custom properties on
// :root, `terminal` is the xterm.js palette (spec section 9.9). `accent` is
// the base color the theme is drawn around (see palette.ts).
import type { ITheme } from "@xterm/xterm";
import amber from "../themes/amber.json";
import candyShop from "../themes/candy-shop.json";
import contrast from "../themes/contrast.json";
import daylight from "../themes/daylight.json";
import deepSea from "../themes/deep-sea.json";
import graphite from "../themes/graphite.json";
import lavaLamp from "../themes/lava-lamp.json";
import parchment from "../themes/parchment.json";
import neonGlass from "../themes/neon-glass.json";
import phosphor from "../themes/phosphor.json";
import porcelain from "../themes/porcelain.json";
import prism from "../themes/prism.json";
import starfield from "../themes/starfield.json";
import sunsetStrip from "../themes/sunset-strip.json";
import { uiFontStack } from "./fonts";
import { parseHex, recolorTheme } from "./palette";

export interface Theme {
  name: string;
  mode: "dark" | "light";
  accent: string;
  tokens: Record<string, string>;
  terminal: ITheme;
  /**
   * Animated effects the theme switches on, written to the root element's
   * data-effects attribute for app.css. "rainbow" animates --jojo-hue, which
   * the theme's tokens use in hsl() colors. "aurora" draws the theme's
   * `aurora` token as slowly drifting bands of color behind the window.
   * "starfield" twinkles the theme's `stars` token (bright stars; the faint
   * fixed ones are part of its bg-glow) and sends a shooting star drawn
   * with its `shooting-star` token across the window every 23 s. "lava"
   * drifts the theme's `lava-a` and `lava-b` tokens (two layers of soft
   * blobs) up and down in opposite directions behind the window.
   */
  effects?: string[];
  /**
   * The opacity, from 0 to 1, of the terminal background, for a theme whose
   * effect is meant to show through the terminals (Starfield, Lava Lamp).
   * Absent means 1: the terminal is opaque. `terminal.background` stays a
   * hex color, so the contrast tests measure text against it.
   */
  terminalOpacity?: number;
}

/** The themes in Settings ▸ Theme, by the id stored in settings.json. */
export const THEMES: Record<string, Theme> = {
  "neon-glass": neonGlass as Theme,
  prism: prism as Theme,
  "sunset-strip": sunsetStrip as Theme,
  "deep-sea": deepSea as Theme,
  starfield: starfield as Theme,
  "lava-lamp": lavaLamp as Theme,
  daylight: daylight as Theme,
  "candy-shop": candyShop as Theme,
  graphite: graphite as Theme,
  phosphor: phosphor as Theme,
  amber: amber as Theme,
  porcelain: porcelain as Theme,
  parchment: parchment as Theme,
  contrast: contrast as Theme,
};

export const DEFAULT_THEME_ID = "neon-glass";

/** The theme for an id; an unknown id (a removed theme, a hand edit) gives Neon Glass. */
export function themeById(id: string | null | undefined): Theme {
  return THEMES[id ?? DEFAULT_THEME_ID] ?? THEMES[DEFAULT_THEME_ID];
}

/**
 * The xterm.js palette for a theme: `terminal` with its background drawn at
 * the theme's terminalOpacity. TerminalPane turns on xterm.js's
 * allowTransparency for a palette whose background is not opaque.
 */
export function terminalThemeOf(theme: Theme): ITheme {
  const opacity = theme.terminalOpacity;
  const rgb = theme.terminal.background ? parseHex(theme.terminal.background) : null;
  if (opacity === undefined || opacity >= 1 || !rgb) return theme.terminal;
  return { ...theme.terminal, background: `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, ${opacity})` };
}

/** True when a palette's background lets what is behind the terminal show through. */
export function isTranslucent(terminal: ITheme): boolean {
  return terminal.background?.startsWith("rgba(") ?? false;
}

/** The appearance settings a theme is built from. */
export interface Appearance {
  theme: string;
  accentColor: string;
  uiFontFamily: string;
}

/** The theme for the appearance settings: recolored around the base color, with the interface font. */
export function resolveTheme(appearance: Partial<Appearance> | null | undefined): Theme {
  const theme = recolorTheme(themeById(appearance?.theme), appearance?.accentColor);
  if (!appearance?.uiFontFamily) return theme;
  return { ...theme, tokens: { ...theme.tokens, "font-ui": uiFontStack(appearance.uiFontFamily) } };
}

interface StyleTarget {
  style: { setProperty(name: string, value: string): void };
  setAttribute(name: string, value: string): void;
}

/**
 * Writes the tokens as --jojo-* properties, sets color-scheme (which colors
 * scrollbars and native controls), and writes the theme's effects to
 * data-effects (empty for a theme without any).
 */
export function applyTheme(theme: Theme, root: StyleTarget = document.documentElement): void {
  for (const [name, value] of Object.entries(theme.tokens)) {
    root.style.setProperty(`--jojo-${name}`, value);
  }
  root.style.setProperty("color-scheme", theme.mode);
  root.setAttribute("data-effects", (theme.effects ?? []).join(" "));
}
