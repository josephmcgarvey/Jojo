<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { toPhysicalRect } from "../lib/window/snap";
  import { isLinux, isMac } from "../lib/platform";

  const win = getCurrentWindow();
  // Windows draws the icons with its Segoe Fluent Icons or Segoe MDL2 Assets
  // font, as native title bars do. Other systems have neither font, and the
  // code points rendered as empty boxes on Linux (GitHub issue #2), so the
  // icons there are inline SVG.
  const useGlyphs = !isMac && !isLinux;
  let maximize: HTMLButtonElement | undefined = $state();
  let hovered = $state(false);
  // A tiling window manager (Hyprland, Sway, i3...) ignores minimize and
  // maximize requests, so only Close is shown there.
  let tiling = $state(false);
  if (isLinux) {
    void invoke<boolean>("tiling_window_manager")
      .then((value) => (tiling = value))
      .catch(() => {});
  }

  onMount(() => {
    // The snap-layout input sink exists on Windows only.
    if (!useGlyphs || !maximize) return;
    const button = maximize;
    // The snap-layout input sink (app/src-tauri/src/snap.rs) sits over this
    // button and receives its mouse input. Its position is sent whenever it
    // can change, and its hover state comes back as an event.
    const report = () => {
      const rect = toPhysicalRect(button.getBoundingClientRect(), window.devicePixelRatio);
      void invoke("set_maximize_button_rect", { ...rect }).catch(() => {});
    };
    const observer = new ResizeObserver(report);
    observer.observe(button);
    window.addEventListener("resize", report);
    // Moving the window to a monitor with another scale factor changes
    // devicePixelRatio, and with it the button's physical rectangle, without
    // necessarily resizing the CSS viewport or the button.
    const unlistenScale = win.onScaleChanged(report);
    report();
    const unlisten = listen<boolean>("maximize-hover", (event) => {
      hovered = event.payload;
    });
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", report);
      void unlistenScale.then((stop) => stop());
      void unlisten.then((stop) => stop());
    };
  });
</script>

<div class="controls">
  {#if useGlyphs}
    <button class="glyph" aria-label="Minimize" onclick={() => win.minimize()}>&#xE921;</button>
    <!-- Mouse input goes to the input sink above this button; keyboard activation (Tab, then Enter) reaches the button. -->
    <button class="glyph" bind:this={maximize} class:hover={hovered} aria-label="Maximize" onclick={() => win.toggleMaximize()}>&#xE922;</button>
    <button class="glyph close" aria-label="Close" onclick={() => win.close()}>&#xE8BB;</button>
  {:else}
    {#if !tiling}
      <button aria-label="Minimize" onclick={() => win.minimize()}>
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" /></svg>
      </button>
      <button aria-label="Maximize" onclick={() => win.toggleMaximize()}>
        <svg viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="0.5" width="9" height="9" /></svg>
      </button>
    {/if}
    <button class="close" aria-label="Close" onclick={() => win.close()}>
      <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9" /></svg>
    </button>
  {/if}
</div>

<style>
  .controls {
    display: flex;
    align-self: stretch;
  }
  button {
    width: 46px;
    color: var(--jojo-fg2);
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .glyph {
    font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets";
    font-size: 10px;
  }
  svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
    shape-rendering: crispEdges;
  }
  .close svg {
    shape-rendering: geometricPrecision;
  }
  button:hover,
  button.hover {
    background: var(--jojo-sel);
  }
  .close:hover {
    background: var(--jojo-danger);
    color: var(--jojo-fg);
  }
</style>
