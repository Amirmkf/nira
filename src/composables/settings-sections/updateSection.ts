import { computed, ref } from "vue";
import { confirm } from "@tauri-apps/plugin-dialog";
import { relaunch } from "@tauri-apps/plugin-process";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { Channel, invoke } from "@tauri-apps/api/core";
import { check, type DownloadEvent, type Update } from "@tauri-apps/plugin-updater";
import { isTauriRuntime } from "../../utils/tauriRuntime";
import {
    getSettingsLocale,
    translateSettingsText,
} from "../../i18n";

type UpdateButtonPhase =
    | "idle"
    | "checking"
    | "downloading"
    | "installing"
    | "failed";

type UpdateInstallMode =
    | "embedded"
    | "linux-portable"
    | "linux-pacman"
    | "none";

const formatByteSize = (bytes: number): string => {
    if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
    if (bytes < 1024) return `${Math.floor(bytes)} B`;
    const units = ["KB", "MB", "GB", "TB"];
    let value = bytes / 1024;
    let unitIndex = 0;
    while (value >= 1024 && unitIndex < units.length - 1) {
        value /= 1024;
        unitIndex += 1;
    }
    const precision = value >= 10 ? 1 : 2;
    return `${value.toFixed(precision)} ${units[unitIndex]}`;
};

const isUpdateBusyPhase = (phase: UpdateButtonPhase): boolean =>
    phase === "checking" || phase === "downloading" || phase === "installing";

let cachedAvailableUpdateVersion: string | null = null;
let cachedAvailableUpdateResource: Update | null = null;
let updateWorkflowPromise: Promise<void> | null = null;
let retryInstallUpdate: Update | null = null;
let retryInstallMode: UpdateInstallMode | null = null;
let resolveAvailableUpdatePromise: Promise<void> | null = null;
let sharedUnlistenUpdateAvailable: UnlistenFn | null = null;
let sharedListenerSetupPromise: Promise<void> | null = null;
let sharedListenerRefCount = 0;

const sharedHasAvailableUpdate = ref(false);
const sharedAvailableUpdateVersion = ref<string | null>(cachedAvailableUpdateVersion);
const sharedUpdateButtonPhase = ref<UpdateButtonPhase>("idle");
const sharedUpdateProgressTotalBytes = ref<number | null>(null);
const sharedUpdateProgressDownloadedBytes = ref(0);
const sharedUpdateDownloadSpeedBytesPerSec = ref<number | null>(null);
const sharedUpdateLastProgressAtMs = ref<number | null>(null);
const sharedUpdateLastProgressBytes = ref(0);
const sharedUpdateErrorMessage = ref<string | null>(null);

export const useUpdateSection = () => {
    const hasAvailableUpdate = sharedHasAvailableUpdate;
    const availableUpdateVersion = sharedAvailableUpdateVersion;
    const updateButtonPhase = sharedUpdateButtonPhase;
    const updateProgressTotalBytes = sharedUpdateProgressTotalBytes;
    const updateProgressDownloadedBytes = sharedUpdateProgressDownloadedBytes;
    const updateDownloadSpeedBytesPerSec = sharedUpdateDownloadSpeedBytesPerSec;
    const updateLastProgressAtMs = sharedUpdateLastProgressAtMs;
    const updateLastProgressBytes = sharedUpdateLastProgressBytes;

    let hasAcquiredSharedListener = false;

    const closeUpdateResource = async (update: Update | null) => {
        if (!update) return;
        try {
            await update.close();
        } catch {
            // Ignore cleanup failures from updater resource handles.
        }
    };

    const setAvailableUpdateResource = async (update: Update | null) => {
        if (cachedAvailableUpdateResource && cachedAvailableUpdateResource !== update) {
            await closeUpdateResource(cachedAvailableUpdateResource);
        }
        cachedAvailableUpdateResource = update;
        hasAvailableUpdate.value = Boolean(update);
        availableUpdateVersion.value = update?.version?.trim() || null;
        cachedAvailableUpdateVersion = availableUpdateVersion.value;
    };

    const consumeAvailableUpdateResource = () => {
        const update = cachedAvailableUpdateResource;
        cachedAvailableUpdateResource = null;
        return update;
    };

    const loadUpdateAvailability = async () => {
        if (!isTauriRuntime()) return;
        try {
            hasAvailableUpdate.value = await invoke<boolean>("has_available_update");
            if (hasAvailableUpdate.value) {
                availableUpdateVersion.value = cachedAvailableUpdateVersion;
                if (!cachedAvailableUpdateVersion || !cachedAvailableUpdateResource) {
                    void resolveAvailableUpdateVersion();
                }
            } else {
                void setAvailableUpdateResource(null);
            }
        } catch {
            void setAvailableUpdateResource(null);
        }
    };

    const resolveAvailableUpdateVersion = async () => {
        if (!isTauriRuntime()) return;
        if (resolveAvailableUpdatePromise) {
            await resolveAvailableUpdatePromise;
            return;
        }
        resolveAvailableUpdatePromise = (async () => {
            try {
                const update = await check();
                await setAvailableUpdateResource(update);
            } catch {
                // Keep last known availability when refresh check fails.
            } finally {
                resolveAvailableUpdatePromise = null;
            }
        })();
        await resolveAvailableUpdatePromise;
    };

    const setupUpdateAvailabilityListener = async () => {
        if (!isTauriRuntime()) return;
        if (!hasAcquiredSharedListener) {
            hasAcquiredSharedListener = true;
            sharedListenerRefCount += 1;
        }
        if (sharedUnlistenUpdateAvailable) return;
        if (sharedListenerSetupPromise) {
            await sharedListenerSetupPromise;
            return;
        }
        sharedListenerSetupPromise = (async () => {
            try {
                const unlisten = await listen<boolean>(
                    "nira-update-available",
                    (event) => {
                        hasAvailableUpdate.value = event.payload === true;
                        if (hasAvailableUpdate.value) {
                            availableUpdateVersion.value = cachedAvailableUpdateVersion;
                            if (!cachedAvailableUpdateVersion || !cachedAvailableUpdateResource) {
                                void resolveAvailableUpdateVersion();
                            }
                        } else {
                            void setAvailableUpdateResource(null);
                        }
                        if (!hasAvailableUpdate.value && !isUpdateBusyPhase(updateButtonPhase.value)) {
                            updateButtonPhase.value = "idle";
                        }
                    },
                );
                if (sharedListenerRefCount <= 0) {
                    unlisten();
                    sharedUnlistenUpdateAvailable = null;
                } else {
                    sharedUnlistenUpdateAvailable = unlisten;
                }
            } catch {
                sharedUnlistenUpdateAvailable = null;
            } finally {
                sharedListenerSetupPromise = null;
            }
        })();
        await sharedListenerSetupPromise;
    };

    const shouldShowUpdateButton = computed(
        () =>
            hasAvailableUpdate.value ||
            isUpdateBusyPhase(updateButtonPhase.value) ||
            updateButtonPhase.value === "failed",
    );

    const isUpdateButtonDisabled = computed(
        () => isUpdateBusyPhase(updateButtonPhase.value),
    );

    const updateButtonText = computed(() => {
        if (
            updateButtonPhase.value === "checking" ||
            updateButtonPhase.value === "downloading"
        ) {
            return "Updating...";
        }
        if (updateButtonPhase.value === "installing") {
            return "Installing...";
        }
        if (updateButtonPhase.value === "failed") {
            return "Retry";
        }
        return "Update";
    });

    const isUpdateRetry = computed(
        () => updateButtonPhase.value === "failed",
    );

    const shouldShowUpdateStatus = computed(
        () =>
            updateButtonPhase.value === "checking" ||
            updateButtonPhase.value === "downloading" ||
            updateButtonPhase.value === "installing",
    );

    const shouldShowUpdateError = computed(
        () =>
            updateButtonPhase.value === "failed" &&
            Boolean(sharedUpdateErrorMessage.value),
    );

    const updateErrorText = computed(
        () => sharedUpdateErrorMessage.value ?? "",
    );

    const updateDownloadPercent = computed(() => {
        if (updateButtonPhase.value !== "downloading") return null;
        const total = updateProgressTotalBytes.value;
        if (!total || total <= 0) return null;
        const ratio = updateProgressDownloadedBytes.value / total;
        const percent = Math.round(Math.min(1, Math.max(0, ratio)) * 100);
        return Number.isFinite(percent) ? percent : null;
    });

    const updateStatusText = computed(() => {
        if (updateButtonPhase.value === "checking") {
            return "Checking for update... 0%";
        }
        if (updateButtonPhase.value === "downloading") {
            const percent = updateDownloadPercent.value;
            const speed = updateDownloadSpeedBytesPerSec.value;
            const speedText =
                typeof speed === "number" && Number.isFinite(speed) && speed > 0
                    ? ` · ${formatByteSize(speed)}/s`
                    : "";
            if (typeof percent === "number") {
                return `Downloading update... ${percent}%${speedText}`;
            }
            return `Downloading update...${speedText}`;
        }
        if (updateButtonPhase.value === "installing") {
            return "Installing update...";
        }
        return "";
    });

    const shouldShowUpdateHint = computed(
        () =>
            hasAvailableUpdate.value &&
            !isUpdateBusyPhase(updateButtonPhase.value) &&
            !shouldShowUpdateError.value,
    );

    const updateHintText = computed(() => {
        const version = availableUpdateVersion.value?.trim();
        if (version) {
            return `Version ${version} is available!`;
        }
        return "New version is available!";
    });

    const resetUpdateProgress = () => {
        updateProgressTotalBytes.value = null;
        updateProgressDownloadedBytes.value = 0;
        updateDownloadSpeedBytesPerSec.value = null;
        updateLastProgressAtMs.value = null;
        updateLastProgressBytes.value = 0;
    };

    const handleDownloadEvent = (event: DownloadEvent) => {
        if (event.event === "Started") {
            const contentLength = event.data.contentLength;
            if (
                typeof contentLength === "number" &&
                Number.isFinite(contentLength) &&
                contentLength > 0
            ) {
                updateProgressTotalBytes.value = contentLength;
            } else {
                updateProgressTotalBytes.value = null;
            }
            updateProgressDownloadedBytes.value = 0;
            updateDownloadSpeedBytesPerSec.value = null;
            updateLastProgressAtMs.value = Date.now();
            updateLastProgressBytes.value = 0;
            return;
        }
        if (event.event === "Progress") {
            const chunkLength = event.data.chunkLength;
            if (
                typeof chunkLength === "number" &&
                Number.isFinite(chunkLength) &&
                chunkLength > 0
            ) {
                const nextValue = updateProgressDownloadedBytes.value + chunkLength;
                const total = updateProgressTotalBytes.value;
                updateProgressDownloadedBytes.value =
                    total && total > 0 ? Math.min(nextValue, total) : nextValue;
            }

            const now = Date.now();
            const lastAt = updateLastProgressAtMs.value;
            const lastBytes = updateLastProgressBytes.value;
            if (lastAt && now > lastAt) {
                const bytesDelta = updateProgressDownloadedBytes.value - lastBytes;
                const timeDeltaSec = (now - lastAt) / 1000;
                if (bytesDelta > 0 && timeDeltaSec > 0) {
                    const instantSpeed = bytesDelta / timeDeltaSec;
                    const previous = updateDownloadSpeedBytesPerSec.value;
                    updateDownloadSpeedBytesPerSec.value =
                        previous && Number.isFinite(previous)
                            ? previous * 0.7 + instantSpeed * 0.3
                            : instantSpeed;
                }
            }
            updateLastProgressAtMs.value = now;
            updateLastProgressBytes.value = updateProgressDownloadedBytes.value;
            return;
        }
        if (event.event === "Finished") {
            const total = updateProgressTotalBytes.value;
            if (total && total > 0) {
                updateProgressDownloadedBytes.value = total;
            }
            updateDownloadSpeedBytesPerSec.value = null;
        }
    };

    const formatUpdateError = (error: unknown): string => {
        const raw =
            error instanceof Error
                ? error.message
                : typeof error === "string"
                  ? error
                  : error == null
                    ? ""
                    : String(error);
        const detail = raw.trim();
        const prefix = translateSettingsText(getSettingsLocale(), "Update failed");
        return detail ? `${prefix}: ${detail}` : prefix;
    };

    const promptRelaunchAfterInstall = async () => {
        try {
            const shouldRelaunch = await confirm(
                translateSettingsText(
                    getSettingsLocale(),
                    "Update installed. Restart now to apply the new version?",
                ),
                {
                    title: translateSettingsText(getSettingsLocale(), "Restart Required"),
                    kind: "info",
                    okLabel: translateSettingsText(getSettingsLocale(), "Restart now"),
                    cancelLabel: translateSettingsText(getSettingsLocale(), "Later"),
                },
            );
            if (shouldRelaunch) {
                await relaunch();
            }
        } catch {
            // Update already installed; ignore prompt failures.
        }
    };

    const runEmbeddedInstall = async (update: Update) => {
        updateButtonPhase.value = "installing";
        await update.install();
        retryInstallUpdate = null;
        retryInstallMode = null;
        sharedUpdateErrorMessage.value = null;
        await closeUpdateResource(update);
        await setAvailableUpdateResource(null);
        updateButtonPhase.value = "idle";
        await promptRelaunchAfterInstall();
    };

    const runEmbeddedDownloadAndInstall = async (update: Update) => {
        hasAvailableUpdate.value = true;
        availableUpdateVersion.value = update.version?.trim() || null;
        updateButtonPhase.value = "downloading";
        resetUpdateProgress();
        await update.download(handleDownloadEvent);
        updateButtonPhase.value = "installing";
        try {
            await runEmbeddedInstall(update);
        } catch (error) {
            // Keep the downloaded package so Retry installs without downloading again.
            retryInstallUpdate = update;
            retryInstallMode = "embedded";
            throw error;
        }
    };

    const runExternalInstall = async () => {
        const cachedUpdate = consumeAvailableUpdateResource();
        try {
            updateButtonPhase.value = "downloading";
            resetUpdateProgress();
            const channel = new Channel<DownloadEvent>();
            channel.onmessage = (event) => {
                if (event.event === "Finished") {
                    updateButtonPhase.value = "installing";
                }
                handleDownloadEvent(event);
            };
            await invoke("download_and_install_linux_update", {
                onEvent: channel,
            });
            retryInstallUpdate = null;
            retryInstallMode = null;
            sharedUpdateErrorMessage.value = null;
            await setAvailableUpdateResource(null);
            updateButtonPhase.value = "idle";
            await promptRelaunchAfterInstall();
        } finally {
            await closeUpdateResource(cachedUpdate);
        }
    };

    const installUpdate = async () => {
        if (isUpdateBusyPhase(updateButtonPhase.value)) return;
        if (updateWorkflowPromise) {
            await updateWorkflowPromise;
            return;
        }

        updateWorkflowPromise = (async () => {
            sharedUpdateErrorMessage.value = null;

            let mode: UpdateInstallMode = "embedded";
            try {
                const resolved = await invoke<string>("get_update_install_mode");
                if (
                    resolved === "embedded" ||
                    resolved === "linux-portable" ||
                    resolved === "linux-pacman" ||
                    resolved === "none"
                ) {
                    mode = resolved;
                }
            } catch {
                mode = "embedded";
            }
            if (mode === "none") {
                updateButtonPhase.value = "idle";
                return;
            }

            resetUpdateProgress();
            let lastKnownVersion: string | null =
                retryInstallUpdate?.version?.trim() ||
                cachedAvailableUpdateResource?.version?.trim() ||
                availableUpdateVersion.value ||
                null;

            // Retry only the install step when the package is already downloaded.
            if (mode === "embedded" && retryInstallUpdate && retryInstallMode === "embedded") {
                try {
                    await runEmbeddedInstall(retryInstallUpdate);
                    return;
                } catch (error) {
                    updateButtonPhase.value = "failed";
                    sharedUpdateErrorMessage.value = formatUpdateError(error);
                    return;
                }
            }

            try {
                if (mode === "embedded") {
                    let update = consumeAvailableUpdateResource();
                    if (!update) {
                        updateButtonPhase.value = "checking";
                        update = await check();
                    }
                    if (!update) {
                        await setAvailableUpdateResource(null);
                        updateButtonPhase.value = "idle";
                        return;
                    }
                    lastKnownVersion = update.version?.trim() || lastKnownVersion;
                    try {
                        await runEmbeddedDownloadAndInstall(update);
                    } catch (error) {
                        if (!retryInstallUpdate) {
                            await closeUpdateResource(update);
                        }
                        throw error;
                    }
                    return;
                }

                hasAvailableUpdate.value = true;
                if (lastKnownVersion) {
                    availableUpdateVersion.value = lastKnownVersion;
                }
                await runExternalInstall();
            } catch (error) {
                hasAvailableUpdate.value = true;
                availableUpdateVersion.value = lastKnownVersion;
                updateButtonPhase.value = "failed";
                sharedUpdateErrorMessage.value = formatUpdateError(error);
            }
        })();

        try {
            await updateWorkflowPromise;
        } finally {
            updateWorkflowPromise = null;
        }
    };

    const dispose = () => {
        if (!hasAcquiredSharedListener) return;
        hasAcquiredSharedListener = false;
        sharedListenerRefCount = Math.max(0, sharedListenerRefCount - 1);
        if (sharedListenerRefCount === 0) {
            sharedUnlistenUpdateAvailable?.();
            sharedUnlistenUpdateAvailable = null;
        }
    };

    return {
        hasAvailableUpdate,
        availableUpdateVersion,
        updateButtonPhase,
        shouldShowUpdateButton,
        isUpdateButtonDisabled,
        updateButtonText,
        isUpdateRetry,
        shouldShowUpdateStatus,
        updateStatusText,
        shouldShowUpdateHint,
        updateHintText,
        shouldShowUpdateError,
        updateErrorText,
        loadUpdateAvailability,
        setupUpdateAvailabilityListener,
        installUpdate,
        dispose,
    };
};
