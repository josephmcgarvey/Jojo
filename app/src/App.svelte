<script lang="ts">
  import { onMount } from "svelte";
  import { startFileDrop } from "./lib/input/fileDrop.svelte";
  import { app, currentTab, focusedSessionId, saveSidebarWidth, setSidebarHidden, sidebarHidden, startApp } from "./lib/state/app.svelte";
  import { closeDialog, closeMenu, ui } from "./lib/state/ui.svelte";
  import { resolveShortcut } from "./lib/input/shortcuts";
  import { runAction } from "./lib/state/actions";
  import { dialog } from "./lib/state/dialog.svelte";
  import { terminalControls } from "./lib/terminal/registry";
  import { LOCAL_LABEL } from "./lib/platform";
  import { clampSidebarWidth, DEFAULT_SIDEBAR_WIDTH, dragHidesSidebar, MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH, SIDEBAR_KEY_STEP } from "./lib/layout/sidebar";
  import { applyTheme, resolveTheme, terminalThemeOf } from "./lib/theme";
  import Banner from "./ui/Banner.svelte";
  import ConfirmDialog from "./ui/ConfirmDialog.svelte";
  import ContextMenu from "./ui/ContextMenu.svelte";
  import AddMachineDialog from "./ui/AddMachineDialog.svelte";
  import AddProjectDialog from "./ui/AddProjectDialog.svelte";
  import SettingsDialog from "./ui/SettingsDialog.svelte";
  import SwitcherDialog from "./ui/SwitcherDialog.svelte";
  import SnippetsDialog from "./ui/SnippetsDialog.svelte";
  import SnippetEditDialog from "./ui/SnippetEditDialog.svelte";
  import SnippetFillDialog from "./ui/SnippetFillDialog.svelte";
  import ImportConfigDialog from "./ui/ImportConfigDialog.svelte";
  import { loadSnippets } from "./lib/state/snippets.svelte";
  import PaneGrid from "./ui/PaneGrid.svelte";
  import Sidebar from "./ui/Sidebar.svelte";
  import StateStrip from "./ui/StateStrip.svelte";
  import TabBar from "./ui/TabBar.svelte";

  // The theme follows the saved appearance settings, or the Settings
  // screen's unsaved choices while it is open (live preview).
  const theme = $derived(resolveTheme(app.themePreview ?? app.settings));
  $effect(() => applyTheme(theme));
  // Theme animations (Prism's rainbow and aurora) pause while the window is
  // not the foreground window (app.css, data-window-inactive).
  $effect(() => {
    document.documentElement.toggleAttribute("data-window-inactive", !app.windowFocused);
  });
  onMount(() => {
    window.addEventListener("keydown", onKeydown, true);
    const stopApp = startApp();
    const stopFileDrop = startFileDrop();
    loadSnippets();
    return () => {
      window.removeEventListener("keydown", onKeydown, true);
      stopApp();
      stopFileDrop();
    };
  });
  /**
   * Application shortcuts (spec 9.6), handled in the capture phase on window
   * so they run before xterm.js's keydown handler on its textarea. A matched
   * shortcut is stopped here, so xterm.js never sends it to the program;
   * every other key reaches the terminal unchanged. The dialog, menus and
   * rename fields handle their own keys.
   */
  function onKeydown(event: KeyboardEvent): void {
    if (dialog.confirm || ui.menu || ui.dialog || event.target instanceof HTMLInputElement) return;
    const action = resolveShortcut(event, {
      copyOnSelect: app.settings?.copyOnSelect ?? true,
      hasSelection: terminalControls(focusedSessionId())?.hasSelection() ?? false,
    });
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    runAction(action);
  }
  const tab = $derived(currentTab());

  /**
   * The sidebar's width: while its right edge is dragged, the dragged
   * width; otherwise the sidebarWidth setting. Dragging changes the width
   * live (the panes refit through their resize observers) and saves it on
   * release; a double-click returns to the default; Left and Right on the
   * focused edge move it by SIDEBAR_KEY_STEP.
   */
  let dragWidth = $state<number | null>(null);
  const sidebarWidth = $derived(dragWidth ?? clampSidebarWidth(app.settings?.sidebarWidth));
  let resizeStart: { x: number; width: number; pointerId: number } | null = null;

  function onResizeDown(event: PointerEvent): void {
    if (event.button !== 0) return;
    event.preventDefault();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    resizeStart = { x: event.clientX, width: sidebarWidth, pointerId: event.pointerId };
    dragWidth = sidebarWidth;
  }

  function onResizeMove(event: PointerEvent): void {
    if (!resizeStart || event.pointerId !== resizeStart.pointerId) return;
    dragWidth = clampSidebarWidth(resizeStart.width + event.clientX - resizeStart.x);
  }

  function onResizeUp(event: PointerEvent): void {
    if (!resizeStart || event.pointerId !== resizeStart.pointerId) return;
    const width = dragWidth ?? sidebarWidth;
    const released = resizeStart.width + event.clientX - resizeStart.x;
    resizeStart = null;
    // Released well left of the minimum width: the sidebar hides and keeps
    // its saved width for when it is shown again. A cancelled pointer
    // (pointercancel) has no meaningful position and never hides it.
    if (event.type === "pointerup" && dragHidesSidebar(released)) {
      dragWidth = null;
      void setSidebarHidden(true);
      return;
    }
    // The setting takes the new width before the dragged value is dropped, so the edge does not jump back.
    void saveSidebarWidth(width).finally(() => (dragWidth = null));
  }

  function onResizeKey(event: KeyboardEvent): void {
    const step = event.key === "ArrowLeft" ? -SIDEBAR_KEY_STEP : event.key === "ArrowRight" ? SIDEBAR_KEY_STEP : 0;
    if (step === 0) return;
    event.preventDefault();
    void saveSidebarWidth(clampSidebarWidth(sidebarWidth + step));
  }

  /** Closing a menu returns keyboard focus to the focused pane's terminal. */
  function closeMenuAndRefocus(): void {
    closeMenu();
    terminalControls(focusedSessionId())?.focus();
  }
</script>

<!-- With the sidebar hidden (sidebarHidden setting), neither the sidebar nor
     its edge is drawn and the main column takes the full width. -->
<div class="window" class:resizing={dragWidth !== null} class:bare={sidebarHidden()} style:--side-w={`${sidebarWidth}px`}>
  {#if !sidebarHidden()}
  <Sidebar />
  <!-- A focusable separator is a widget in ARIA (it has a value and takes
       Left and Right), which Svelte's check does not know. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="resizer"
    role="separator"
    aria-orientation="vertical"
    aria-label="Sidebar width"
    aria-valuenow={sidebarWidth}
    aria-valuemin={MIN_SIDEBAR_WIDTH}
    aria-valuemax={MAX_SIDEBAR_WIDTH}
    tabindex="0"
    title="Drag to resize the sidebar, or drag it to the left edge to hide it; double-click for the default width"
    onpointerdown={onResizeDown}
    onpointermove={onResizeMove}
    onpointerup={onResizeUp}
    onpointercancel={onResizeUp}
    ondblclick={() => void saveSidebarWidth(DEFAULT_SIDEBAR_WIDTH)}
    onkeydown={onResizeKey}
  ></div>
  {/if}
  <section class="main">
    <TabBar />
    <Banner />
    <div class="panes">
      {#if tab}
        <PaneGrid terminalTheme={terminalThemeOf(theme)} />
      {:else if app.selectedProjectId}
        <p class="empty">No session open. Use + next to the project to open a terminal.</p>
      {:else}
        <p class="empty">Add a project folder with + next to {LOCAL_LABEL}.</p>
      {/if}
    </div>
    <StateStrip />
  </section>
</div>
{#if ui.dialog?.kind === "add-machine"}
  <AddMachineDialog onclose={closeDialog} />
{:else if ui.dialog?.kind === "add-project"}
  <AddProjectDialog machineId={ui.dialog.machineId} onclose={closeDialog} />
{:else if ui.dialog?.kind === "settings"}
  <SettingsDialog onclose={closeDialog} />
{:else if ui.dialog?.kind === "switcher"}
  <SwitcherDialog onclose={closeDialog} />
{:else if ui.dialog?.kind === "snippets"}
  <SnippetsDialog onclose={closeDialog} />
{:else if ui.dialog?.kind === "snippet-edit"}
  <SnippetEditDialog snippetId={ui.dialog.snippetId} command={ui.dialog.command ?? ""} onclose={closeDialog} />
{:else if ui.dialog?.kind === "snippet-fill"}
  <SnippetFillDialog snippetId={ui.dialog.snippetId} run={ui.dialog.run} onclose={closeDialog} />
{:else if ui.dialog?.kind === "import-config"}
  <ImportConfigDialog path={ui.dialog.path} preview={ui.dialog.preview} onclose={closeDialog} />
{/if}
<!-- After the dialogs, so a confirmation asked from one (Settings ▸ Restart
     daemon) paints above it: both scrims share z-index 200. -->
<ConfirmDialog />
{#if ui.menu}
  {#key ui.menu}
    <ContextMenu entries={ui.menu.entries} x={ui.menu.x} y={ui.menu.y} onclose={closeMenuAndRefocus} />
  {/key}
{/if}

<style>
  .window {
    position: relative;
    display: grid;
    grid-template-columns: var(--side-w) 1fr;
    height: 100%;
    background: var(--jojo-bg-glow);
  }
  .window.bare {
    grid-template-columns: 1fr;
  }
  /* The aurora effect (app.css): one slowly drifting layer of the theme's
     aurora token behind the sidebar and panes. isolation keeps its
     negative z-index above the window's own background; overflow clips the
     20% the layer extends past the window so its drift never shows an
     edge. */
  :global(html[data-effects~="aurora"]) .window,
  :global(html[data-effects~="starfield"]) .window,
  :global(html[data-effects~="lava"]) .window {
    isolation: isolate;
    overflow: hidden;
  }
  :global(html[data-effects~="aurora"]) .window::before {
    content: "";
    position: absolute;
    inset: -20%;
    z-index: -1;
    pointer-events: none;
    background: var(--jojo-aurora);
    mask-image: var(--jojo-aurora-mask);
    animation: jojo-aurora 60s steps(60) infinite alternate;
  }
  /* The starfield effect (app.css): the theme's faint stars are fixed in its
     bg-glow; ::before holds the brighter `stars` layer, whose opacity
     changes once a second (steps(8) over 8 s), so the glass in front of
     it is redrawn at most once a second. The theme's sidebar, bar, panes
     and terminals (terminalOpacity) are translucent and barely blurred, so
     the stars show through all of them. ::after is one shooting star, a 160 px
     streak of the `shooting-star` token that is invisible except for
     0.9 s of every 23 s, when it crosses behind the sidebar from the upper
     middle of the window towards the lower left. */
  :global(html[data-effects~="starfield"]) .window::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    pointer-events: none;
    background: var(--jojo-stars);
    animation: jojo-twinkle 8s steps(8) infinite alternate;
  }
  :global(html[data-effects~="starfield"]) .window::after {
    content: "";
    position: absolute;
    top: 6%;
    left: 26%;
    width: 160px;
    height: 2px;
    z-index: -1;
    pointer-events: none;
    border-radius: 2px;
    background: var(--jojo-shooting-star);
    opacity: 0;
    animation: jojo-shooting-star 23s linear infinite;
  }
  /* The lava effect (app.css): two layers of soft blobs (`lava-a` on
     ::before, `lava-b` on ::after) that rise and sink in opposite
     directions over 28 s and 22 s, so the blobs pass through each other.
     They move in 4 steps per second, so the glass behind the sidebar and
     panes is redrawn 4 times a second instead of every frame. */
  :global(html[data-effects~="lava"]) .window::before,
  :global(html[data-effects~="lava"]) .window::after {
    content: "";
    position: absolute;
    inset: -15%;
    z-index: -1;
    pointer-events: none;
  }
  :global(html[data-effects~="lava"]) .window::before {
    background: var(--jojo-lava-a);
    animation: jojo-lava-rise 28s steps(112) infinite alternate;
  }
  :global(html[data-effects~="lava"]) .window::after {
    background: var(--jojo-lava-b);
    animation: jojo-lava-sink 22s steps(88) infinite alternate;
  }
  :global(html[data-window-inactive]) .window::before,
  :global(html[data-window-inactive]) .window::after {
    animation-play-state: paused;
  }
  @media (prefers-reduced-motion: reduce) {
    :global(html[data-effects~="aurora"]) .window::before,
    :global(html[data-effects~="starfield"]) .window::before,
    :global(html[data-effects~="lava"]) .window::before,
    :global(html[data-effects~="lava"]) .window::after {
      animation: none;
    }
    /* The shooting star is left out entirely; the stars stay, fixed. */
    :global(html[data-effects~="starfield"]) .window::after {
      display: none;
    }
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .panes {
    position: relative;
    flex: 1;
    min-height: 0;
  }
  .empty {
    margin: 40px auto;
    text-align: center;
    color: var(--jojo-muted);
  }
  /* The sidebar's right edge: an 8 px handle over the gap between the
     sidebar and the panes, with an accent line while hovered, focused or
     dragged. Positioned, not a grid column, so it takes no width. */
  .resizer {
    position: absolute;
    top: 0;
    bottom: 0;
    left: calc(var(--side-w) - 2px);
    z-index: 5;
    width: 8px;
    cursor: col-resize;
    outline: none;
  }
  .resizer::after {
    content: "";
    position: absolute;
    top: 12px;
    bottom: 12px;
    left: 3px;
    width: 2px;
    border-radius: 1px;
    background: transparent;
    transition: background 120ms;
  }
  .resizer:hover::after,
  .resizer:focus-visible::after,
  .resizing .resizer::after {
    background: var(--jojo-accent);
  }
  /* While dragging, the cursor stays a resize cursor and text is not selected. */
  .resizing {
    cursor: col-resize;
    user-select: none;
  }
</style>
