import { beforeEach, describe, expect, it, vi } from "vitest";

const paste = vi.fn();
const invoke = vi.fn();
const dropFiles = vi.fn();
const showNotice = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("../input/fileDrop.svelte", () => ({ dropFiles: (...args: unknown[]) => dropFiles(...args) }));
vi.mock("./notices.svelte", () => ({ showNotice: (...args: unknown[]) => showNotice(...args) }));
vi.mock("../terminal/registry", () => ({ terminalControls: () => ({ paste }) }));

const { pasteIntoPane } = await import("./clipboard");

function clipboard(text: string, png: number[] | null) {
  const items = png ? [{ types: ["image/png"], getType: async () => new Blob([new Uint8Array(png)]) }] : [];
  vi.stubGlobal("navigator", { clipboard: { readText: async () => text, read: async () => items } });
}

describe("pasteIntoPane", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("pastes text when the clipboard has text, even with an image", async () => {
    clipboard("ls -la", [1, 2, 3]);
    await pasteIntoPane("s1");
    expect(paste).toHaveBeenCalledWith("ls -la");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("saves an image-only clipboard as a file and drops it on the pane", async () => {
    clipboard("", [137, 80, 78, 71]);
    invoke.mockResolvedValue("C:\\Users\\me\\AppData\\Roaming\\Jojo\\pastes\\paste-1.png");
    await pasteIntoPane("s1");
    expect(invoke).toHaveBeenCalledWith("save_pasted_image", new Uint8Array([137, 80, 78, 71]));
    expect(dropFiles).toHaveBeenCalledWith("s1", ["C:\\Users\\me\\AppData\\Roaming\\Jojo\\pastes\\paste-1.png"]);
    expect(paste).not.toHaveBeenCalled();
  });

  it("does nothing for an empty clipboard and reports a failed save", async () => {
    clipboard("", null);
    await pasteIntoPane("s1");
    expect(invoke).not.toHaveBeenCalled();
    clipboard("", [1]);
    invoke.mockRejectedValue("Cannot save the pasted image: disk full");
    await pasteIntoPane("s1");
    expect(showNotice).toHaveBeenCalledWith("s1", "Paste failed: Cannot save the pasted image: disk full", "error");
  });
});
