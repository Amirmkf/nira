import { isTauri } from "@tauri-apps/api/core";
import {
    getCurrentWindow,
    type Window as TauriWindow,
} from "@tauri-apps/api/window";

export const isTauriRuntime = (): boolean =>
    typeof window !== "undefined" && isTauri();

export const getTauriCurrentWindow = (): TauriWindow | null => {
    if (!isTauriRuntime()) return null;
    try {
        return getCurrentWindow();
    } catch {
        return null;
    }
};
