//! Request handling. Mutations are broadcast to every client as events;
//! only `Error` replies go to the requester alone (Plan 1, "Protocol
//! Additions").

use crate::command::{command_for, default_label};
use crate::paths::Endpoint;
use crate::session::{ClientId, Session, SpawnSpec};
use crate::store::{now_ms, Store};
use jojo_agent::HookEvent;
use jojo_grid::{MAX_COLS, MAX_ROWS, MIN_COLS, MIN_ROWS};
use jojo_proto::{
    AgentState, ControlMsg, Frame, ProjectId, ProjectInfo, SessionId, SessionInfo, SessionKind,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::{broadcast, Notify};

pub struct DaemonConfig {
    pub endpoint: Endpoint,
    pub state_dir: PathBuf,
    pub scrollback: usize,
}

pub type Reply = crate::client_queue::ClientTx;

/// The fields of `ControlMsg::CreateSession`, bundled so `create_session`
/// takes one argument for them instead of five (clippy's
/// `too_many_arguments`).
struct NewSession<'a> {
    id: SessionId,
    project_id: ProjectId,
    kind: SessionKind,
    cols: u16,
    rows: u16,
    shell: Option<&'a str>,
    resume: Option<&'a str>,
    replaces: Option<SessionId>,
}

pub struct Daemon {
    pub cfg: DaemonConfig,
    store: Mutex<Store>,
    sessions: Mutex<HashMap<SessionId, Arc<Session>>>,
    events: broadcast::Sender<ControlMsg>,
    next_client: AtomicU64,
    pub shutdown: Notify,
    /// Set by `kill_all` when the daemon shuts down. A session that exits
    /// after it is set was ended by the shutdown, not by its own program.
    stopping: AtomicBool,
}

impl Daemon {
    pub fn new(cfg: DaemonConfig) -> anyhow::Result<Arc<Daemon>> {
        let store = Store::load(&cfg.state_dir.join("state.json"))?;
        store.save()?;
        let (events, _) = broadcast::channel(1024);
        Ok(Arc::new(Daemon {
            cfg,
            store: Mutex::new(store),
            sessions: Mutex::new(HashMap::new()),
            events,
            next_client: AtomicU64::new(1),
            shutdown: Notify::new(),
            stopping: AtomicBool::new(false),
        }))
    }

    pub fn next_client_id(&self) -> ClientId {
        self.next_client.fetch_add(1, Ordering::Relaxed)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ControlMsg> {
        self.events.subscribe()
    }

    fn broadcast(&self, msg: ControlMsg) {
        let _ = self.events.send(msg);
    }

    fn error(reply: &Reply, request: &str, message: impl Into<String>) {
        Self::error_for(reply, request, None, message)
    }

    fn error_for(reply: &Reply, request: &str, session_id: Option<SessionId>, message: impl Into<String>) {
        let _ = reply.send(Frame::Control(ControlMsg::Error {
            request: request.to_string(),
            message: message.into(),
            session_id,
        }));
    }

    /// Every stored session with `attachable` computed from the live map.
    /// Lock order: store, then sessions.
    fn session_infos(&self) -> Vec<SessionInfo> {
        let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let live = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        store
            .data
            .sessions
            .iter()
            .cloned()
            .map(|mut s| {
                s.attachable = live.contains_key(&s.id);
                s
            })
            .collect()
    }

    fn save(&self, store: &Store) {
        // A failed write is retried on the next change; the in-memory state
        // stays authoritative while the daemon runs.
        if let Err(e) = store.save() {
            tracing::error!(error = %e, "failed to write state.json");
        }
    }

    fn session(&self, id: SessionId) -> Option<Arc<Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner).get(&id).cloned()
    }

    /// Handles one frame from `client`.
    pub fn handle(self: &Arc<Self>, client: ClientId, reply: &Reply, frame: Frame) {
        match frame {
            Frame::Input { session_id, bytes } => {
                if let Some(s) = self.session(session_id) {
                    s.write(bytes);
                }
            }
            Frame::Control(msg) => self.handle_control(client, reply, msg),
            Frame::Output { .. } | Frame::Snapshot { .. } => {
                Self::error(reply, "Frame", "clients do not send Output or Snapshot frames")
            }
        }
    }

    fn handle_control(self: &Arc<Self>, client: ClientId, reply: &Reply, msg: ControlMsg) {
        match msg {
            ControlMsg::ListProjects => {
                let projects = self.store.lock().unwrap_or_else(PoisonError::into_inner).data.projects.clone();
                let _ = reply.send(Frame::Control(ControlMsg::Projects { projects }));
            }
            ControlMsg::AddProject { path, name } => {
                let path = expand_home(&path);
                if !std::path::Path::new(&path).is_absolute() {
                    return Self::error(reply, "AddProject", format!("path must be absolute: {path}"));
                }
                if !std::path::Path::new(&path).is_dir() {
                    return Self::error(reply, "AddProject", format!("not a directory: {path}"));
                }
                let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
                if store.data.projects.iter().any(|p| p.path == path) {
                    return Self::error(reply, "AddProject", format!("project already added: {path}"));
                }
                let project = ProjectInfo { id: ProjectId::new(), path, name };
                store.data.projects.push(project.clone());
                self.save(&store);
                // Broadcast while still holding `store` (tokio's
                // broadcast::Sender::send does not block), so broadcast order
                // always matches the order of store changes.
                self.broadcast(ControlMsg::ProjectAdded { project });
                drop(store);
            }
            ControlMsg::RenameProject { id, name } => {
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return Self::error(reply, "RenameProject", "a project name cannot be empty");
                }
                let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(project) = store.data.projects.iter_mut().find(|p| p.id == id) else {
                    return Self::error(reply, "RenameProject", "unknown project");
                };
                project.name = name;
                let project = project.clone();
                self.save(&store);
                // Broadcast while holding `store`, as AddProject does.
                self.broadcast(ControlMsg::ProjectUpdated { project });
                drop(store);
            }
            ControlMsg::Search { request_id, query } => {
                let hits = self.search(&query);
                let _ = reply.send(Frame::Control(ControlMsg::SearchResults { request_id, hits }));
            }
            ControlMsg::RemoveProject { id } => {
                let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
                if !store.data.projects.iter().any(|p| p.id == id) {
                    return Self::error(reply, "RemoveProject", "unknown project");
                }
                let running = store
                    .data
                    .sessions
                    .iter()
                    .filter(|s| s.project_id == id && s.state != AgentState::Exited)
                    .count();
                if running > 0 {
                    return Self::error(reply, "RemoveProject", format!("project has {running} running sessions"));
                }
                let removed_sessions: Vec<SessionId> =
                    store.data.sessions.iter().filter(|s| s.project_id == id).map(|s| s.id).collect();
                store.data.projects.retain(|p| p.id != id);
                store.data.sessions.retain(|s| s.project_id != id);
                self.save(&store);
                // Lock order: store, then sessions. The removed session rows
                // have already exited (checked above), so dropping their
                // `Session` objects here only cleans up state the process
                // itself no longer needs. Both kinds of broadcast happen
                // below while `store` is still held, so their order always
                // matches the order of the store changes above.
                {
                    let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
                    for session_id in &removed_sessions {
                        sessions.remove(session_id);
                    }
                }
                for session_id in removed_sessions {
                    self.broadcast(ControlMsg::SessionRemoved { session_id });
                }
                self.broadcast(ControlMsg::ProjectRemoved { id });
                drop(store);
            }
            // `path` is echoed back unexpanded, so the asker can match the reply.
            ControlMsg::ListDir { path } => match list_dirs(&expand_home(&path)) {
                Ok(entries) => {
                    let _ = reply.send(Frame::Control(ControlMsg::DirEntries { path, entries }));
                }
                Err(e) => Self::error(reply, "ListDir", format!("{path}: {e}")),
            },
            ControlMsg::ListSessions => {
                let sessions = self.session_infos();
                let _ = reply.send(Frame::Control(ControlMsg::Sessions { sessions }));
            }
            ControlMsg::CreateSession { session_id, project_id, kind, cols, rows, shell, resume, replaces } => {
                if !size_in_range(cols, rows) {
                    return Self::error_for(reply, "CreateSession", Some(session_id), size_error_message(cols, rows));
                }
                self.create_session(
                    reply,
                    NewSession { id: session_id, project_id, kind, cols, rows, shell: shell.as_deref(), resume: resume.as_deref(), replaces },
                )
            }
            ControlMsg::Attach { session_id, cols, rows } => {
                if !size_in_range(cols, rows) {
                    return Self::error_for(reply, "Attach", Some(session_id), size_error_message(cols, rows));
                }
                match self.session(session_id) {
                    Some(s) => s.attach(client, reply.clone(), cols, rows),
                    None => Self::error_for(
                        reply,
                        "Attach",
                        Some(session_id),
                        "session has no screen (not running in this daemon)",
                    ),
                }
            }
            ControlMsg::Detach { session_id } => {
                if let Some(s) = self.session(session_id) {
                    s.detach(client);
                }
            }
            ControlMsg::Resize { session_id, cols, rows } => {
                if !size_in_range(cols, rows) {
                    return Self::error_for(reply, "Resize", Some(session_id), size_error_message(cols, rows));
                }
                if let Some(s) = self.session(session_id) {
                    s.resize(cols, rows);
                }
            }
            ControlMsg::Kill { session_id } => {
                if let Some(s) = self.session(session_id) {
                    s.kill();
                }
            }
            ControlMsg::CloseSession { session_id } => {
                // The unknown-id check and the removal happen under one
                // `store` lock acquisition (lock order: store, then
                // sessions), so two concurrent `CloseSession` calls for the
                // same id cannot both see it present and both broadcast
                // `SessionRemoved`: the second to acquire `store` finds the
                // row already gone and reports "unknown session" instead.
                let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
                let in_store = store.data.sessions.iter().any(|s| s.id == session_id);
                let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
                let in_live = sessions.contains_key(&session_id);
                if !in_store && !in_live {
                    drop(sessions);
                    drop(store);
                    return Self::error_for(reply, "CloseSession", Some(session_id), "unknown session");
                }
                // Take the session out of the live map instead of killing it
                // here: `kill()` can block briefly on the OS call that ends
                // the process, and must not run while either lock is held,
                // or it would stall every other request this daemon is
                // handling for that long. The explicit `kill()` below runs
                // only after both locks are released.
                let taken = sessions.remove(&session_id);
                drop(sessions);
                store.data.sessions.retain(|s| s.id != session_id);
                self.save(&store);
                self.broadcast(ControlMsg::SessionRemoved { session_id });
                drop(store);
                // Explicit, not just relying on `Drop`: makes the kill
                // unmistakable at the call site, rather than depending on a
                // reader noticing that letting `taken` go out of scope here
                // is what ends the process. `Session::drop` still runs too
                // when `s` is dropped at the end of this block; `kill()` is
                // safe to call more than once (see its own doc comment).
                if let Some(s) = taken {
                    s.kill();
                }
            }
            ControlMsg::RenameSession { session_id, label } => {
                let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(info) = store.session_mut(session_id) else {
                    return Self::error_for(reply, "RenameSession", Some(session_id), "unknown session");
                };
                info.label = label;
                info.renamed = true;
                let mut session = info.clone();
                session.attachable = self.sessions.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&session_id);
                self.save(&store);
                self.broadcast(ControlMsg::SessionUpdated { session });
                drop(store);
            }
            ControlMsg::HookEvent { session_id, payload } => self.on_hook_event(session_id, &payload),
            ControlMsg::MarkSeen { session_id } => {
                self.update_session(session_id, |info| {
                    if info.state != AgentState::Done {
                        return false;
                    }
                    info.state = AgentState::Idle;
                    true
                });
            }
            ControlMsg::Shutdown => self.shutdown.notify_one(),
            other => Self::error(reply, &variant_name(&other), "not a client request"),
        }
    }

    fn create_session(self: &Arc<Self>, reply: &Reply, req: NewSession<'_>) {
        let NewSession { id, project_id, kind, cols, rows, shell, resume, replaces } = req;
        // Resume applies to claude sessions with a plain session id only (the
        // id reaches a command line; see jojo_agent::is_valid_claude_session_id).
        let resume = resume.filter(|id| kind == SessionKind::Claude && jojo_agent::is_valid_claude_session_id(id));
        let (program, args) = command_for(kind, shell, resume);
        let now = now_ms();
        let info = SessionInfo {
            id,
            project_id,
            kind,
            command: program.clone(),
            args: args.clone(),
            label: default_label(kind, &program),
            created_at: now,
            state: if kind == SessionKind::Claude { AgentState::Starting } else { AgentState::Running },
            state_changed_at: now,
            exit_code: None,
            claude_session_id: resume.map(str::to_owned),
            state_detail: None,
            renamed: false,
            prompt_label: None,
            context_tokens: None,
            context_window: None,
            attachable: false,
        };
        // Hold the store lock across the duplicate-id check, the project
        // lookup, spawn, and the SessionCreated broadcast. The store and the
        // live `self.sessions` map are always updated together, so the store
        // check alone is sufficient to catch a duplicate id; the live-map
        // check (lock order: store, then sessions) is defense in depth,
        // guarding against the two ever diverging in the future.
        // `on_session_exit` also takes the store lock, so
        // even a program that exits immediately cannot have its
        // SessionExited broadcast before SessionCreated. The project lookup
        // happens inside this same acquisition (not a separate earlier
        // one), so a concurrent RemoveProject cannot remove the project
        // between the lookup and the session row being inserted.
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        // A session that takes another's place keeps that session's label,
        // including a name the user chose: the one named by `replaces` (a
        // restored or restarted session of any kind), else, spec 5.4, the
        // row whose Claude conversation a resumed session continues.
        let mut info = info;
        let previous = replaces
            .and_then(|old| store.data.sessions.iter().find(|s| s.id == old))
            .or_else(|| resume.and_then(|r| store.data.sessions.iter().find(|s| s.claude_session_id.as_deref() == Some(r))));
        if let Some(previous) = previous {
            info.label = previous.label.clone();
            info.renamed = previous.renamed;
            info.prompt_label = previous.prompt_label.clone();
        }
        if store.data.sessions.iter().any(|s| s.id == id)
            || self.sessions.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&id)
        {
            return Self::error_for(reply, "CreateSession", Some(id), "session id already in use");
        }
        let Some(project) = store.data.projects.iter().find(|p| p.id == project_id).cloned() else {
            return Self::error_for(reply, "CreateSession", Some(id), "unknown project");
        };
        store.data.sessions.push(info.clone());
        let spec = SpawnSpec {
            program: program.clone(),
            args,
            cwd: PathBuf::from(&project.path),
            env: vec![
                ("TERM".into(), "xterm-256color".into()),
                ("COLORTERM".into(), "truecolor".into()),
                ("JOJO_SESSION_ID".into(), id.to_string()),
            ],
            cols,
            rows,
            scrollback: self.cfg.scrollback,
        };
        let weak = Arc::downgrade(self);
        let on_exit = move |code: Option<i32>| {
            if let Some(daemon) = weak.upgrade() {
                daemon.on_session_exit(id, code);
            }
        };
        match Session::spawn(id, spec, on_exit) {
            Ok(session) => {
                tracing::info!(session = %id, kind = ?kind, "session created");
                self.sessions.lock().unwrap_or_else(PoisonError::into_inner).insert(id, session);
                self.save(&store);
                // Broadcast while still holding `store` (tokio's
                // broadcast::Sender::send does not block): `on_session_exit`
                // also takes the store lock, so if this release the lock
                // first, a program that exits during spawn could have its
                // SessionExited broadcast (from the waiter thread blocked on
                // that same lock in `on_session_exit`) race ahead of this
                // SessionCreated.
                self.broadcast(ControlMsg::SessionCreated { session: SessionInfo { attachable: true, ..info } });
                drop(store);
            }
            Err(e) => {
                tracing::warn!(session = %id, error = %e, "session failed to start");
                let exit_code = Some(-1);
                if let Some(stored) = store.session_mut(id) {
                    stored.state = AgentState::Exited;
                    stored.exit_code = exit_code;
                }
                self.save(&store);
                let failed = SessionInfo { state: AgentState::Exited, exit_code, attachable: false, ..info };
                // Broadcast both events before dropping `store`, for the same
                // reason as the Ok branch above.
                self.broadcast(ControlMsg::SessionCreated { session: failed });
                self.broadcast(ControlMsg::SessionExited { session_id: id, exit_code });
                drop(store);
                let path = std::env::var("PATH").unwrap_or_default();
                Self::error_for(reply, "CreateSession", Some(id), format!("{e:#}. PATH searched: {path}"));
            }
        }
    }

    fn on_session_exit(&self, id: SessionId, exit_code: Option<i32>) {
        // A session ended by the daemon's own shutdown (`kill_all`) is
        // recorded with no exit code, as a session that was running when the
        // daemon stopped is on the next load (Store::load). The app's Restore
        // sessions brings back exactly those sessions. The kill's own code
        // (1 for a killed process on Unix) would otherwise read as the
        // program having exited by itself. On Linux the PTY closes at once
        // when its process is killed, so this exit is often recorded before
        // `jojod shutdown` finishes; that is how Update jojod left remote
        // sessions unrestorable.
        let raw = exit_code;
        let exit_code = recorded_exit_code(exit_code, self.stopping.load(Ordering::SeqCst));
        tracing::info!(session = %id, exit_code = ?exit_code, raw_exit_code = ?raw, "session exited");
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(info) = store.session_mut(id) {
            info.state = AgentState::Exited;
            info.exit_code = exit_code;
            info.state_detail = None;
            info.state_changed_at = now_ms();
            self.save(&store);
            // Broadcast while still holding `store`, matching every other
            // handler in this file, so event order always matches store order.
            self.broadcast(ControlMsg::SessionExited { session_id: id, exit_code });
            drop(store);
        }
    }

    /// Applies `change` to a session row; when it returns true, stamps
    /// `state_changed_at` if the state changed, saves, and broadcasts
    /// `SessionUpdated` while holding the store lock (the order of events
    /// matches the order of changes, as in every other handler).
    fn update_session(&self, id: SessionId, change: impl FnOnce(&mut SessionInfo) -> bool) {
        let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(info) = store.session_mut(id) else { return };
        let before = info.state;
        if !change(info) {
            return;
        }
        if info.state != before {
            info.state_changed_at = now_ms();
        }
        let mut session = info.clone();
        session.attachable = self.sessions.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&id);
        self.save(&store);
        self.broadcast(ControlMsg::SessionUpdated { session });
        drop(store);
    }

    /// Spec 7.1-7.2: interprets one hook payload for a session. Unknown
    /// sessions and payloads that are not hook JSON are ignored; the relay
    /// has already disconnected and expects no reply.
    fn on_hook_event(&self, id: SessionId, payload: &str) {
        let Some(event) = HookEvent::parse(payload) else {
            tracing::debug!(session = %id, "ignored a hook payload without hook_event_name");
            return;
        };
        // Read before taking the store lock: file I/O must not hold it.
        let context = transcript_path(payload).and_then(|path| read_tail(&path)).and_then(|tail| jojo_agent::context::context_usage(&tail));
        self.update_session(id, |info| {
            let mut changed = false;
            if let Some(usage) = &context {
                if info.context_tokens != Some(usage.tokens) || info.context_window != Some(usage.window) {
                    info.context_tokens = Some(usage.tokens);
                    info.context_window = Some(usage.window);
                    changed = true;
                }
            }
            match &event {
                HookEvent::SessionStart { claude_session_id: Some(claude_id), .. }
                    if info.claude_session_id.as_ref() != Some(claude_id) && jojo_agent::is_valid_claude_session_id(claude_id) =>
                {
                    info.claude_session_id = Some(claude_id.clone());
                    changed = true;
                }
                // Only the first prompt is recorded; whether it is shown is the
                // app's setting.
                HookEvent::UserPromptSubmit { prompt: Some(prompt) } if info.prompt_label.is_none() => {
                    if let Some(label) = jojo_agent::label_from_prompt(prompt) {
                        info.prompt_label = Some(label);
                        changed = true;
                    }
                }
                _ => {}
            }
            if let Some(transition) = jojo_agent::apply(info.state, &event) {
                info.state = transition.state;
                info.state_detail = transition.detail;
                changed = true;
            }
            // Claude Code exited inside a shell session: the pane is a shell
            // again, which shows `running` (spec 7.2).
            if matches!(event, HookEvent::SessionEnd) && info.kind == SessionKind::Shell && info.state == AgentState::Idle {
                info.state = AgentState::Running;
                // No Claude Code conversation runs in this shell any more, so
                // restoring the session after a restart must not resume one:
                // a shell session's claude_session_id means "Claude Code was
                // running here".
                info.claude_session_id = None;
                info.context_tokens = None;
                info.context_window = None;
                changed = true;
            }
            changed
        });
    }

    /// Most lines `Search` returns per session, and in total, so a common
    /// word does not flood the reply.
    const SEARCH_PER_SESSION: usize = 20;
    const SEARCH_TOTAL: usize = 200;

    /// Searches every session this daemon holds a screen for, in creation
    /// order, newest lines first within each session. A query shorter than
    /// two characters after trimming finds nothing.
    fn search(&self, query: &str) -> Vec<jojo_proto::SearchHit> {
        if query.trim().chars().count() < 2 {
            return Vec::new();
        }
        let order: Vec<SessionId> = self.store.lock().unwrap_or_else(PoisonError::into_inner).data.sessions.iter().map(|s| s.id).collect();
        // Clone the handles so no daemon lock is held while grids are scanned.
        let sessions: Vec<Arc<Session>> = {
            let map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            order.iter().filter_map(|id| map.get(id).cloned()).collect()
        };
        let mut hits = Vec::new();
        for session in sessions {
            let room = Self::SEARCH_TOTAL - hits.len();
            for m in session.search(query, Self::SEARCH_PER_SESSION.min(room)) {
                hits.push(jojo_proto::SearchHit { session_id: session.id, text: m.text, lines_from_bottom: m.lines_from_bottom });
            }
            if hits.len() >= Self::SEARCH_TOTAL {
                break;
            }
        }
        hits
    }

    /// Spec 7.3 rule 3, run once a second by the server: a `working` session
    /// whose PTY has been silent for `jojo_agent::SILENCE_MS` becomes `idle`.
    pub fn tick(&self) {
        let now = now_ms();
        let silent: Vec<SessionId> = {
            let store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            let sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
            store
                .data
                .sessions
                .iter()
                .filter(|info| {
                    sessions.get(&info.id).is_some_and(|s| jojo_agent::silence(info.state, s.last_output_ms(), now).is_some())
                })
                .map(|info| info.id)
                .collect()
        };
        for id in silent {
            self.update_session(id, |info| {
                if info.state != AgentState::Working {
                    return false;
                }
                info.state = AgentState::Idle;
                info.state_detail = None;
                true
            });
        }
    }

    /// Removes `client` from every session's subscribers.
    pub fn client_gone(&self, client: ClientId) {
        for s in self.sessions.lock().unwrap_or_else(PoisonError::into_inner).values() {
            s.detach(client);
        }
    }

    /// Ends every session at shutdown. Their exits are recorded with no exit
    /// code (see `on_session_exit`), so the app restores them.
    pub fn kill_all(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        for s in self.sessions.lock().unwrap_or_else(PoisonError::into_inner).values() {
            s.kill();
        }
    }
}

/// The exit code Windows gives the processes it terminates when the user
/// signs out, restarts or shuts down: 0x40010004, `DBG_TERMINATE_PROCESS`.
/// Neither a program exiting by itself nor Task Manager's End task produces
/// it (End task exits with 1).
#[cfg(windows)]
const WINDOWS_SHUTDOWN_EXIT_CODE: i32 = 0x4001_0004;

/// The exit code stored for a session whose program exited with
/// `exit_code`. It is `None`, which the app's Restore sessions brings back,
/// when the program was ended by something that also ended or is ending the
/// daemon rather than by itself:
///
/// 1. `stopping`: the daemon's own shutdown (`kill_all`) ended it.
/// 2. On Windows, the code is `WINDOWS_SHUTDOWN_EXIT_CODE`: Windows ended it
///    while signing out, restarting or shutting down. Windows terminates the
///    shells before jojod, and without this rule every session was stored
///    with that code, so Restore sessions skipped them after a restart and
///    their panes read "it ran in a previous jojod".
pub(crate) fn recorded_exit_code(exit_code: Option<i32>, stopping: bool) -> Option<i32> {
    if stopping {
        return None;
    }
    #[cfg(windows)]
    if exit_code == Some(WINDOWS_SHUTDOWN_EXIT_CODE) {
        return None;
    }
    exit_code
}

/// True when `cols`/`rows` are within the session size the daemon accepts
/// for `CreateSession` and `Resize` (C2). The bounds (`MIN_COLS..=MAX_COLS`,
/// `MIN_ROWS..=MAX_ROWS`) are defined once in `jojo_grid` and reused here so
/// the daemon's rejection and `TermGrid`'s own clamp (defense in depth) never
/// drift apart. Outside this range, alacritty_terminal's grid resize/
/// allocation path used to panic while the session's `shared` lock was held:
/// 0x0 underflows a subtraction in the resize path, and 65535x65535 attempts
/// to allocate roughly 100 GB and aborts the process. That panic poisoned
/// `shared`, and through `client_gone` and the daemon-wide `sessions`/`store`
/// locks (see the `Mutex::lock` calls below, fixed for I4), cascaded into
/// every later request handled by this daemon.
fn size_in_range(cols: u16, rows: u16) -> bool {
    (MIN_COLS..=MAX_COLS).contains(&cols) && (MIN_ROWS..=MAX_ROWS).contains(&rows)
}

fn size_error_message(cols: u16, rows: u16) -> String {
    format!("size out of range: {cols}x{rows} (cols {MIN_COLS}-{MAX_COLS}, rows {MIN_ROWS}-{MAX_ROWS})")
}

fn list_dirs(path: &str) -> std::io::Result<Vec<String>> {
    let mut entries: Vec<String> = std::fs::read_dir(path)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort_by_key(|s| s.to_lowercase());
    Ok(entries)
}

/// The JSON `type` tag of a message, for example `"Projects"`.
fn variant_name(msg: &ControlMsg) -> String {
    serde_json::to_value(msg)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
        .unwrap_or_else(|| "Unknown".to_string())
}

/// Expands a leading `~` (or `~/...`) to the user's home directory, so a
/// project on a remote machine can be added as `~/app`: the path is typed in
/// the app and sent as text, and no shell expands it on the way. Other paths
/// are returned unchanged.
fn expand_home(path: &str) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    if home.is_empty() {
        return path.to_owned();
    }
    match path.strip_prefix('~') {
        Some("") => home,
        Some(rest) if rest.starts_with(['/', '\\']) => format!("{home}{rest}"),
        _ => path.to_owned(),
    }
}

/// The `transcript_path` of a Claude Code hook payload: the conversation's
/// JSONL file on this machine.
fn transcript_path(payload: &str) -> Option<std::path::PathBuf> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    value["transcript_path"].as_str().filter(|p| !p.is_empty()).map(std::path::PathBuf::from)
}

/// The last `jojo_agent::context::TAIL_BYTES` of a file as text (invalid
/// UTF-8, such as a character cut at the start, is replaced). None when the
/// file cannot be read.
fn read_tail(path: &std::path::Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(jojo_agent::context::TAIL_BYTES))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod recorded_exit_code_tests {
    use super::recorded_exit_code;

    #[test]
    fn a_program_that_exits_by_itself_keeps_its_code() {
        assert_eq!(recorded_exit_code(Some(0), false), Some(0));
        assert_eq!(recorded_exit_code(Some(1), false), Some(1));
        assert_eq!(recorded_exit_code(None, false), None);
    }

    #[test]
    fn an_exit_during_the_daemons_shutdown_has_no_code() {
        assert_eq!(recorded_exit_code(Some(1), true), None);
        assert_eq!(recorded_exit_code(Some(0), true), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_program_windows_ended_at_restart_has_no_code() {
        // The code every session on a Windows PC was stored with after a
        // restart on 2026-12-02 (1073807364 as a signed 32-bit value).
        assert_eq!(recorded_exit_code(Some(1_073_807_364), false), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn the_windows_shutdown_code_is_an_ordinary_code_elsewhere() {
        assert_eq!(recorded_exit_code(Some(0x4001_0004), false), Some(0x4001_0004));
    }
}
