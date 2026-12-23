<script setup lang="ts">
import { computed, ref } from "vue";
import { remoteConnectionState } from "./remoteCoreClient";
import RemotePlaybackPanel from "./RemotePlaybackPanel.vue";
import RemotePlaylistPanel from "./RemotePlaylistPanel.vue";
import RemoteNetworkPanel from "./RemoteNetworkPanel.vue";

const activeView = ref<"playback" | "playlists" | "network">("playback");
const canControl = computed(() => remoteConnectionState.value === "connected");
const connectionLabels = {
    idle: "Connecting…",
    pairing: "Pairing…",
    connecting: "Connecting…",
    connected: "Connected",
    reconnecting: "Reconnecting…",
    incompatible: "Incompatible protocol",
    failed: "Pairing failed",
    closed: "Disconnected",
};
const connectionState = computed(() => connectionLabels[remoteConnectionState.value]);
</script>

<template>
    <main class="remote-app">
        <header class="app-header">
            <span class="brand">
                <span class="brand-mark" aria-hidden="true">
                    <svg viewBox="0 0 32 32" fill="none">
                        <defs>
                            <linearGradient id="nira-remote-mark" x1="4" y1="4" x2="28" y2="28" gradientUnits="userSpaceOnUse">
                                <stop offset="0%" stop-color="#F2B705" />
                                <stop offset="100%" stop-color="#3B82F6" />
                            </linearGradient>
                        </defs>
                        <rect x="2" y="2" width="28" height="28" rx="8" fill="#141821" stroke="rgba(255,255,255,0.14)" />
                        <path d="M10.5 22V10L21.5 22V10" stroke="url(#nira-remote-mark)" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round" />
                        <circle cx="21.5" cy="10" r="1.5" fill="#F2B705" />
                    </svg>
                </span>
                NIRA
            </span>
            <span class="connection" :class="{ 'connection--active': canControl }">
                <span class="connection-dot" aria-hidden="true"></span>
                {{ connectionState }}
            </span>
        </header>
        <nav class="remote-view-tabs" aria-label="Remote sections">
            <button
                class="remote-view-tabs__button"
                :class="{ 'remote-view-tabs__button--active': activeView === 'playback' }"
                :aria-pressed="activeView === 'playback'"
                @click="activeView = 'playback'"
                >
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7L8 5Zm-4 0h2v14H4V5Z" /></svg>
                <span>Playback</span>
            </button>
            <button
                class="remote-view-tabs__button"
                :class="{ 'remote-view-tabs__button--active': activeView === 'network' }"
                :aria-pressed="activeView === 'network'"
                @click="activeView = 'network'"
                >
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 4H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-8l-2-2Z" /></svg>
                <span>Network</span>
            </button>
            <button
                class="remote-view-tabs__button"
                :class="{ 'remote-view-tabs__button--active': activeView === 'playlists' }"
                :aria-pressed="activeView === 'playlists'"
                @click="activeView = 'playlists'"
                >
                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16v2H4V6Zm0 5h16v2H4v-2Zm0 5h10v2H4v-2Z" /></svg>
                <span>Playlists</span>
            </button>
        </nav>
        <RemotePlaybackPanel v-show="activeView === 'playback'" />
        <RemotePlaylistPanel :active="activeView === 'playlists'" v-show="activeView === 'playlists'" />
        <RemoteNetworkPanel :active="activeView === 'network'" v-show="activeView === 'network'" />
    </main>
</template>
