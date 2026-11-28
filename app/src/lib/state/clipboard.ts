// Copy and paste for one pane, through the WebView2 clipboard API (main.rs
// enables clipboard access on the webview so readText and read are allowed).
import { invoke } from "@tauri-apps/api/core";
import { errorText } from "../errors";
import { dropFiles } from "../input/fileDrop.svelte";
import { terminalControls } from "../terminal/registry";
import { showNotice } from "./notices.svelte";

/**
 * Copies the pane's selection. xterm.js getSelection() joins wrapped lines
 * and trims trailing whitespace (spec 9.5 rule 1). Does nothing when
 * nothing is selected.
 */
export async function copyFromPane(sessionId: string): Promise<void> {
  const text = terminalControls(sessionId)?.getSelection() ?? "";
  if (text === "") return;
  try {
    await navigator.clipboard.writeText(text);
    showNotice(sessionId, "Copied");
  } catch (err) {
    showNotice(sessionId, `Copy failed: ${errorText(err)}`, "error");
  }
}

/**
 * The PNG bytes of an image on the clipboard, or null when there is none.
 * Chromium's clipboard API offers a copied image (a screenshot, an image
 * copied in a browser) as `image/png` whatever format the copying program
 * used.
 */
async function clipboardImage(): Promise<Uint8Array | null> {
  for (const item of await navigator.clipboard.read()) {
    if (item.types.includes("image/png")) return new Uint8Array(await (await item.getType("image/png")).arrayBuffer());
  }
  return null;
}

/**
 * Pastes the clipboard into the pane. Text is pasted as typed text (xterm.js
 * applies bracketed paste when the program enabled it). When the clipboard
 * holds an image and no text, the image is saved as a PNG file
 * (`save_pasted_image`, app/src-tauri/src/drops.rs) and handled like a file
 * dropped on the pane: its path is typed, after copying it to the server
 * for a remote session, and Claude Code attaches an image whose path is
 * typed at its prompt.
 */
export async function pasteIntoPane(sessionId: string): Promise<void> {
  const controls = terminalControls(sessionId);
  if (!controls) return;
  try {
    const text = await navigator.clipboard.readText();
    if (text !== "") {
      controls.paste(text);
      return;
    }
    const image = await clipboardImage();
    if (!image) return;
    const path = await invoke<string>("save_pasted_image", image);
    await dropFiles(sessionId, [path]);
  } catch (err) {
    showNotice(sessionId, `Paste failed: ${errorText(err)}`, "error");
  }
}
