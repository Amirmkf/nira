import { createLocalPlaylistStore } from "../features/playlist/localPlaylistStore";

const resolveLocalStorage = () => {
    try {
        return typeof localStorage === "undefined" ? null : localStorage;
    } catch {
        return null;
    }
};

/**
 * Browser/preview playlist adapter. Desktop builds use the Tauri adapter; this keeps
 * starring and custom playlists fully functional outside the desktop shell.
 */
export const localPlaylistClient = createLocalPlaylistStore(resolveLocalStorage());
