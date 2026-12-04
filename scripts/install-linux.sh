#!/bin/bash
# Installs or upgrades Jojo on Linux from the latest GitHub release.
#
#   curl -fsSL https://raw.githubusercontent.com/josephmcgarvey/Jojo/master/scripts/install-linux.sh | bash
#
# The package format follows the distribution's package manager:
#   1. apt (Debian, Ubuntu, Mint, Pop!_OS): the .deb, installed with
#      `sudo apt-get install`, which also installs WebKitGTK when missing.
#   2. dnf (Fedora, RHEL) or zypper (openSUSE): the .rpm, likewise.
#   3. Anything else: the AppImage, saved as ~/.local/bin/jojo with a menu
#      entry in ~/.local/share/applications. No sudo is needed.
# Set JOJO_FORMAT=appimage to choose the AppImage on any distribution, and
# JOJO_VERSION (for example JOJO_VERSION=0.2.23) to install a specific
# release instead of the latest.
#
# Running sessions are not affected: they belong to the jojod daemon, which
# keeps running while the app is replaced.
set -euo pipefail

REPO="josephmcgarvey/Jojo"

if [ "$(uname -s)" != "Linux" ]; then
  echo "This installer is for Linux. Windows and macOS installers are at https://github.com/$REPO/releases" >&2
  exit 1
fi

# Tauri names the packages with each format's own architecture name.
case "$(uname -m)" in
  x86_64 | amd64) DEB_ARCH="amd64"; RPM_ARCH="x86_64"; APPIMAGE_ARCH="amd64" ;;
  aarch64 | arm64) DEB_ARCH="arm64"; RPM_ARCH="aarch64"; APPIMAGE_ARCH="aarch64" ;;
  *) echo "Unsupported processor: $(uname -m)" >&2; exit 1 ;;
esac

FORMAT="${JOJO_FORMAT:-}"
if [ -z "$FORMAT" ]; then
  if command -v apt-get >/dev/null 2>&1 && command -v dpkg >/dev/null 2>&1; then
    FORMAT="deb"
  elif command -v dnf >/dev/null 2>&1 || command -v zypper >/dev/null 2>&1; then
    FORMAT="rpm"
  else
    FORMAT="appimage"
  fi
fi
case "$FORMAT" in
  deb) PATTERN="_${DEB_ARCH}\.deb" ;;
  rpm) PATTERN="\.${RPM_ARCH}\.rpm" ;;
  appimage) PATTERN="_${APPIMAGE_ARCH}\.AppImage" ;;
  *) echo "JOJO_FORMAT must be deb, rpm or appimage (got $FORMAT)." >&2; exit 1 ;;
esac

if [ -n "${JOJO_VERSION:-}" ]; then
  API="https://api.github.com/repos/$REPO/releases/tags/v${JOJO_VERSION#v}"
else
  API="https://api.github.com/repos/$REPO/releases/latest"
fi

URL="$(curl -fsSL "$API" | grep -o "\"browser_download_url\": *\"[^\"]*${PATTERN}\"" | sed 's/.*"\(https[^"]*\)"$/\1/' | head -n 1)"
if [ -z "$URL" ]; then
  echo "No Jojo $FORMAT package for $(uname -m) found in the release ($API)." >&2
  exit 1
fi

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
FILE="$WORK/$(basename "$URL")"
echo "Downloading $(basename "$URL")"
curl -fL --progress-bar -o "$FILE" "$URL"

# The package managers run as root and read the file as another user on some
# systems (apt's _apt sandbox user), so the work folder must be readable.
chmod 755 "$WORK"
chmod 644 "$FILE"

case "$FORMAT" in
  deb)
    echo "Installing with apt-get (sudo asks for your password)"
    sudo apt-get install -y "$FILE"
    ;;
  rpm)
    echo "Installing the .rpm (sudo asks for your password)"
    if command -v dnf >/dev/null 2>&1; then
      sudo dnf install -y "$FILE"
    else
      sudo zypper --non-interactive install --allow-unsigned-rpm "$FILE"
    fi
    ;;
  appimage)
    BIN="$HOME/.local/bin"
    APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    mkdir -p "$BIN" "$APPS"
    # Replacing the file by rename leaves a running copy untouched.
    install -m 755 "$FILE" "$BIN/jojo.new"
    mv -f "$BIN/jojo.new" "$BIN/jojo"
    # The icons inside the AppImage exist only while it runs, so launchers
    # and bars cannot find them. --appimage-extract unpacks files without
    # FUSE; they are copied to the user's hicolor icon theme. Tauri names
    # the 256-pixel folder 256x256@2, which is not a hicolor size, so it is
    # installed as 256x256.
    ICONS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
    if (cd "$WORK" && "$BIN/jojo" --appimage-extract 'usr/share/icons/hicolor/*' >/dev/null 2>&1); then
      for DIR in "$WORK"/squashfs-root/usr/share/icons/hicolor/*/; do
        SIZE="$(basename "$DIR")"
        SIZE="${SIZE%@2}"
        if [ -f "$DIR/apps/jojo.png" ]; then
          mkdir -p "$ICONS/$SIZE/apps"
          install -m 644 "$DIR/apps/jojo.png" "$ICONS/$SIZE/apps/jojo.png"
        fi
      done
      if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -q -t -f "$ICONS" >/dev/null 2>&1 || true
      fi
    else
      echo "Could not extract the icons from the AppImage; Jojo has no icon in the applications menu." >&2
    fi
    # StartupWMClass matches the window's class (Wayland app_id), jojo, so
    # bars and window switchers show the entry's icon for the window.
    cat > "$APPS/jojo.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Jojo
Comment=Terminal for Claude Code sessions that survive closing the window
Exec=$BIN/jojo
Icon=jojo
StartupWMClass=jojo
Terminal=false
Categories=Development;TerminalEmulator;
DESKTOP
    if command -v update-desktop-database >/dev/null 2>&1; then
      update-desktop-database -q "$APPS" >/dev/null 2>&1 || true
    fi
    echo "Saved the AppImage as $BIN/jojo and added Jojo to the applications menu."
    if ! ldconfig -p 2>/dev/null | grep -q libfuse.so.2; then
      echo "AppImages need FUSE 2 (libfuse2 on Debian and Ubuntu, fuse-libs on Fedora). Without it, run: $BIN/jojo --appimage-extract-and-run" >&2
    fi
    ;;
esac

echo "Installed $(basename "$URL"). Start Jojo from the applications menu or run: jojo"
