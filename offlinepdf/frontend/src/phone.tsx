/** What only the phone version has: getting results out of the app, the back button and files from other apps. */
import { onBackButtonPress } from "@tauri-apps/api/app";
import { call } from "./api";
import { openPaths } from "./commands";
import { incoming } from "./files";
import { PHONE } from "./platform";
import { save } from "./reader/save";
import { menuExtras } from "./reader/extras";
import { fail, flushView, get, hooks, patchTab, set, setUi, tabOf, toast } from "./store";
import type { Tab } from "./types";

/** The file of the app that holds what is on the screen. Unsaved edits are saved first, if the reader agrees. */
async function ready(t: Tab) {
  if (t.state.dirty && !(await save(t.id))) return null;
  return tabOf(t.id)?.path ?? null;
}
export async function toPhone(t: Tab) {
  const path = await ready(t);
  if (path && (await call<boolean>("phone_export", { path }))) toast("Saved to the phone");
}
export async function share(t: Tab) {
  const path = await ready(t);
  if (path) await call("phone_share", { path });
}
if (PHONE) {
  const before = menuExtras.items;
  menuExtras.items = (t) => [
    { label: "Share…", run: () => void share(t).catch(fail) },
    { label: "Save to phone…", run: () => void toPhone(t).catch(fail) },
    { label: "Print…", run: () => hooks.print(t.id) },
    ...before(t),
  ];
}

/** Closes whatever is on top. False means there is nothing left to close. */
export function back(): boolean {
  const s = get(), menu = document.querySelector<HTMLElement>(".menu > [aria-expanded=true]");
  if (s.blocking) return true;
  if (menu) return menu.click(), true;
  const dialog = s.dialogs[s.dialogs.length - 1];
  if (dialog) return dialog.done(null), true;
  if (s.active === null) return s.screen !== "home" && (set({ screen: "home" }), true);
  if (s.chrome !== "full") return set({ chrome: "full" }), true;
  if (s.searchOpen) return set({ searchOpen: false }), patchTab(s.active, { search: null }), true;
  if (s.ui.panel) return setUi({ panel: false }), true;
  if (s.selected || s.tool !== "select" || s.annotBar) return set({ selected: null, tool: "select", annotBar: false }), true;
  if (tabOf(s.active)?.sel) return patchTab(s.active, { sel: null }), true;
  return set({ active: null, libraryRev: s.libraryRev + 1 }), true;
}

export async function startPhone() {
  const take = async () => openPaths(await incoming().catch((e) => (fail(e), [])));
  await take();
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") return void take();
    // Android may end the app at any time once it is in the background. Edits are already in the recovery journal.
    void Promise.all(get().tabs.map((t) => flushView(t.id)));
  });
  // Nothing left to close: the app goes to the background like any other, and unsaved edits stay.
  await onBackButtonPress(() => void (back() || call("phone_home").catch(fail)));
}
