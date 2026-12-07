<script lang="ts">
  import { addProject, app, confirmRestartRemoteDaemon, daemonOutdated, displayLabel, isFlagged, focusPane, focusedSessionId, isFolded, newSession, machinesInOrder, projectsInOrder, setGroupsFolded, removeMachine, removeProject, renameProject, renameSession, reorderMachine, reorderProject, reorderSession, restartDaemon, sessionsInOrder, selectProject, upgradeMachine } from "../lib/state/app.svelte";
  import { sessionMenu } from "../lib/state/contextMenus";
  import { formatElapsed } from "../lib/state/elapsed";
  import { beginRename, endRename, openDialog, openMenu, ui } from "../lib/state/ui.svelte";
  import type { Machine } from "../lib/backend/Machine";
  import type { MenuEntry } from "../lib/menu/types";
  import { shellChoices } from "../lib/state/shells";
  import { contextMeter, contextTooltip } from "../lib/state/context";
  import { machineStatusText } from "../lib/state/machines";
  import { stateTooltip } from "../lib/state/toasts";
  import { stateToken } from "../lib/state/attention";
  import { foldedStates } from "../lib/state/folding";
  import type { SessionInfo } from "../lib/protocol/SessionInfo";
  import Badge from "./Badge.svelte";
  import Cog from "./Cog.svelte";
  import Flag from "./Flag.svelte";
  import WindowTools from "./WindowTools.svelte";
  import NeedsYouQueue from "./NeedsYouQueue.svelte";
  import PlusCircle from "./PlusCircle.svelte";
  import RenameField from "./RenameField.svelte";

  /**
   * Right-click on a machine header (spec 8.4): Reconnect, Collapse all
   * projects and Expand all projects, and Remove for remote machines.
   */
  function onMachineMenu(event: MouseEvent, machine: Machine): void {
    event.preventDefault();
    const entries: MenuEntry[] = [
      { kind: "action", label: machine.kind === "local" ? "Restart jojod" : "Reconnect", run: () => restartDaemon(machine.id) },
    ];
    if (machine.kind === "ssh" && app.statuses[machine.id]?.state === "version_mismatch") {
      entries.unshift({ kind: "action", label: "Upgrade jojod…", run: () => void upgradeMachine(machine.id) });
    }
    if (machine.kind === "ssh") {
      entries.push(
        {
          kind: "action",
          label: daemonOutdated(machine.id) ? `Update jojod to ${app.version}…` : "Restart jojod…",
          run: () => void confirmRestartRemoteDaemon(machine.id),
        },
        { kind: "action", label: "Add project…", run: () => openDialog({ kind: "add-project", machineId: machine.id }) },
      );
    }
    entries.push({ kind: "separator" }, ...foldAllEntries(machine));
    if (machine.kind === "ssh") {
      entries.push(
        { kind: "separator" },
        { kind: "action", label: "Remove remote location…", run: () => void removeMachine(machine.id, false) },
        { kind: "action", label: "Remove and uninstall from server…", run: () => void removeMachine(machine.id, true) },
      );
    }
    openMenu(event.clientX, event.clientY, entries);
  }

  /**
   * Collapse all projects folds every project of `machine` and leaves the
   * location itself as it is, so the project names stay listed when the
   * location is unfolded. Expand all projects unfolds the location and
   * every project, so all of its sessions are listed. Each entry is disabled,
   * with the reason as its tooltip, when it would change nothing. Both are
   * saved in layout.json's collapsed list, like the fold chevrons and
   * Alt+click on a project's chevron.
   */
  function foldAllEntries(machine: Machine): MenuEntry[] {
    const ids = projectsOf(machine.id).map((p) => p.id);
    const none = ids.length === 0 ? `${machine.label} has no projects` : undefined;
    return [
      {
        kind: "action",
        label: "Collapse all projects",
        disabledReason: none ?? (ids.every(isFolded) ? "Every project is already collapsed" : undefined),
        run: () => setGroupsFolded(ids, true),
      },
      {
        kind: "action",
        label: "Expand all projects",
        disabledReason: none ?? (!isFolded(machine.id) && !ids.some(isFolded) ? "Every project is already expanded" : undefined),
        run: () => setGroupsFolded([machine.id, ...ids], false),
      },
    ];
  }

  /** A machine's projects in sidebar order (dragged order, then by name); empty until its first Projects reply. */
  const projectsOf = (machineId: string) => projectsInOrder(machineId);

  /** Right-click on a project's name: new sessions and Remove project. */
  function onProjectMenu(event: MouseEvent, projectId: string): void {
    event.preventDefault();
    openMenu(event.clientX, event.clientY, [
      { kind: "action", label: "New terminal", run: () => newSession(projectId, "shell") },
      { kind: "action", label: "New Claude session", run: () => newSession(projectId, "claude") },
      { kind: "separator" },
      { kind: "action", label: "Rename project", run: () => beginRename({ kind: "project", projectId }) },
      { kind: "action", label: "Remove project…", run: () => void removeProject(projectId) },
    ]);
  }

  /**
   * Drag a location's heading, a project's name or a session's row to
   * reorder it within its group, the same way tabs are dragged
   * (TabBar.svelte): more than DRAG_THRESHOLD pixels starts a drag, and the
   * drop position is the number of the group's rows whose vertical center is
   * above the pointer. Locations reorder among locations (a location's
   * projects and sessions move with it), projects among the projects of
   * their location, and sessions among the sessions of their project; a row
   * does not move to another group. The orders are saved in layout.json
   * (machine_order, project_order, session_order).
   */
  const DRAG_THRESHOLD = 5;
  type DragKind = "machine" | "project" | "session";
  /** A row being dragged: `group` is "" for locations, the location id for projects, the project id for sessions. */
  interface DragRow {
    kind: DragKind;
    group: string;
    id: string;
    machineId: string;
  }
  let press: (DragRow & { startY: number; pointerId: number; element: HTMLElement }) | null = null;
  let dragging = $state<(DragRow & { dropIndex: number }) | null>(null);

  function dropIndex(kind: DragKind, group: string, y: number): number {
    const rows = [...document.querySelectorAll<HTMLElement>(`[data-drag="${kind}"][data-drag-group="${CSS.escape(group)}"]`)];
    return rows.filter((el) => {
      const r = el.getBoundingClientRect();
      return r.top + r.height / 2 < y;
    }).length;
  }

  /** Where the dragged row will land relative to row `index` of a group of `count` rows: before it, or after it when it is the last. */
  function dropMark(kind: DragKind, group: string, index: number, count: number): "before" | "after" | null {
    if (!dragging || dragging.kind !== kind || dragging.group !== group) return null;
    if (dragging.dropIndex === index) return "before";
    if (index === count - 1 && dragging.dropIndex === count) return "after";
    return null;
  }

  function onRowPointerDown(event: PointerEvent, row: DragRow): void {
    // Buttons inside a row (fold chevron, +) and the rename field keep their own pointer handling.
    if (event.button !== 0 || (event.target as HTMLElement).closest(".add, .chev-button, .icon, input")) return;
    press = { ...row, startY: event.clientY, pointerId: event.pointerId, element: event.currentTarget as HTMLElement };
  }

  function onRowPointerMove(event: PointerEvent): void {
    if (!press || event.pointerId !== press.pointerId) return;
    if (!dragging) {
      if (Math.abs(event.clientY - press.startY) < DRAG_THRESHOLD) return;
      press.element.setPointerCapture(event.pointerId);
    }
    const { kind, group, id, machineId } = press;
    dragging = { kind, group, id, machineId, dropIndex: dropIndex(kind, group, event.clientY) };
  }

  function onRowPointerUp(event: PointerEvent): void {
    if (!press || event.pointerId !== press.pointerId) return;
    if (dragging) {
      const { kind, group, id, machineId, dropIndex: to } = dragging;
      if (kind === "machine") reorderMachine(id, to);
      else if (kind === "project") reorderProject(group, id, to);
      else reorderSession(machineId, group, id, to);
      // As in TabBar: swallow only the click that follows this drag.
      const swallow = (e: MouseEvent) => e.stopPropagation();
      window.addEventListener("click", swallow, { capture: true, once: true });
      setTimeout(() => window.removeEventListener("click", swallow, { capture: true }), 0);
    }
    press = null;
    dragging = null;
  }

  function onRowPointerCancel(): void {
    press = null;
    dragging = null;
  }
  /** Left folds and Right unfolds the location or project whose row has keyboard focus. */
  function onFoldKey(event: KeyboardEvent, ids: string[]): void {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
    event.preventDefault();
    setGroupsFolded(ids, event.key === "ArrowLeft");
  }

  const shells = $derived(shellChoices(app.shells, app.settings?.defaultShell));

  function isRenaming(sessionId: string): boolean {
    return ui.renaming?.kind === "session" && ui.renaming.where === "sidebar" && ui.renaming.sessionId === sessionId;
  }

  function onSessionMenu(event: MouseEvent, sessionId: string): void {
    event.preventDefault();
    openMenu(event.clientX, event.clientY, sessionMenu(sessionId));
  }

  /**
   * Right-click on a project's +: a terminal (the same as a click), a Claude
   * session, and on This PC the other detected shells. A remote project's
   * terminal is the server's login shell.
   */
  function onNewSessionMenu(event: MouseEvent, projectId: string, isLocal: boolean): void {
    event.preventDefault();
    const entries: MenuEntry[] = [
      { kind: "action", label: "New terminal", shortcut: "Ctrl+Shift+N", run: () => newSession(projectId, "shell") },
      { kind: "action", label: "New Claude session", shortcut: "Ctrl+Shift+T", run: () => newSession(projectId, "claude") },
    ];
    const others = isLocal ? shells.filter((shell) => !shell.isDefault) : [];
    if (others.length > 0) {
      entries.push({ kind: "separator" });
      for (const shell of others) {
        entries.push({ kind: "action", label: `New ${shell.label}`, run: () => newSession(projectId, "shell", { kind: "tab" }, shell.program) });
      }
    }
    openMenu(event.clientX, event.clientY, entries);
  }
</script>

<!-- The fold chevron: points down when unfolded, right when folded. -->
{#snippet chevron(folded: boolean)}
  <svg class="chev" class:closed={folded} viewBox="0 0 10 10" width="9" height="9" aria-hidden="true">
    <path d="M3.2 1.8 6.6 5 3.2 8.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
  </svg>
{/snippet}

<!-- A folded row's summary of its hidden sessions: one dot per session
     with a state color (folding.ts foldedStates); needs you pulses. -->
{#snippet pips(sessions: SessionInfo[])}
  {#each foldedStates(sessions) as state, i (i)}
    <span class="pip" class:needs={state === "needs_you"} style:--pip={`var(${stateToken(state)})`}></span>
  {/each}
{/snippet}

<aside class="side">
  <!-- The JOJO logo (Alexandria SemiBold in the brand gradient). Dragging the
       row moves the window; on macOS the traffic-light buttons sit at its
       left (trafficLightPosition in tauri.macos.conf.json). -->
  <div class="brand" data-tauri-drag-region><span class="logo" data-tauri-drag-region title={app.version ? `Jojo ${app.version}` : "Jojo"}>JOJO</span><WindowTools /></div>
  <!-- The logo above and the footer below stay in place; only this list scrolls. -->
  <div class="list">
  <NeedsYouQueue />
  {#each machinesInOrder() as machine, machineIndex (machine.id)}
  {@const status = app.statuses[machine.id]}
  {@const machineDrop = dropMark("machine", "", machineIndex, app.machines.length)}
  {@const statusText = machineStatusText(machine, status)}
  {@const machineFolded = isFolded(machine.id)}
  <div
    class="machine-group"
    class:offline={status?.state !== "connected"}
    class:folded={machineFolded}
    class:dragging={dragging?.kind === "machine" && dragging.id === machine.id}
    class:drop-before={machineDrop === "before"}
    class:drop-after={machineDrop === "after"}
  >
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="machine fold-row"
    title={status && "message" in status ? status.message : (statusText ?? machine.label)}
    data-drag="machine"
    data-drag-group=""
    oncontextmenu={(e) => onMachineMenu(e, machine)}
    onpointerdown={(e) => onRowPointerDown(e, { kind: "machine", group: "", id: machine.id, machineId: machine.id })}
    onpointermove={onRowPointerMove}
    onpointerup={onRowPointerUp}
    onpointercancel={onRowPointerCancel}
  >
    <button
      class="chev-button"
      aria-label={`${machineFolded ? "Unfold" : "Fold"} ${machine.label}`}
      aria-expanded={!machineFolded}
      title={machineFolded ? "Unfold" : "Fold"}
      onclick={() => setGroupsFolded([machine.id], !machineFolded)}
    >{@render chevron(machineFolded)}</button>
    <span class="dot" class:ok={status?.state === "connected"}></span>
    <button
      class="grow fold-label"
      aria-expanded={!machineFolded}
      onclick={() => setGroupsFolded([machine.id], !machineFolded)}
      onkeydown={(e) => onFoldKey(e, [machine.id])}
    >{machine.label}{#if statusText}<span class="state"> · {statusText}</span>{/if}</button>
    {#if machineFolded}
      {@const projects = projectsOf(machine.id)}
      {@const hidden = projects.flatMap((p) => sessionsInOrder(machine.id, p.id))}
      <!-- A folded row shows the flag when any session it hides is flagged. -->
      <span class="summary">{@render pips(hidden)}{#if hidden.some((x) => isFlagged(x.id))}<Flag size={10} />{/if}<span class="n">{projects.length} {projects.length === 1 ? "project" : "projects"}</span></span>
    {/if}
    {#if machine.kind === "local"}
      <button class="icon" title="Add project" aria-label="Add project" onclick={addProject}><PlusCircle /></button>
    {:else}
      <button class="icon" title="Add project" aria-label={`Add project on ${machine.label}`} onclick={() => openDialog({ kind: "add-project", machineId: machine.id })}><PlusCircle /></button>
    {/if}
  </div>
  <div class="kids" class:folded={machineFolded} inert={machineFolded}><div>
  {#each projectsOf(machine.id) as project, index (project.id)}
    {@const projectSessions = sessionsInOrder(machine.id, project.id)}
    {@const count = projectSessions.length}
    {@const projectFolded = isFolded(project.id)}
    {@const projectDrop = dropMark("project", machine.id, index, projectsOf(machine.id).length)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="project fold-row"
      class:folded={projectFolded}
      class:selected={app.selectedProjectId === project.id}
      class:dragging={dragging?.kind === "project" && dragging.id === project.id}
      class:drop-before={projectDrop === "before"}
      class:drop-after={projectDrop === "after"}
      data-drag="project"
      data-drag-group={machine.id}
      oncontextmenu={(e) => onProjectMenu(e, project.id)}
      onpointerdown={(e) => onRowPointerDown(e, { kind: "project", group: machine.id, id: project.id, machineId: machine.id })}
      onpointermove={onRowPointerMove}
      onpointerup={onRowPointerUp}
      onpointercancel={onRowPointerCancel}
    >
      <!-- Alt+click folds or unfolds every project of this location. -->
      <button
        class="chev-button"
        aria-label={`${projectFolded ? "Unfold" : "Fold"} ${project.name}`}
        aria-expanded={!projectFolded}
        title={`${projectFolded ? "Unfold" : "Fold"} (Alt+click: every project on ${machine.label})`}
        onclick={(e) => setGroupsFolded(e.altKey ? projectsOf(machine.id).map((p) => p.id) : [project.id], !projectFolded)}
      >{@render chevron(projectFolded)}</button>
      {#if ui.renaming?.kind === "project" && ui.renaming.projectId === project.id}
        <RenameField
          value={project.name}
          label="Project name"
          onCommit={(value) => {
            endRename();
            renameProject(project.id, value);
          }}
          onCancel={endRename}
        />
      {:else}
        <button
          class="name"
          title={project.path}
          aria-expanded={!projectFolded}
          onclick={() => selectProject(project.id)}
          ondblclick={() => beginRename({ kind: "project", projectId: project.id })}
          onkeydown={(e) => onFoldKey(e, [project.id])}
        >
          {project.name}{#if projectFolded}<span class="summary">{@render pips(projectSessions)}{#if projectSessions.some((x) => isFlagged(x.id))}<Flag size={10} />{/if}</span>{:else if count > 0}<small class="count">{count}</small>{/if}
        </button>
      {/if}
      <!-- A click opens a terminal in the project (type `claude` in it);
           right-click offers a Claude session and other shells. -->
      <button
        class="icon add"
        title="New terminal (right-click for more)"
        aria-label={`New terminal in ${project.name}`}
        onclick={() => newSession(project.id, "shell")}
        oncontextmenu={(e) => onNewSessionMenu(e, project.id, machine.kind === "local")}
      ><PlusCircle /></button>
    </div>
    <div class="kids" class:folded={projectFolded} inert={projectFolded}><div>
    {#each projectSessions as session, sessionIndex (session.id)}
      {@const sessionDrop = dropMark("session", project.id, sessionIndex, projectSessions.length)}
      {#if isRenaming(session.id)}
        <div class="session renaming">
          <Badge agentState={session.state} title={stateTooltip(session)} />
          <RenameField
            value={displayLabel(session)}
            label="Session name"
            onCommit={(value) => {
              endRename();
              renameSession(session.id, value);
            }}
            onCancel={endRename}
          />
        </div>
      {:else}
        <button
          class="session"
          class:active={focusedSessionId() === session.id}
          class:dragging={dragging?.kind === "session" && dragging.id === session.id}
          class:drop-before={sessionDrop === "before"}
          class:drop-after={sessionDrop === "after"}
          data-drag="session"
          data-drag-group={project.id}
          onpointerdown={(e) => onRowPointerDown(e, { kind: "session", group: project.id, id: session.id, machineId: machine.id })}
          onpointermove={onRowPointerMove}
          onpointerup={onRowPointerUp}
          onpointercancel={onRowPointerCancel}
          onclick={() => focusPane(session.id)}
          ondblclick={() => beginRename({ kind: "session", sessionId: session.id, where: "sidebar" })}
          oncontextmenu={(e) => onSessionMenu(e, session.id)}
        >
          <Badge agentState={session.state} title={stateTooltip(session)} />
          <span class="label">{displayLabel(session)}</span>
          {#if isFlagged(session.id)}<Flag />{/if}
          {#if session.context_tokens !== null}
            {@const meter = contextMeter(session.context_tokens, session.context_window)}
            {#if meter}
              <span class="ctx {meter.level}" title={contextTooltip(meter)} aria-label={contextTooltip(meter)}>
                <span class="fill" style:width={`${Math.max(4, meter.fraction * 100)}%`}></span>
              </span>
            {/if}
          {/if}
          <span class="time">{formatElapsed(app.now - session.state_changed_at)}</span>
        </button>
      {/if}
    {/each}
    </div></div>
  {/each}
  </div></div>
  </div>
  {/each}
  </div>
  <div class="footer">
    <button class="add-machine" onclick={() => openDialog({ kind: "add-machine" })}><PlusCircle /><span>Remote location</span></button>
    <button class="settings" title="Settings" aria-label="Settings" onclick={() => openDialog({ kind: "settings" })}><Cog size={22} /></button>
  </div>
</aside>

<style>
  /* Design pass 1.2: a floating frosted panel. */
  .side {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin: var(--jojo-side-margin);
    padding: 10px 8px;
    background: var(--jojo-glass-side);
    backdrop-filter: blur(var(--jojo-side-blur));
    border: var(--jojo-bw) solid var(--jojo-line);
    border-radius: var(--jojo-side-radius);
    box-shadow: var(--jojo-panel-shadow);
    overflow: hidden;
    min-height: 0;
  }
  /* The scrolling part of the sidebar, between the fixed logo row and the
     fixed footer. The negative margin and matching padding put the
     scrollbar in the sidebar's 8 px right padding instead of over the rows. */
  .list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-right: -8px;
    padding-right: 8px;
    overflow-y: auto;
  }
  /* The logo at the left and the sidebar, Snippets and Search buttons
     (WindowTools) at the right. */
  .brand {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 2px 2px 10px 6px;
  }
  /* macOS: the traffic-light buttons take the left of the logo row
     (trafficLightPosition in tauri.macos.conf.json), so the logo sits at
     the row's right end, raised 9 px to center on the buttons. It is
     moved with `top`, so the row keeps its height and the list below does
     not move. */
  :global(html[data-platform="mac"]) .brand {
    justify-content: flex-end;
    position: relative;
    top: -9px;
  }
  /* macOS: the buttons sit before the logo, right of the traffic lights. */
  :global(html[data-platform="mac"]) .brand :global(.tools) {
    order: -1;
  }
  .logo {
    display: inline-block;
    font-family: "Alexandria", var(--jojo-font-ui);
    font-size: 26px;
    font-weight: 600;
    line-height: 1;
    letter-spacing: 0.04em;
    background: var(--jojo-brand-gradient);
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
    user-select: none;
  }
  /* A machine's name heads its projects: 13 px semibold in the main text
     color, above the 12.5 px project names, so each machine's block reads
     as one group. */
  .machine {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 8px 4px 14px;
    font-size: 13px;
    font-weight: 600;
    color: var(--jojo-fg);
  }
  /* A line and space between one machine's block and the next. */
  .machine-group + .machine-group {
    margin-top: 8px;
    padding-top: 4px;
    border-top: var(--jojo-bw) solid var(--jojo-line);
  }
  /* Spec 8.3 rule 1: a machine that is not connected keeps its sessions
     and their last badges, dimmed. */
  .count {
    margin-left: 6px;
    color: var(--jojo-muted);
    font-size: 10.5px;
    font-weight: 400;
  }
  .footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: auto;
    padding: 8px;
    border-top: var(--jojo-bw) solid var(--jojo-line);
  }
  .add-machine,
  .settings {
    display: flex;
    align-items: center;
    color: var(--jojo-muted);
  }
  .add-machine {
    gap: 6px;
    padding: 4px 6px 4px 2px;
    font-weight: 500;
  }
  .settings {
    padding: 3px;
    border-radius: var(--jojo-radius-sm);
  }
  .settings:hover,
  .add-machine:hover {
    color: var(--jojo-fg);
  }
  .machine-group.offline {
    opacity: 0.55;
  }
  .state {
    font-size: 11.5px;
    font-weight: 400;
    color: var(--jojo-muted);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: var(--jojo-dot-radius);
    background: var(--jojo-needs-you);
  }
  .dot.ok {
    background: var(--jojo-done);
  }
  .grow {
    flex: 1;
  }
  /* Design pass 2.2: the filled + icons. */
  .icon {
    display: flex;
    align-items: center;
    padding: 2px;
    border-radius: 50%;
    color: var(--jojo-muted);
  }
  .icon:hover {
    color: var(--jojo-fg);
  }
  .icon:active {
    color: var(--jojo-accent);
  }
  .project {
    display: flex;
    align-items: center;
    /* Indented 6 px under the location's name, chevron included. */
    padding: 6px 8px 2px 20px;
  }
  .project .chev-button {
    left: 6px;
  }
  .machine-group.dragging,
  .project.dragging,
  .session.dragging {
    opacity: 0.55;
  }
  /* The drop position: an accent line above the location, project or
     session the dragged one will sit before, or below the last one of its
     group. */
  .machine-group.drop-before,
  .project.drop-before,
  .session.drop-before {
    box-shadow: inset 0 2px 0 var(--jojo-accent);
  }
  .machine-group.drop-after,
  .project.drop-after,
  .session.drop-after {
    box-shadow: inset 0 -2px 0 var(--jojo-accent);
  }
  .project .name {
    flex: 1;
    text-align: left;
    color: var(--jojo-fg2);
    font-weight: 500;
  }
  .project.selected .name {
    color: var(--jojo-fg);
  }
  .project .add {
    opacity: 0;
  }
  .project:hover .add,
  .project:focus-within .add {
    opacity: 1;
  }
  /* The context meter: how full the Claude conversation's context window
     is (lib/state/context.ts). Accent while there is room, amber from 70%,
     red from 85%. */
  .ctx {
    flex: none;
    width: 30px;
    height: 5px;
    border-radius: 3px;
    background: var(--jojo-line);
    overflow: hidden;
  }
  .ctx .fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--jojo-accent);
  }
  .ctx.warn .fill {
    background: var(--jojo-needs-you);
  }
  .ctx.full .fill {
    background: var(--jojo-error);
  }
  .session {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 8px;
    padding: 5px 8px 5px 26px;
    border-radius: var(--jojo-radius);
    color: var(--jojo-fg2);
    text-align: left;
  }
  .session.active {
    background: var(--jojo-sel-gradient);
    color: var(--jojo-fg);
  }
  .label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .time {
    color: var(--jojo-muted);
    font-size: 10.5px;
  }
  /* Folding (lib/state/folding.ts, layout.json's collapsed). A 9 px chevron
     button sits in the left padding of each location row (14 px) and
     project row (20 px, the button 6 px in), inside the row (the folding containers clip anything outside
     it). It is hidden until the row is hovered or focused, and stays
     faintly visible, pointing right, while the group is folded. */
  .fold-row {
    position: relative;
  }
  .chev {
    flex: none;
    color: var(--jojo-muted);
    opacity: 0;
    transform: rotate(90deg);
    transition:
      opacity 120ms,
      transform 140ms ease;
  }
  .chev-button {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    width: 9px;
    /* Both rows have 4 px more padding above their text than below (8/4
       and 6/2); 4 px here centers the chevron on the text. */
    padding-top: 4px;
    display: grid;
    place-items: center;
  }
  .fold-row:hover .chev,
  .fold-row:focus-within .chev {
    opacity: 0.75;
  }
  .chev.closed {
    opacity: 0.45;
    transform: none;
  }
  .fold-row:hover .chev.closed {
    opacity: 0.85;
  }
  .fold-label {
    min-width: 0;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  /* A group's rows fold with a 160 ms height transition (grid 1fr to 0fr). */
  .kids {
    display: grid;
    grid-template-rows: 1fr;
    transition: grid-template-rows 160ms ease;
  }
  .kids > div {
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .kids.folded {
    grid-template-rows: 0fr;
  }
  /* A folded row's summary: a 5 px dot per session with a state color, and
     on a location its project count. */
  .summary {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin-left: 6px;
    vertical-align: middle;
  }
  .pip {
    width: 5px;
    height: 5px;
    border-radius: var(--jojo-dot-radius);
    background: var(--pip);
  }
  .pip.needs {
    box-shadow: 0 0 6px var(--jojo-needs-you-glow);
    animation: pip-pulse 1.6s ease-in-out infinite;
  }
  @keyframes pip-pulse {
    50% {
      opacity: 0.45;
    }
  }
  .summary .n {
    margin-left: 3px;
    color: var(--jojo-muted);
    font-size: 10.5px;
    font-weight: 400;
  }
  @media (prefers-reduced-motion: reduce) {
    .kids,
    .chev {
      transition: none;
    }
    .pip.needs {
      animation: none;
    }
  }
</style>
