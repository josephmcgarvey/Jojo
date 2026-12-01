// The platform the app runs on, read once from the webview. WKWebView on
// macOS reports a navigator.platform of "MacIntel" on both Apple Silicon and
// Intel Macs; WebView2 on Windows reports "Win32"; WebKitGTK on Linux reports
// "Linux x86_64" or "Linux aarch64".

export const isMac = typeof navigator !== "undefined" && /^Mac/.test(navigator.platform);
export const isLinux = typeof navigator !== "undefined" && /^Linux/.test(navigator.platform);

/** True where paths use forward slashes and shells use single quotes (macOS and Linux). */
export const isPosix = isMac || isLinux;

/** The local machine's name, matching the backend's machines.toml default. */
export const LOCAL_LABEL = isMac ? "This Mac" : "This PC";

/** The operating system's name in messages ("when macOS restarted"). */
export const OS_NAME = isMac ? "macOS" : isLinux ? "Linux" : "Windows";

/** Where the backend's keyring crate keeps saved SSH passwords (credentials.rs). */
export const CREDENTIAL_STORE = isMac ? "the Keychain" : isLinux ? "the system keyring (Secret Service)" : "Windows Credential Manager";
