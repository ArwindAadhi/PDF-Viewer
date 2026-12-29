/** The system the interface runs on. Desktop Windows is the default everywhere else in the code. */
export const PHONE = /Android/.test(navigator.userAgent);
export const MAC = /Macintosh/.test(navigator.userAgent);
export const WINDOWS = !PHONE && !MAC;
export const SHOW_FILE = MAC ? "Show in Finder" : "Show in Explorer";
export const BIN = MAC ? "Trash" : "Recycle Bin";
/** "Ctrl+S" as people of this system know it. */
export const keyName = (s: string) => (MAC ? s.replace(/Ctrl\+/g, "⌘").replace(/Shift\+/g, "⇧") : s);
if (PHONE) document.documentElement.classList.add("phone");
/** True while two fingers zoom, so that drawing and selecting pause. */
export const pinch = { on: false };
