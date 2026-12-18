# Jojo roadmap

This file lists work that has been agreed on but deliberately postponed. Each
entry states what the feature is, what building it involves, and what it
depends on. Completed work is recorded in the git history and the plans under
`docs/superpowers/plans/`, not here.

## 1. Last line of output on session cards

**Status:** deferred from the agents-first layout (commit `a1cb61f`).

The approved mock-up showed each session card with its session's last line of
terminal output. The app holds a terminal screen only for panes in the open
tab, so the cards show the session's state detail (for example the permission
prompt) or its project name instead. Showing the last line for every session
needs jojod to send it, for example as a field on `SessionInfo` updated from
the session's grid, throttled so a busy session does not flood the
connection.

## 2. Terminal color replies that follow the theme

**Status:** known limitation (commit `c8ccca6`).

jojod answers programs' color queries (OSC 4, 10, 11 and 12), so replies
arrive in order and do not leak into the shell. It answers with the Neon Glass
colors because it does not know which theme or base color the window shows.
Under Daylight, a program that adapts to the background (`gh`, editors) is
told the background is dark. Fixing it needs the window to send its terminal
colors to the daemon, a new control message.

## 3. macOS version checks on a real Mac

**Status:** Mac installers ship with every release since 0.2.0; three
behaviors have not been confirmed on a real Mac.

The app and jojod run on macOS (commit `eb69807`), and
`.github/workflows/macos.yml` builds unsigned `.dmg` installers for Apple
Silicon and Intel. These behaviors are unconfirmed:

1. The position of the traffic-light buttons against the sidebar's JOJO
   logo (`trafficLightPosition` in `app/src-tauri/tauri.macos.conf.json`).
2. Starting the daemon through the login shell (`zsh -l -i`), which is how
   jojod finds Claude Code installed through Homebrew, nvm or an alias.
3. Notifications from an unsigned app.

## 4. Video demo with voiceover

**Status:** a 4:07 cut (`jojo-demo-full-v2.mp4`) is waiting for the user's
feedback; the short cut has not been made. It was recorded by a Playwright
script driving the real app over WebView2's debugging port, with a demo
profile and demo server, and narrated with an ElevenLabs voice from the free
plan, which must be regenerated on a paid plan before public use. Everything
lives in `Documents\Jojo Demo\`, outside the repository. The notes below
describe the two approaches considered before it was made.

Two ways to make it, which differ in how the screen is recorded:

1. **Record the real app, then add a voiceover.** Claude writes a script
   (scenes, the clicks in each, narration text and rough timings). The user
   records the screen while following it, with the Windows 11 Snipping Tool
   (video mode) or OBS, using real Claude sessions. The voiceover is either
   the user's own recording or generated from the script with ElevenLabs
   (needs an API key). Claude assembles the result with ffmpeg: trims, title
   and end cards, the voice track, music ducked under the voice, and
   captions. No new code. Recommended for a first video.
2. **Scripted recording with the `demo-video-kit` plugin** (installed,
   version 0.15.0). It drives the app with Playwright and records it with an
   animated cursor, click ripples, captions, zoom and voiceover timed to each
   step, and can re-record after changes with one command. It records web
   apps in a browser, so Jojo would need a browser "demo mode" of its
   interface with made-up sessions and scripted terminal output, because the
   real interface depends on the Rust backend and live terminals. On Windows
   its voices come from ElevenLabs or a recorded file (its built-in `say`
   voice is macOS only), and it needs the Playwright MCP server, which failed
   to connect on 2026-11-10.

Both need ffmpeg (`winget install Gyan.FFmpeg`).

**Open questions for the user:**

1. Which approach.
2. The user's own voice or an AI voice; for an AI voice, whether there is an
   ElevenLabs account.
3. The audience and length, for example a 60–90 second overview for a
   website or a 3–5 minute walkthrough for people trying Jojo.

## 5. Choosing an agent per session

**Status:** requested by the user on 2026-11-12; postponed. Compact
conversation was built for Claude Code only (the session menu and the
context meter's right-click menu type `/compact`).

A session is either `Claude` or `Shell` today (`SessionKind` in
`crates/jojo-proto/src/msg.rs`). Supporting other coding agents means a
session records which agent it runs, and each agent has a profile that
says:

1. **Launch command:** for example `claude`, `codex` or `gemini`, with the
   arguments for resuming a conversation where the agent has them.
2. **State reporting:** how the agent tells jojod it is working, waiting
   for the user or done. Claude Code reports through hooks registered in
   `~/.claude/settings.json` (`jojod install-hooks`). Each other agent's
   mechanism, if it has one, has to be checked agent by agent; an agent
   without one shows only Running and Exited, as a shell does.
3. **Context source:** where the context meter's token count and window
   size come from. For Claude Code, jojod reads the transcript named by the
   hooks (`crates/jojo-agent/src/context.rs`). An agent without a source
   has no meter.
4. **Compact command:** the text Compact conversation types, if the agent
   has one. Claude Code and OpenAI Codex CLI use `/compact`; Google Gemini
   CLI uses `/compress` (both unverified against current versions). An
   agent without one has no Compact item.

The change replaces `SessionKind::Claude` with an agent id in the protocol
(a protocol version change, with old daemons answered as for other
version mismatches), adds the agent choice to the New session menu, and
moves Compact conversation's command and enabled states into the profile.

## 6. Natural-language search of session output

**Status:** postponed by the user, who chose plain-text search first
(built in the switcher's In output section).

Plain-text search finds lines containing the typed words in every
session's grid and scrollback (`jojo_grid::Grid::search`, at most 20 matches
per session and 200 in total). Natural-language search would answer
questions such as "which session was working on the migration?". It needs
the session text sent to a model, which raises what is sent and where: the
output can contain secrets and client data, so the design has to say which
model runs it, whether it runs locally, and how a session is excluded.

## 7. Shared snippets

**Status:** postponed when the snippets library was built (commit
`4c47cfb`). Placeholders, the other half of this entry, were built after
0.2.4.

Snippets would be kept in a project's repository, for example
`.jojo/snippets.json`, listed for terminals in that project and shared with
other developers through git. The window would read the file over the
project's location (jojod's file access on a remote server), and edits
would be written back to it.

Today snippets live only in `snippets.json` in the app's settings folder,
one library per computer.

## 8. Showing why menu items are disabled

**Status:** raised by the user on 2026-11-14; postponed.

Pane, tab and session menu items that cannot apply are grayed out, and the
reason (for example "Only pane in this tab" or "The current tab belongs to
another project") appears only as a tooltip on hover
(`disabledReason` in `app/src/lib/menu/menus.ts`). Two options:

1. Show the reason as muted text on the item's row.
2. Hide items that can never apply in the current tab (Zoom, Swap with,
   Layout and Equalize sizes in a tab with one pane), and keep graying out
   items that can apply after a change, such as Open in split.

## 9. Smooth working spinners under Prism

**Status:** reported by the user on 2026-11-18 after the Prism performance
changes (commit `d9ce43e`); postponed.

Under Prism, the working spinners (the rotating badge in
`app/src/ui/Badge.svelte`) stutter slightly. The probable cause, not yet
measured, is the rainbow: `--jojo-hue` changes 8 times a second
(`steps(96)` over 12 s in `app/src/app.css`), and each change recalculates
the styles of the whole page, because the theme's tokens are set on the root
element and every element inherits them. The spinner's rotation stalls
during each recalculation. Possible fixes, to be measured in the WebView2
performance profiler first:

1. Give the working badge a fixed color in Prism (a token without
   `var(--jojo-hue)`), so its own style does not change with the hue.
2. Move the hue-dependent tokens off the root element onto only the
   elements that use them (the focus ring, the logo, the selected session,
   the background glow and the aurora), so a hue change recalculates those
   elements instead of the whole page.
3. Animate the rainbow's colors with `filter: hue-rotate()` on the few
   decorated layers instead of a changing custom property, which the
   compositor can apply without recalculating styles.

## 10. Jojo on iPhone and iPad through a web version served by jojod

**Status:** idea raised by the user on 2026-12-07; postponed.

iOS apps cannot start processes or open pseudo-terminals, so an iOS Jojo can
only be a client of jojod on other computers. Two routes were considered:

1. A native Tauri 2 iOS app. It needs an in-process SSH library (such as
   russh) in place of the `ssh` program (`ssh.rs:136`), Keychain storage
   for keys, every local-only module switched off with
   `#[cfg(not(target_os = "ios"))]`, a Mac with Xcode, an Apple Developer
   membership and App Store review.
2. A web version served by jojod (preferred, cheaper). jojod adds an HTTP
   listener (for example axum) that serves the built interface (`app/dist`,
   embedded in the binary) at `/` and carries protocol frames over a
   WebSocket at `/ws`, one frame per binary message. A WebSocket adapter
   yields the same `(AsyncRead, AsyncWrite)` pair as the pipe and socket,
   through the `Accept` trait in `crates/jojod/src/transport.rs:147`, so the
   browser is an ordinary protocol-3 client. The interface gets a `backend`
   module with Tauri and web versions: a WebSocket version of
   `app/src/lib/wire/bridge.ts`, HTTP endpoints on jojod for layout,
   settings and snippets, and the desktop-only calls hidden. A web app
   manifest lets it be added to the iPhone home screen, and Web Push (iOS
   16.4 and later) could notify when a session is waiting.

The web listener lets anyone who reaches it type into the user's shells,
so it is off by default and must have:

1. A listen address on the machine's Hyperlocal (WireGuard mesh) address,
   for example `100.100.0.7:7681`, never `0.0.0.0`. The user's network is
   Hyperlocal, not Tailscale.
2. HTTPS, because Safari disables service workers and Web Push on plain
   HTTP. The certificate could come from a Hyperlocal certificate
   authority, from a public domain pointing at the mesh address with a
   Let's Encrypt DNS-01 certificate, or from TLS at the Hyperlocal relay.
3. Its own sign-in (a long token or a passkey), because shared servers such
   as `dev-team-server-hyperlocal` have other people's devices on the same
   mesh.
4. A check that rejects WebSocket upgrades from other origins
   (cross-site WebSocket hijacking).

The user's iPad is already registered on Hyperlocal (confirmed
2026-12-07), so it can reach jojod's mesh address and is the first device
to test with. Open questions about Hyperlocal: whether it issues
certificates or DNS names, whether it has per-device or per-port
access rules, and whether its relay could carry the WebSocket in place of
an open port. A jojod listener shows only that machine's sessions; one page
for every location would need the app's backend run headless on an
always-on machine, which requires separating `bridge.rs` from Tauri.

On iOS the page still needs a one-pane phone layout, a row of Esc, Ctrl,
Tab and arrow keys above the keyboard, and reconnection after iOS suspends
it.

## 11. Connecting to other machines without SSH

**Status:** possible feature raised by the user on 2026-12-10; not agreed.

The app reaches another machine today by running
`ssh <host> ~/.local/bin/jojod attach --stdio` (`crates/jojod/src/attach.rs`),
which relays bytes between the SSH channel and jojod's local socket. jojod
listens only on a named pipe opened with `reject_remote_clients(true)` on
Windows and a Unix socket on macOS and Linux
(`crates/jojod/src/transport.rs`). SSH provides the encryption, the user's
authentication, starting jojod, and the installs and upgrades in
`app/src-tauri/src/install.rs`.

The idea is that the app connects directly to jojod on every machine on the
user's Hyperlocal mesh, with no SSH. This needs:

1. A TCP listener in jojod bound only to the machine's Hyperlocal address
   (for example `100.100.0.7`), never `0.0.0.0`. It could share the listener
   planned for the web version in entry 10.
2. Authentication in jojod. WireGuard proves a packet came from a mesh
   peer, not which user sent it, and shared servers such as
   `dev-team-server-hyperlocal` have other people's devices on the mesh.
3. Encryption between the app and jojod (Noise or mutual TLS), so the
   connection does not depend only on WireGuard.
4. jojod started at boot as a service (a systemd user unit, a launchd agent
   or a Windows startup task), because nothing would start it over SSH.
5. Installs and upgrades without SSH: jojod updating itself, or upgrades
   pushed over the authenticated connection.

Two ways to authenticate were considered:

1. **Account login.** The app and every jojod sign in to an identity
   provider (for example GitHub through the OAuth device flow), and jojod
   accepts a token belonging to the same account. Every machine then
   receives a reusable token that a compromised machine could replay
   against the others, and tokens signed by Jojo itself would need a server
   to run.
2. **Device keys paired once (preferred).** Each jojod and each copy of the
   app generates an Ed25519 key, and the user pairs them once by entering a
   short code the machine shows. Every connection then authenticates both
   sides by key. No server is needed and no shared secret leaves a device.
   An account login could later distribute paired keys between the user's
   devices.

Building it would let Windows machines be remotes without an OpenSSH
server, and remove the dependence on `~/.ssh/config`, ssh-agent and the
password prompt. The risk is that jojod would accept network connections
that run shells as the user, so a flaw in its authentication would grant a
remote shell; SSH's authentication has had decades of review that this code
would not.

## 12. Jojo Pro: teams and shared machines

**Status:** possible feature raised by the user on 2026-12-18; not agreed.

Jojo is free and open source under the MIT license (`LICENSE`). Jojo Pro
would be a paid subscription that adds teams. The free app would keep every
feature it has today; Pro would add only the team features below.

Accounts would be managed in a Filament admin panel added to
jojo.joemcgarvey.com, the Laravel site that already runs the Jojo website on
mcg/filament-cms. The panel would be multitenant: each subscribing team is a
tenant, and the subscriber who pays is that tenant's owner. Subscribers would
sign in to the panel to:

1. Manage the subscription (plan, seats, billing).
2. Invite teammates and remove them, and assign each one a role.
3. Register shared machines: a name, a host, and the teammates allowed to
   use it.

The app would sign in to the same account, download the team's shared
machines, and list them alongside the machines in the user's own
`machines.toml` (`app/src-tauri/src/config.rs`).

How a teammate connects to a shared machine is undecided. The app reaches a
machine today by running `ssh <host> ~/.local/bin/jojod attach --stdio` with
the user's own SSH key. Three options exist:

1. **Each teammate uses their own key.** The panel shares only the machine's
   name and host. Each teammate needs their own account on the server, or
   their public key in an existing account's `authorized_keys`. Nothing
   secret passes through jojo.joemcgarvey.com, and removing a teammate means
   removing their key on every server. The panel could collect each
   teammate's public key and show the `authorized_keys` lines to install,
   but would not install them.
2. **The team shares one key.** The panel stores a private key and hands it
   to every teammate's app. This is the simplest to set up, but the key
   leaves the panel on every device, cannot be revoked for one person, and
   a breach of jojo.joemcgarvey.com would expose every team's servers.
3. **No SSH, using entry 11.** jojod accepts direct connections over
   Hyperlocal, and the panel acts as the authority that tells each jojod
   which teammates' device keys to accept. Removing a teammate in the panel
   would revoke their access on every machine. This depends on entry 11
   being built first, and makes jojo.joemcgarvey.com part of every
   connection's authorization.

Questions to settle before building:

1. Which of the three connection options to use.
2. Whether teammates on the same machine see each other's sessions, and
   whether one teammate can attach to a session another started. jojod
   today runs as a single OS user, and every session it runs belongs to
   that user.
3. Which payment provider bills the subscription.
4. What the free app does when a Pro subscription lapses: hide the shared
   machines, or keep them read-only.
5. Whether the Pro code lives in the public repository or in a separate
   private one, given that the app is MIT licensed.
