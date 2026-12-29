import type { Tab } from "../types";
/** Menu entries added by features once they work, so nothing unfinished is shown. */
export const menuExtras: { canSave: boolean; sign?: (t: Tab) => void; items: (t: Tab) => ({ label: string; keys?: string; run: () => void } | null)[] } = { canSave: false, items: () => [] };
