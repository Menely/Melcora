<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { UnlistenFn } from "@tauri-apps/api/event";
  import FileQueue, { type FileQueueStatus } from "../components/FileQueue.svelte";
  import ToolLogsPanel from "../components/ToolLogsPanel.svelte";
  import PathProgressField from "../components/PathProgressField.svelte";
  import TranscoderSettings from "../components/transcoder/TranscoderSettings.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import { api, events, normalizePathKey, pickFilesDialog, pickDirectoryDialog } from "../lib/ipc";
  import { formatBytesLocalized, t } from "../lib/i18n/index.svelte";
  import { slidingPill } from "../lib/slidingPill";
  import { defaultTranscoderOptions, mergeVideoQueue, progressBelongsToRun } from "../lib/transcoder";
  import type { LogEntry, ScannedFileEntry, TranscoderOptions, TranscoderProgress } from "../lib/types";

  let {
    osFamily = "windows",
    logs = [],
    incomingPaths = [],
    isActive = true,
    onConsumeIncoming = () => {},
  }: {
    osFamily?: string;
    logs?: LogEntry[];
    incomingPaths?: string[];
    isActive?: boolean;
    onConsumeIncoming?: () => void;
  } = $props();

  let options = $state<TranscoderOptions>(defaultTranscoderOptions());
  let files = $state.raw<ScannedFileEntry[]>([]);
  let statuses = $state<Record<string, FileQueueStatus>>({});
  let selected = $state<string[]>([]);
  let pane = $state<"files" | "logs">("files");
  let settingsTab = $state<"encoding" | "output">("encoding");
  let activeOperation = $state<string | null>(null);
  let paused = $state(false);
  let cancelling = $state(false);
  let controlling = $state(false);
  let scanning = $state(0);
  let progressReady = $state(false);
  let progress = $state(0);
  let currentFile = $state("");
  let message = $state("");
  let errorMessage = $state("");
  let completed = $state(0);
  let total = $state(0);
  let copiedErrors = $state(false);
  let disposed = false;
  let scanTail: Promise<void> = Promise.resolve();
  // Operation-local lookup cache; it is not rendered state.
  let runPaths = new Set<string>();

  let running = $derived(activeOperation !== null);
  let disabled = $derived(running || scanning > 0);
  let canStart = $derived(
    progressReady &&
      !disabled &&
      files.length > 0 &&
      (options.saveAlongsideOriginal || options.outputDirectory.trim().length > 0),
  );
  const key = (path: string) => normalizePathKey(path, osFamily);

  let totalBytes = $derived(files.reduce((sum, f) => sum + (f.sizeBytes || 0), 0));
  let successCount = $derived(
    Object.values(statuses).filter((s) => s.state === "success").length,
  );
  let errorMessages = $derived.by(() => {
    const list: string[] = [];
    if (errorMessage) list.push(errorMessage);
    for (const s of Object.values(statuses)) {
      if (s.state === "error" && s.errorMessage && s.errorMessage !== errorMessage) {
        list.push(s.errorMessage);
      }
    }
    return list;
  });
  let errorCount = $derived(
    Object.values(statuses).filter((s) => s.state === "error").length,
  );

  let profileBadge = $derived(
    `${options.container.toUpperCase()} · ${options.codec.toUpperCase()}`,
  );
  let fileBadges = $derived.by(() => {
    const map: Record<string, string> = {};
    for (const file of files) {
      map[key(file.path)] = profileBadge;
    }
    return map;
  });

  let openableBottomFolder = $derived.by(() => {
    if (!options.saveAlongsideOriginal && options.outputDirectory.trim()) {
      return options.outputDirectory.trim();
    }
    if (options.saveAlongsideOriginal && files.length > 0) {
      const p = files[0].path;
      const slash = Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/"));
      return slash > 0 ? p.slice(0, slash) : "";
    }
    return "";
  });

  let summaryStatus = $derived.by(() => {
    if (running && paused) return { kind: "paused", label: t("transcoder.statusPaused") };
    if (running) return { kind: "running", label: t("transcoder.statusRunning") };
    if (errorMessages.length > 0) return { kind: "error", label: t("transcoder.statusError") };
    if (completed > 0 && total > 0 && completed >= total) {
      return { kind: "success", label: t("transcoder.statusDone") };
    }
    if (files.length > 0) return { kind: "ready", label: t("transcoder.statusReady") };
    return { kind: "idle", label: t("transcoder.statusIdle") };
  });

  function receiveProgress(event: TranscoderProgress) {
    if (disposed || !progressBelongsToRun(activeOperation, event)) return;
    const report = event.progress;
    const path = report.InputFilePath;
    if (path && runPaths.has(key(path))) {
      statuses[key(path)] = {
        state: "running",
        percent: Math.min(100, Math.max(0, report.PercentComplete)),
      };
    }
    progress = Math.max(progress, Math.min(100, Math.max(0, report.OverallPercent ?? 0)));
    completed = report.CompletedJobs;
    currentFile = report.FileName;
  }

  onMount(() => {
    let stop: UnlistenFn | undefined;
    void events
      .onTranscodingProgress(receiveProgress)
      .then((unlisten) => {
        if (disposed) unlisten();
        else {
          stop = unlisten;
          progressReady = true;
        }
      })
      .catch((error) => {
        if (!disposed) errorMessage = t("transcoder.eventError", { error: String(error) });
      });
    return () => {
      disposed = true;
      stop?.();
      if (activeOperation) {
        void api.cancelOperation("transcoder").catch((error) => {
          errorMessage = t("transcoder.controlError", { error: String(error) });
        });
      }
    };
  });

  $effect(() => {
    if (!isActive || running || incomingPaths.length === 0) return;
    const paths = [...incomingPaths];
    onConsumeIncoming();
    untrack(() => {
      void addPaths(paths);
    });
  });

  async function addPaths(paths: string[]) {
    if (running || paths.length === 0) return;
    scanning++;
    const task = scanTail.then(async () => {
      try {
        const scanned = await api.scanPathsForFiles(paths);
        if (disposed) return;
        const merged = mergeVideoQueue(files, scanned, osFamily);
        files = merged.files;
        message = merged.unsupported ? t("transcoder.unsupported", { count: merged.unsupported }) : "";
      } catch (error) {
        if (!disposed) errorMessage = t("transcoder.scanError", { error: String(error) });
      } finally {
        if (!disposed) scanning--;
      }
    });
    scanTail = task;
    await task;
  }

  async function pickFiles() {
    try {
      await addPaths(
        await pickFilesDialog([
          {
            name: t("transcoder.pickVideo"),
            extensions: [
              "mkv",
              "mp4",
              "mov",
              "avi",
              "webm",
              "m4v",
              "ts",
              "mts",
              "m2ts",
              "wmv",
              "flv",
              "mpg",
              "mpeg",
            ],
          },
        ]),
      );
    } catch (error) {
      errorMessage = t("transcoder.scanError", { error: String(error) });
    }
  }

  async function pickFolder() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) await addPaths([folder]);
    } catch (error) {
      errorMessage = t("transcoder.scanError", { error: String(error) });
    }
  }

  async function chooseOutput() {
    try {
      const folder = await pickDirectoryDialog();
      if (folder) options.outputDirectory = folder;
    } catch (error) {
      errorMessage = t("transcoder.scanError", { error: String(error) });
    }
  }

  function removeFiles(paths: string[]) {
    if (disabled) return;
    const removed = new Set(paths.map(key));
    files = files.filter((file) => !removed.has(key(file.path)));
    selected = selected.filter((path) => !removed.has(key(path)));
    statuses = Object.fromEntries(
      Object.entries(statuses).filter(([path]) => !removed.has(path)),
    );
  }

  function clearQueue() {
    if (disabled) return;
    files = [];
    selected = [];
    statuses = {};
    progress = 0;
    completed = 0;
    total = 0;
    currentFile = "";
    message = "";
    errorMessage = "";
  }

  function reorder(fromPath: string, toPath: string) {
    if (disabled || fromPath === toPath) return;
    const next = [...files];
    const from = next.findIndex((file) => file.path === fromPath);
    const to = next.findIndex((file) => file.path === toPath);
    if (from < 0 || to < 0) return;
    next.splice(to, 0, ...next.splice(from, 1));
    files = next;
  }

  async function start(paths = files.map((file) => file.path)) {
    if (running || scanning > 0 || !progressReady) return;
    if (!paths.length) {
      errorMessage = t("transcoder.queueEmpty");
      return;
    }
    if (!options.saveAlongsideOriginal && !options.outputDirectory.trim()) {
      errorMessage = t("transcoder.outputRequired");
      return;
    }
    const operationId = crypto.randomUUID();
    activeOperation = operationId;
    paused = false;
    cancelling = false;
    progress = 0;
    completed = 0;
    total = paths.length;
    currentFile = "";
    message = "";
    errorMessage = "";
    runPaths = new Set(paths.map(key));
    for (const path of paths) {
      statuses[key(path)] = { state: "pending", percent: 0 };
    }
    const snapshot: TranscoderOptions = {
      ...options,
      outputDirectory: options.outputDirectory.trim(),
    };
    try {
      const results = await api.startTranscoding(paths, snapshot, operationId);
      if (disposed || activeOperation !== operationId) return;
      for (const result of results) {
        if (!result.InputFilePath) continue;
        statuses[key(result.InputFilePath)] = {
          state: result.IsSuccess ? "success" : "error",
          percent: result.IsSuccess ? 100 : 0,
          outputPath: result.OutputFilePath,
          errorMessage: result.ErrorMessage,
        };
      }
      completed = results.length;
      const success = results.filter((result) => result.IsSuccess).length;
      message = cancelling
        ? t("transcoder.cancelled")
        : t("transcoder.completed", {
            success,
            total: paths.length,
            errors: results.length - success,
          });
      if (!cancelling) progress = 100;
    } catch (error) {
      if (!disposed) {
        errorMessage = cancelling
          ? t("transcoder.cancelled")
          : t("transcoder.failed", { error: String(error) });
      }
    } finally {
      if (!disposed && activeOperation === operationId) {
        for (const path of paths) {
          if (statuses[key(path)]?.state === "pending" || statuses[key(path)]?.state === "running") {
            statuses[key(path)] = {
              state: "error",
              errorMessage: errorMessage || t("transcoder.cancelled"),
            };
          }
        }
        activeOperation = null;
        paused = false;
        cancelling = false;
        controlling = false;
        runPaths.clear();
      }
    }
  }

  async function control(action: "pause" | "resume" | "cancel") {
    if (!running || controlling || cancelling) return;
    const operationId = activeOperation;
    controlling = true;
    try {
      const accepted = await (action === "pause"
        ? api.pauseOperation("transcoder")
        : action === "resume"
          ? api.resumeOperation("transcoder")
          : api.cancelOperation("transcoder"));
      if (disposed || activeOperation !== operationId) return;
      if (!accepted) return;
      if (action === "cancel") {
        cancelling = true;
        paused = false;
      } else {
        paused = action === "pause";
      }
    } catch (error) {
      if (!disposed && activeOperation === operationId) {
        errorMessage = t("transcoder.controlError", { error: String(error) });
      }
    } finally {
      if (!disposed && activeOperation === operationId) controlling = false;
    }
  }

  async function copyErrors() {
    if (errorMessages.length === 0) return;
    try {
      await navigator.clipboard.writeText(errorMessages.join("\n"));
      copiedErrors = true;
      setTimeout(() => (copiedErrors = false), 1500);
    } catch {
      // Clipboard may be unavailable.
    }
  }

  function handleKey(event: KeyboardEvent) {
    if (
      !isActive ||
      disabled ||
      !(event.ctrlKey || (osFamily === "macos" && event.metaKey)) ||
      event.key.toLowerCase() !== "o"
    ) {
      return;
    }
    event.preventDefault();
    void pickFiles();
  }

  function handlePaste(event: ClipboardEvent) {
    if (
      !isActive ||
      disabled ||
      /^(INPUT|TEXTAREA|SELECT)$/.test((event.target as HTMLElement | null)?.tagName ?? "")
    ) {
      return;
    }
    const paths =
      event.clipboardData
        ?.getData("text")
        .split(/\r?\n/)
        .map((line) => line.trim().replace(/^"(.*)"$/, "$1"))
        .filter(Boolean) ?? [];
    if (paths.length) void addPaths(paths);
  }
</script>

<svelte:window onkeydown={handleKey} onpaste={handlePaste} />

<div class="tool-grid">
  <!-- ===== LEFT COLUMN (65%) ===== -->
  <section class="left-col">
    <header class="col-header">
      <div class="title-wrap">
        <h2>{t("transcoder.title")}</h2>
      </div>

      <div class="header-actions">
        <div class="segmented pane-segmented" use:slidingPill={pane}>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={pane === "files"}
            title={t("common.files")}
            aria-label={t("common.files")}
            onclick={() => (pane = "files")}
          >
            <SvgIcon name="List" size={16} strokeWidth={2.25} />
          </button>
          <button
            type="button"
            class="seg-btn icon-seg-btn"
            class:active={pane === "logs"}
            title={t("common.logs")}
            aria-label={t("common.logs")}
            onclick={() => (pane = "logs")}
          >
            <SvgIcon name="Logs" size={16} strokeWidth={2.25} />
          </button>
        </div>
      </div>
    </header>

    <div class="work-area">
      {#key pane}
        <div class="sub-pane-enter">
          {#if pane === "files"}
            <FileQueue
              {files}
              fileStatuses={statuses}
              {fileBadges}
              bind:selectedPaths={selected}
              {osFamily}
              {disabled}
              emptyTitle={t("transcoder.emptyTitle")}
              emptyHint={t("transcoder.emptyHint")}
              singleActionLabel={t("transcoder.start")}
              selectedActionLabel={t("transcoder.start")}
              onPickFiles={pickFiles}
              onPickFolder={pickFolder}
              onClearQueue={clearQueue}
              onRemove={(path) => removeFiles([path])}
              onRemoveMany={removeFiles}
              onReorder={reorder}
              onConvertSingle={(file) => start([file.path])}
              onConvertSelected={(items) => start(items.map((file) => file.path))}
            />
          {:else}
            <ToolLogsPanel
              {logs}
              source="Transcoder"
              compact={true}
              emptyText={t("transcoder.logsEmpty")}
            />
          {/if}
        </div>
      {/key}
    </div>

    <div class="bottom-bar panel">
      <div class="dir-line">
        <PathProgressField
          id="transcoder-output"
          ariaLabel={t("transcoder.outDirAria")}
          bind:value={options.outputDirectory}
          displayValueOverride={options.saveAlongsideOriginal ? t("transcoder.alongsideOverride") : undefined}
          placeholder={t("transcoder.output")}
          disabled={disabled || options.saveAlongsideOriginal}
          active={running || scanning > 0}
          indeterminate={scanning > 0}
          {progress}
          statusText={
            scanning > 0
              ? t("transcoder.scanning")
              : paused
                ? t("transcoder.statusPaused")
                : message || t("transcoder.running")
          }
        />
        <button
          type="button"
          class="btn"
          disabled={disabled || options.saveAlongsideOriginal}
          title={options.saveAlongsideOriginal ? t("transcoder.alongsideDisableHint") : undefined}
          onclick={chooseOutput}
        >
          {t("common.browse")}
        </button>
      </div>

      <div class="actions-line">
        <button
          type="button"
          class="btn btn-lg"
          disabled={!openableBottomFolder}
          onclick={() => openableBottomFolder && api.openPathInShell(openableBottomFolder, false)}
        >
          <SvgIcon name="Folder" size={14} />
          <span>{t("common.openFolder")}</span>
        </button>

        {#if running}
          <button
            type="button"
            class="btn btn-lg action-main"
            class:btn-primary={paused}
            disabled={controlling || cancelling}
            onclick={() => control(paused ? "resume" : "pause")}
          >
            <SvgIcon name={paused ? "Play" : "Pause"} size={15} strokeWidth={2.2} />
            <span>{paused ? t("common.resume") : t("common.pause")}</span>
          </button>
          <button
            type="button"
            class="btn btn-lg btn-danger action-main"
            disabled={controlling || cancelling}
            onclick={() => control("cancel")}
          >
            <SvgIcon name="Close" size={15} strokeWidth={2.2} />
            <span>{t("common.finish")}</span>
          </button>
        {:else}
          <button
            type="button"
            class="btn btn-lg btn-primary action-main"
            disabled={!canStart}
            onclick={() => start()}
          >
            {t("transcoder.start")}
          </button>
        {/if}
      </div>
    </div>
  </section>

  <!-- ===== RIGHT COLUMN (35%) ===== -->
  <aside class="right-col">
    <div class="cat-switcher-wrap">
      <div class="segmented cat-segmented" use:slidingPill={settingsTab}>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "encoding"}
          onclick={() => (settingsTab = "encoding")}
        >
          <SvgIcon name="Video" size={15} strokeWidth={2.15} />
          <span>{t("transcoder.tabEncoding")}</span>
        </button>
        <button
          type="button"
          class="seg-btn accent-active"
          class:active={settingsTab === "output"}
          onclick={() => (settingsTab = "output")}
        >
          <SvgIcon name="Settings" size={15} strokeWidth={2.15} />
          <span>{t("transcoder.tabOutput")}</span>
        </button>
      </div>
    </div>

    <div class="right-cards-scroll scroll-area">
      <div class="settings-panel panel">
        <TranscoderSettings
          bind:options
          activeTab={settingsTab}
          {disabled}
          onReset={() => (options = defaultTranscoderOptions())}
        />
      </div>
    </div>

    <div class="summary-card panel" class:has-errors={errorMessages.length > 0}>
      <div class="sum-top">
        <div class="sum-title-group">
          <span class="sum-badge sum-badge-{summaryStatus.kind}">{summaryStatus.label}</span>
          <span class="sum-file" title={currentFile || message || summaryStatus.label}>
            {#if running && currentFile}
              {currentFile}
            {:else if message}
              {message}
            {:else if files.length > 0}
              {t("transcoder.inQueueCount", { count: files.length })}
            {:else}
              {t("transcoder.addFiles")}
            {/if}
          </span>
        </div>
        <span class="sum-pct tabular">
          {#if running}
            {Math.round(progress)}%
          {:else if files.length > 0}
            {completed}/{total > 0 ? total : files.length}
          {/if}
        </span>
      </div>

      <div class="sum-progress-track" aria-hidden="true">
        <div
          class="sum-progress-fill sum-fill-{summaryStatus.kind}"
          style="width: {Math.min(100, Math.max(0, progress))}%;"
        ></div>
      </div>

      <div class="sum-metrics">
        <div class="sum-metric">
          <span class="sum-k">{t("common.files")}</span>
          <strong class="sum-v tabular">
            {running || total > 0 ? `${completed} / ${total}` : `0 / ${files.length}`}
          </strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.size")}</span>
          <strong class="sum-v tabular">{formatBytesLocalized(totalBytes)}</strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("transcoder.profileLabel")}</span>
          <strong class="sum-v tabular">{profileBadge}</strong>
        </div>
        <div class="sum-metric">
          <span class="sum-k">{t("common.result")}</span>
          <strong class="sum-v sum-result tabular">
            <span class="ok">{successCount}</span>
            <span class="sep">/</span>
            <span class:bad={errorCount > 0 || errorMessages.length > 0}>{errorCount}</span>
          </strong>
        </div>
      </div>

      {#if errorMessages.length > 0}
        <div class="sum-errors">
          <div class="sum-err-head">
            <span>{t("transcoder.errorsCount", { count: errorMessages.length })}</span>
            <div class="sum-err-actions">
              <button type="button" class="sum-err-btn" onclick={copyErrors}>
                <SvgIcon name="Copy" size={11} />
                <span>{copiedErrors ? t("common.copied") : t("common.copy")}</span>
              </button>
              <button type="button" class="sum-err-btn" onclick={() => (pane = "logs")}>
                <SvgIcon name="Logs" size={11} />
                <span>{t("common.logs")}</span>
              </button>
            </div>
          </div>
          <div class="sum-err-list scroll-area">
            {#each errorMessages as msg, i (`${i}-${msg.slice(0, 20)}`)}
              <div class="sum-err-row">{msg}</div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  </aside>
</div>
