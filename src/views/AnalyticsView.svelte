<script lang="ts">
  import { onMount } from "svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import {
    getLocale,
    formatBytesLocalized,
    formatSecondsLocalized,
    localizeToolTitle,
    t,
    type TranslationKey,
  } from "../lib/i18n/index.svelte";
  import { categoryAccent, formatTicksAsDuration } from "../lib/icons";
  import { slidingPill } from "../lib/slidingPill";
  import type { DailyActivityPoint, StatisticsData, ToolDefinition } from "../lib/types";

  type MetricMode = "files" | "launches" | "minutes" | "bytes";
  type RangeDays = 14 | 30;

  let {
    statistics,
    tools = [],
    onReset = async () => {},
  }: {
    statistics: StatisticsData;
    tools?: ToolDefinition[];
    onReset?: () => Promise<void> | void;
  } = $props();

  let selectedMetric = $state<MetricMode | null>(null);
  let todayUtc = $state(toUtcIsoDate(new Date()));
  let disposed = false;
  onMount(() => {
    const timer = setInterval(() => { todayUtc = toUtcIsoDate(new Date()); }, 60_000);
    return () => { disposed = true; clearInterval(timer); };
  });

  function defaultMetric(days: DailyActivityPoint[]): MetricMode {
    if (days.some((day) => day.Files > 0)) return "files";
    if (days.some((day) => day.Bytes > 0)) return "bytes";
    if (days.some((day) => day.Launches > 0)) return "launches";
    if (days.some((day) => day.Seconds > 0)) return "minutes";
    return "files";
  }
  let rangeDays = $state<RangeDays>(14);
  let hoveredDayIndex = $state<number | null>(null);
  let confirmReset = $state(false);
  let resetting = $state(false);
  let resetError = $state("");

  const CATEGORY_COLORS: Record<string, string> = {
    Video: "var(--cat-video, #aba0d4)",
    Audio: "var(--cat-audio, #7fb4b6)",
    Images: "var(--cat-images, #c9b086)",
    Documents: "var(--cat-documents, #7fae98)",
    Subtitles: "var(--cat-general, #88a3cc)",
    Other: "var(--text-muted)",
  };

  function categoryTitle(key: string): string {
    const transKey = `analytics.cat.${key}` as TranslationKey;
    return key in CATEGORY_COLORS ? t(transKey) : key;
  }

  function toUtcIsoDate(date: Date): string {
    const y = date.getUTCFullYear();
    const m = String(date.getUTCMonth() + 1).padStart(2, "0");
    const d = String(date.getUTCDate()).padStart(2, "0");
    return `${y}-${m}-${d}`;
  }

  function formatDate(iso: string, full: boolean): string {
    const date = new Date(`${iso.slice(0, 10)}T00:00:00Z`);
    if (!Number.isFinite(date.getTime())) return iso;
    return new Intl.DateTimeFormat(getLocale(), {
      day: "2-digit", month: "2-digit", ...(full ? { year: "numeric" } as const : {}), timeZone: "UTC",
    }).format(date);
  }

  function formatShortDate(iso: string): string { return formatDate(iso, false); }
  function formatHumanDate(iso: string | null): string {
    return iso ? formatDate(iso, true) : t("analytics.currentSession");
  }

  function formatBytes(bytes: number): string {
    return formatBytesLocalized(bytes);
  }

  function formatSecondsCompact(seconds: number): string {
    return formatSecondsLocalized(seconds);
  }

  let totalSeconds = $derived(
    statistics.TotalTimeInAppTicks > 0
      ? Math.floor(statistics.TotalTimeInAppTicks / 10_000_000)
      : 0,
  );
  let sessionsCount = $derived(Math.max(0, statistics.SessionCount || 0));
  let avgSessionSeconds = $derived(sessionsCount > 0 ? Math.floor(totalSeconds / sessionsCount) : 0);
  let avgLaunchesPerSession = $derived(
    (sessionsCount > 0 ? statistics.TotalToolLaunches / sessionsCount : 0).toFixed(1),
  );

  let totalTrackedJobs = $derived(
    statistics.TotalSuccessJobs + statistics.TotalFailedJobs,
  );
  let successRatePercent = $derived(
    totalTrackedJobs > 0
      ? Math.round((statistics.TotalSuccessJobs / totalTrackedJobs) * 100)
      : null,
  );

  // Continuous 30-day UTC timeline for activity and insights.
  let timeline30 = $derived.by(() => {
    const byDate = new Map<string, DailyActivityPoint>();
    for (const item of statistics.DailyActivity ?? []) {
      byDate.set(item.Date, item);
    }
    const today = new Date(`${todayUtc}T00:00:00Z`);
    const out: DailyActivityPoint[] = [];
    for (let offset = 29; offset >= 0; offset -= 1) {
      const dt = new Date(
        Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate() - offset),
      );
      const iso = toUtcIsoDate(dt);
      out.push(
        byDate.get(iso) ?? {
          Date: iso,
          Launches: 0,
          Files: 0,
          Seconds: 0,
          Bytes: 0,
        },
      );
    }
    return out;
  });

  let timelineDays = $derived(rangeDays === 30 ? timeline30 : timeline30.slice(-14));
  let chartMetric = $derived(selectedMetric ?? defaultMetric(timelineDays));

  function metricValue(day: DailyActivityPoint, mode: MetricMode): number {
    if (mode === "files") return day.Files;
    if (mode === "launches") return day.Launches;
    if (mode === "bytes") return day.Bytes / (1024 * 1024);
    return day.Seconds / 60;
  }

  function formatAxisTick(value: number, mode: MetricMode): string {
    if (value <= 0) return "0";
    if (mode === "bytes") {
      return value >= 1024 ? `${(value / 1024).toFixed(1)}G` : `${Number(value.toFixed(1))}M`;
    }
    return new Intl.NumberFormat(getLocale(), { maximumFractionDigits: 1 }).format(value);
  }

  let metricSeries = $derived(timelineDays.map((d) => metricValue(d, chartMetric)));
  let chartMax = $derived(Math.max(1, ...metricSeries));
  let hasTimelineActivity = $derived(metricSeries.some((v) => v > 0));

  // SVG chart coordinates (640x194).
  const CHART_W = 640;
  const CHART_H = 194;
  const PAD_L = 42;
  const PAD_R = 14;
  const PAD_T = 16;
  const PAD_B = 26;
  const PLOT_W = CHART_W - PAD_L - PAD_R;
  const PLOT_H = CHART_H - PAD_T - PAD_B;

  let barGeometry = $derived.by(() => {
    const count = Math.max(1, timelineDays.length);
    const slotW = PLOT_W / count;
    const barW = Math.min(24, Math.max(8, slotW * 0.56));
    const hitW = Math.max(14, slotW);
    return timelineDays.map((day, idx) => {
      const val = metricSeries[idx];
      const ratio = chartMax > 0 ? val / chartMax : 0;
      const barH = val > 0 ? Math.max(4, ratio * PLOT_H) : 2;
      const x = PAD_L + idx * slotW + (slotW - barW) / 2;
      const cx = PAD_L + idx * slotW + slotW / 2;
      const y = PAD_T + PLOT_H - barH;
      const lineY = PAD_T + PLOT_H - ratio * PLOT_H;
      return { day, idx, val, x, cx, y, lineY, barW, hitW, barH };
    });
  });

  // Derived activity insights from the 30-day history.
  let todayActivity = $derived(timeline30[timeline30.length - 1]);
  let activeDaysCount = $derived(
    timeline30.filter((d) => d.Files > 0 || d.Launches > 0 || d.Seconds > 0 || d.Bytes > 0).length,
  );
  let activeStreak = $derived.by(() => {
    const hasActivity = (d: DailyActivityPoint) =>
      d.Files > 0 || d.Launches > 0 || d.Seconds > 0 || d.Bytes > 0;
    let idx = timeline30.length - 1;
    if (idx >= 0 && !hasActivity(timeline30[idx])) {
      idx -= 1;
    }
    let streak = 0;
    while (idx >= 0 && hasActivity(timeline30[idx])) {
      streak += 1;
      idx -= 1;
    }
    return streak;
  });
  let peakDay = $derived.by(() => {
    let best: DailyActivityPoint | null = null;
    for (const day of statistics.DailyActivity ?? []) {
      if (day.Files <= 0) continue;
      if (
        !best ||
        day.Files > best.Files ||
        (day.Files === best.Files && day.Bytes > best.Bytes)
      ) {
        best = day;
      }
    }
    return best;
  });
  let activeFileDays = $derived(
    (statistics.DailyActivity ?? []).filter((d) => d.Files > 0),
  );
  let avgFilesPerActiveDay = $derived(
    activeFileDays.length > 0
      ? Math.round(
          activeFileDays.reduce((sum, d) => sum + d.Files, 0) / activeFileDays.length,
        )
      : 0,
  );
  let avgFileSizeText = $derived(
    statistics.TotalProcessedFiles > 0 && statistics.TotalProcessedBytes > 0
      ? formatBytes(statistics.TotalProcessedBytes / statistics.TotalProcessedFiles)
      : "—",
  );

  let trendPath = $derived.by(() => {
    if (barGeometry.length === 0) return "";
    return barGeometry
      .map((pt, i) => `${i === 0 ? "M" : "L"} ${pt.cx.toFixed(1)} ${pt.lineY.toFixed(1)}`)
      .join(" ");
  });

  let areaPath = $derived.by(() => {
    if (!trendPath || barGeometry.length === 0) return "";
    const first = barGeometry[0];
    const last = barGeometry[barGeometry.length - 1];
    const baseY = PAD_T + PLOT_H;
    return `${trendPath} L ${last.cx.toFixed(1)} ${baseY} L ${first.cx.toFixed(1)} ${baseY} Z`;
  });

  let activeDayInfo = $derived(
    hoveredDayIndex !== null ? barGeometry[hoveredDayIndex] ?? null : null,
  );

  // Media category counts from recorded completed jobs.
  let categoryItems = $derived.by(() => {
    const entries = Object.entries(statistics.FilesByCategory ?? {}).filter(([, count]) => count > 0);
    const total = entries.reduce((sum, [, count]) => sum + count, 0);
    const orderedKeys = ["Video", "Audio", "Images", "Documents", "Subtitles", "Other"];
    entries.sort((a, b) => {
      const ia = orderedKeys.indexOf(a[0]);
      const ib = orderedKeys.indexOf(b[0]);
      if (ia !== -1 && ib !== -1) return ia - ib;
      if (ia !== -1) return -1;
      if (ib !== -1) return 1;
      return b[1] - a[1];
    });
    return entries.map(([key, count]) => {
      const color = CATEGORY_COLORS[key] ?? "var(--accent)";
      const ratio = total > 0 ? count / total : 0;
      const item = {
        key,
        label: categoryTitle(key),
        color,
        count,
        percent: Math.round(ratio * 100),
      };
      return item;
    });
  });

  // Top modules ranked by ToolLaunchesByTag.
  let toolUsageItems = $derived.by(() => {
    const map = statistics.ToolLaunchesByTag ?? {};
    const rows = Object.entries(map)
      .filter(([, count]) => count > 0)
      .map(([tag, count]) => {
        const def = tools.find((t) => t.tag.toLowerCase() === tag.toLowerCase());
        return {
          tag,
          title: def ? localizeToolTitle(def.tag, def.title) : localizeToolTitle(tag, tag),
          category: def?.category ?? "General",
          count,
          color: def ? categoryAccent(def.category) : "var(--accent)",
        };
      })
      .sort((a, b) => b.count - a.count)
      .slice(0, 7);
    const total = Object.values(map).reduce((sum, count) => sum + Math.max(0, count), 0);
    return rows.map((r) => ({
      ...r,
      sharePct: total > 0 ? Math.round((r.count / total) * 100) : 0,
    }));
  });

  // Recorded file counts across all processing engines.
  let moduleBreakdown = $derived.by(() => {
    const conv = statistics.TotalConversions || 0;
    const ext = statistics.TotalExtractions || 0;
    const dl = statistics.TotalDownloads || 0;
    const transcoder = statistics.TotalTranscodes ?? 0;
    const photoMaster = statistics.TotalPhotoMasters ?? 0;
    const bgRemover = statistics.TotalBgRemovals ?? 0;
    const total = conv + ext + dl + transcoder + photoMaster + bgRemover;
    return {
      total,
      items: [
        { id: "transcoder", label: localizeToolTitle("Transcoder"), count: transcoder,
          pct: total > 0 ? Math.round((transcoder / total) * 100) : 0 },
        { id: "photomaster", label: localizeToolTitle("PhotoMaster"), count: photoMaster,
          pct: total > 0 ? Math.round((photoMaster / total) * 100) : 0 },
        { id: "backgroundremover", label: localizeToolTitle("BackgroundRemover"), count: bgRemover,
          pct: total > 0 ? Math.round((bgRemover / total) * 100) : 0 },
        {
          id: "converter",
          label: localizeToolTitle("Converter"),
          count: conv,
          pct: total > 0 ? Math.round((conv / total) * 100) : 0,
          color: "var(--cat-general, #88a3cc)",
        },
        {
          id: "extractor",
          label: localizeToolTitle("Extractor"),
          count: ext,
          pct: total > 0 ? Math.round((ext / total) * 100) : 0,
          color: "var(--cat-video, #aba0d4)",
        },
        {
          id: "downloader",
          label: localizeToolTitle("Downloader"),
          count: dl,
          pct: total > 0 ? Math.round((dl / total) * 100) : 0,
          color: "var(--cat-audio, #7fb4b6)",
        },
      ],
    };
  });

  async function handleConfirmReset() {
    if (resetting) return;
    resetting = true;
    resetError = "";
    try {
      await onReset();
      if (!disposed) confirmReset = false;
    } catch (error) {
      if (disposed) return;
      resetError = t("analytics.resetFailed", { error: String(error) });
    } finally {
      if (!disposed) resetting = false;
    }
  }
</script>

<div class="analytics-shell">
  <div class="analytics-container">
    <header class="analytics-header"><h1>{t("nav.analytics")}</h1><p>{t("analytics.designLifetime")}</p></header>
    <section class="kpi-grid tabular" aria-label={t("analytics.kpiAria")}>
      <article class="kpi-card panel"><span class="kpi-label">{t("analytics.kpiFiles")}</span><strong class="kpi-value">{statistics.TotalProcessedFiles}</strong><span class="kpi-meta">{t("analytics.designFilesDefinition")}</span></article>
      <article class="kpi-card panel"><span class="kpi-label">{t("analytics.designVolume")}</span><strong class="kpi-value">{formatBytes(statistics.TotalProcessedBytes)}</strong><span class="kpi-meta">{t("analytics.designVolumeDefinition")}</span></article>
      <article class="kpi-card panel"><span class="kpi-label">{t("analytics.reliabilityTitle")}</span><strong class="kpi-value">{successRatePercent === null ? "—" : `${successRatePercent}%`}</strong><span class="kpi-meta">{totalTrackedJobs > 0 ? t("analytics.kpiSuccessOf", { ok: statistics.TotalSuccessJobs, total: totalTrackedJobs }) : t("analytics.reliabilityEmpty")}</span></article>
    </section>
    {#if statistics.TotalProcessedFiles === 0 && totalTrackedJobs === 0}
      <section class="first-use panel" aria-label={t("analytics.designEmptyTitle")}>
        <SvgIcon name="Analytics" size={24} /><div><h2>{t("analytics.designEmptyTitle")}</h2><p>{t("analytics.designEmptyDescription")}</p></div>
      </section>
    {/if}
    {#if statistics.TotalProcessedFiles > 0 || totalTrackedJobs > 0 || timeline30.some((day) => day.Launches > 0 || day.Files > 0 || day.Bytes > 0 || day.Seconds > 0)}
      <section class="charts-main-grid">
    <article class="chart-card panel timeline-card">
      <div class="card-head">
        <div>
          <h2>{t("analytics.activityTitle", { days: rangeDays })}</h2>
          <p class="card-sub">
            {#if activeDayInfo}
              <span class="tabular">
                {t("analytics.dayTooltipFull", {
                  date: formatShortDate(activeDayInfo.day.Date),
                  files: activeDayInfo.day.Files,
                  bytes: formatBytes(activeDayInfo.day.Bytes),
                  launches: activeDayInfo.day.Launches,
                  time: formatSecondsCompact(activeDayInfo.day.Seconds),
                })}
              </span>
            {:else}
              {t("analytics.activity14Sub")}
            {/if}
          </p>
        </div>

        <div class="chart-controls">
          <div class="segmented range-segmented" use:slidingPill={rangeDays} role="tablist" aria-label={t("analytics.rangeAria")}>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={rangeDays === 14}
              onclick={() => (rangeDays = 14)}
            >
              {t("analytics.range14")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={rangeDays === 30}
              onclick={() => (rangeDays = 30)}
            >
              {t("analytics.range30")}
            </button>
          </div>

          <div class="segmented metric-segmented" use:slidingPill={chartMetric} role="tablist" aria-label={t("analytics.metricAria")}>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "files"}
              onclick={() => (selectedMetric = "files")}
            >
              {t("analytics.metricFiles")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "launches"}
              onclick={() => (selectedMetric = "launches")}
            >
              {t("analytics.metricLaunches")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "minutes"}
              onclick={() => (selectedMetric = "minutes")}
            >
              {t("analytics.metricMinutes")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "bytes"}
              onclick={() => (selectedMetric = "bytes")}
            >
              {t("analytics.metricVolume")}
            </button>
          </div>
        </div>
      </div>

      {#if !hasTimelineActivity}<p class="empty-block" role="status">{t("analytics.designNoActivityPeriod")}</p>{/if}
      <div class="svg-wrap">
        <svg
          class="timeline-svg"
          viewBox="0 0 {CHART_W} {CHART_H}"
          role="img"
          aria-label={t("analytics.chartAria")}
        >
          <defs>
            <linearGradient id="melcoraAreaGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.26" />
              <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.01" />
            </linearGradient>
          </defs>

          <!-- Horizontal grid and Y-axis ticks -->
          {#each chartMax < 2 && (chartMetric === "files" || chartMetric === "launches") ? [0, 1] : [0, 0.5, 1] as step (step)}
            {@const gridY = PAD_T + PLOT_H * (1 - step)}
            {@const labelVal = formatAxisTick(chartMax * step, chartMetric)}
            <line
              x1={PAD_L}
              y1={gridY}
              x2={CHART_W - PAD_R}
              y2={gridY}
              stroke="var(--border-subtle)"
              stroke-dasharray={step === 0 ? undefined : "3 4"}
            />
            <text
              x={PAD_L - 8}
              y={gridY + 4}
              text-anchor="end"
              class="axis-text tabular"
            >
              {labelVal}
            </text>
          {/each}

          <!-- Area fill and trend line -->
          {#if hasTimelineActivity}
            <path d={areaPath} fill="url(#melcoraAreaGrad)" />
            <path
              d={trendPath}
              fill="none"
              stroke="var(--accent)"
              stroke-width="2"
              stroke-linejoin="round"
              stroke-linecap="round"
              opacity="0.72"
            />
          {/if}

          <!-- Daily activity bars -->
          {#each barGeometry as item (item.day.Date)}
            {@const isHovered = hoveredDayIndex === item.idx}
            <g
              role="presentation"
              onmouseenter={() => (hoveredDayIndex = item.idx)}
              onmouseleave={() => (hoveredDayIndex = null)}
            >
              <!-- Wide invisible hit target for easier hovering -->
              <rect
                x={item.cx - item.hitW / 2}
                y={PAD_T}
                width={item.hitW}
                height={PLOT_H + 18}
                fill="transparent"
              />
              <rect
                x={item.x}
                y={item.y}
                width={item.barW}
                height={item.barH}
                rx="4"
                fill={item.val > 0 ? (isHovered ? "var(--accent-hover)" : "var(--accent)") : "var(--border-subtle)"}
                opacity={item.val > 0 ? (hoveredDayIndex === null || isHovered ? 0.92 : 0.45) : 0.4}
              />
              {#if isHovered && item.val > 0}
                <circle
                  cx={item.cx}
                  cy={item.lineY}
                  r="4"
                  fill="var(--text-primary)"
                  stroke="var(--accent)"
                  stroke-width="2"
                />
              {/if}
              {#if (rangeDays === 30 ? item.idx % 5 === 0 || item.idx === 29 : item.idx % 2 === 0 || item.idx === 13) || isHovered}
                <text
                  x={item.cx}
                  y={CHART_H - 6}
                  text-anchor="middle"
                  class="axis-text tabular"
                  class:axis-active={isHovered}
                >
                  {formatShortDate(item.day.Date)}
                </text>
              {/if}
            </g>
          {/each}
        </svg>
      </div>
    </article>


      </section>
      <section class="charts-bottom-grid">
        <article class="chart-card panel"><h2>{t("analytics.typesTitle")}</h2><p class="card-sub">{t("analytics.typesSub")}</p>
          {#if categoryItems.length > 0}<ul class="breakdown-list tabular">{#each categoryItems as item (item.key)}<li><span>{item.label}</span><strong>{item.count}</strong><span>{item.percent}%</span></li>{/each}</ul>{:else}<p class="empty-block">{t("analytics.typesEmpty")}</p>{/if}
        </article>
        <article class="chart-card panel"><h2>{t("analytics.modulesTitle")}</h2><p class="card-sub">{t("analytics.modulesSub")}</p>
          <ul class="breakdown-list tabular">{#each moduleBreakdown.items as item (item.id)}<li><span>{item.label}</span><strong>{item.count}</strong><span>{item.pct}%</span></li>{/each}</ul>
        </article>
      </section>
    {/if}
    <details class="activity-details panel"><summary>{t("analytics.designDetails")}</summary>
      <p class="card-sub">{t("analytics.designHistoryPeriod")}</p>
  <!-- Activity insights strip -->
  <section class="insights-strip tabular" aria-label={t("analytics.insightsAria")}>
    <div class="insight-tile panel">
      <span class="insight-label">{t("analytics.todayLabel")}</span>
      <strong class="insight-value">
        {todayActivity && todayActivity.Bytes > 0 ? formatBytes(todayActivity.Bytes) : `${todayActivity?.Files ?? 0} ${t("analytics.filesShort")}`}
      </strong>
      <span class="insight-meta">
        {t("analytics.todayMeta", {
          files: todayActivity?.Files ?? 0,
          time: formatSecondsCompact(todayActivity?.Seconds ?? 0),
        })}
      </span>
    </div>

    <div class="insight-tile panel">
      <span class="insight-label">{t("analytics.activeDaysLabel")}</span>
      <strong class="insight-value">{activeDaysCount} / 30</strong>
      <span class="insight-meta">{t("analytics.streakMeta", { days: activeStreak })}</span>
    </div>

    <div class="insight-tile panel">
      <span class="insight-label">{t("analytics.peakDayLabel")}</span>
      <strong class="insight-value">
        {peakDay ? `${peakDay.Files} ${t("analytics.filesShort")}` : "—"}
      </strong>
      <span class="insight-meta">
        {#if peakDay}
          {t("analytics.peakDayMeta", {
            date: formatShortDate(peakDay.Date),
            bytes: formatBytes(peakDay.Bytes),
          })}
        {:else}
          {t("analytics.peakDayEmpty")}
        {/if}
      </span>
    </div>

    <div class="insight-tile panel">
      <span class="insight-label">{t("analytics.avgFileLabel")}</span>
      <strong class="insight-value">{avgFileSizeText}</strong>
      <span class="insight-meta">{t("analytics.avgFileMeta", { avg: avgFilesPerActiveDay })}</span>
    </div>
  </section>


      <div class="session-details tabular"><span>{t("analytics.kpiLaunches")}: <strong>{statistics.TotalToolLaunches}</strong></span><span>{t("analytics.kpiTime")}: <strong>{formatTicksAsDuration(statistics.TotalTimeInAppTicks)}</strong></span><span>{t("analytics.kpiAvgSession", { duration: formatSecondsCompact(avgSessionSeconds) })}</span><span>{t("analytics.kpiLaunchesSub", { avg: avgLaunchesPerSession, sessions: statistics.SessionCount })}</span></div>
      <h2>{t("analytics.topToolsTitle")}</h2><p class="card-sub">{t("analytics.topToolsSub")}</p>
      {#if toolUsageItems.length > 0}<ul class="breakdown-list tabular">{#each toolUsageItems as item (item.tag)}<li><span>{item.title}</span><strong>{item.count}</strong><span>{item.sharePct}%</span></li>{/each}</ul>{:else}<p class="empty-block">{t("analytics.topToolsEmpty")}</p>{/if}
    </details>
  <footer class="analytics-footer">
    <div>
      <p class="history-meta tabular">{t("analytics.since", { date: formatHumanDate(statistics.FirstSeenDate), sessions: statistics.SessionCount })}</p>
      <p class="reset-description">{confirmReset ? t("analytics.resetWarning") : t("analytics.resetDescription")}</p>
      {#if resetError}<p class="reset-error" role="alert">{resetError}</p>{/if}
    </div>
    <div class="reset-confirm-group">
      {#if confirmReset}
        <button type="button" class="btn btn-sm btn-danger" disabled={resetting} onclick={handleConfirmReset}>
          {resetting ? t("analytics.resetting") : t("analytics.confirmReset")}
        </button>
        <button type="button" class="btn btn-sm" disabled={resetting} onclick={() => (confirmReset = false)}>{t("common.cancel")}</button>
      {:else}
        <button type="button" class="btn btn-sm" onclick={() => (confirmReset = true)}>{t("analytics.resetTitle")}</button>
      {/if}
    </div>
  </footer>

  </div>
</div>
<style>
.analytics-shell { height:100%; overflow-y:auto; container-type:inline-size; container-name:analytics; padding:12px 16px; }
.analytics-container { max-width:1280px; margin:0 auto; display:flex; flex-direction:column; gap:12px; }
.analytics-header { display:flex; align-items:baseline; gap:12px; flex-wrap:wrap; }
h1 { margin:0; font-size:24px; font-weight:650; }
h2 { margin:0; font-size:14px; font-weight:600; }
p { margin:0; font-size:13px; }
.analytics-header p,.card-sub,.kpi-meta,.history-meta,.reset-description { color:var(--text-muted); font-size:12px; line-height:1.5; }
.kpi-grid { display:grid; grid-template-columns:repeat(3,minmax(0,1fr)); gap:12px; }
.kpi-card { display:flex; flex-direction:column; gap:6px; padding:16px; background:var(--tool-ready-bg); border-radius:var(--radius-md); }
.kpi-label { font-size:13px; color:var(--text-secondary); }
.kpi-value { font-size:24px; line-height:1.2; }
.first-use { display:flex; align-items:center; gap:12px; padding:20px; border-radius:var(--radius-lg); }
.first-use div { display:flex; flex-direction:column; gap:6px; }
.first-use p { color:var(--text-secondary); }
.charts-main-grid { display:grid; grid-template-columns:minmax(0,1fr); }
.charts-bottom-grid { display:grid; grid-template-columns:repeat(2,minmax(0,1fr)); gap:12px; }
.chart-card { padding:16px; display:flex; flex-direction:column; gap:6px; border-radius:var(--radius-lg); }
.card-head { display:flex; flex-wrap:wrap; align-items:start; justify-content:space-between; gap:12px; }
.card-sub { margin-top:6px; }
.chart-controls { display:flex; gap:6px; flex-wrap:wrap; }
.range-segmented,.metric-segmented { padding:3px; }
.range-segmented :global(.seg-btn),.metric-segmented :global(.seg-btn) { height:28px; padding:0 10px; font-size:12px; }
.svg-wrap { width:100%; margin-top:10px; }
.timeline-svg { width:100%; height:auto; max-height:320px; display:block; overflow:visible; }
.axis-text { font-size:12px; fill:var(--text-muted); }
.axis-active { fill:var(--text-primary); font-weight:600; }
.breakdown-list { margin:6px 0 0; padding:0; list-style:none; display:flex; flex-direction:column; gap:6px; }
.breakdown-list li { display:grid; grid-template-columns:minmax(0,1fr) auto 48px; align-items:center; gap:6px; padding:6px 0; border-bottom:1px solid var(--border-subtle); font-size:13px; }
.breakdown-list li span:last-child { text-align:right; color:var(--text-secondary); font-size:12px; }
.activity-details { padding:16px; border-radius:var(--radius-lg); }
.activity-details summary { font-size:14px; font-weight:600; cursor:pointer; }
.insights-strip { display:grid; grid-template-columns:repeat(4,minmax(0,1fr)); gap:12px; margin:12px 0; }
.insight-tile { display:flex; flex-direction:column; gap:6px; background:transparent; }
.insight-label,.insight-meta { font-size:12px; color:var(--text-secondary); }
.insight-value { font-size:16px; }
.session-details { display:flex; gap:12px; flex-wrap:wrap; margin:12px 0; font-size:12px; color:var(--text-secondary); }
.analytics-footer { display:flex; align-items:center; justify-content:space-between; flex-wrap:wrap; gap:12px; border-top:1px solid var(--border-subtle); padding-top:12px; }
.reset-confirm-group { display:flex; align-items:center; gap:6px; }
.btn-sm { padding:6px 10px; font-size:12px; }
.btn-danger { background:var(--danger-soft); color:var(--danger-ink); }
.reset-error { margin-top:6px; color:var(--danger-ink); font-size:12px; }
.empty-block { color:var(--text-muted); font-size:12px; padding:10px 0; }
@container analytics (max-width:760px) { .charts-bottom-grid,.insights-strip { grid-template-columns:1fr 1fr; } .kpi-grid { grid-template-columns:1fr; } }
@container analytics (max-width:480px) { .charts-bottom-grid,.insights-strip { grid-template-columns:1fr; } }
</style>
