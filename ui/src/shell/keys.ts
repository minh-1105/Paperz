/** How shortcuts are named on this platform. */

/** Whether the app runs on macOS, from the webview's user agent. */
export function isMac(userAgent: string = navigator.userAgent): boolean {
  return /Mac OS X|Macintosh/.test(userAgent);
}

/** Quick open's key as the platform writes it. */
export function quickOpenKey(mac: boolean = isMac()): string {
  return mac ? "⌘P" : "Ctrl+P";
}
