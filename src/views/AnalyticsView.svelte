<script lang="ts">
  import SvgIcon from "../components/SvgIcon.svelte";
  import { donutSegments } from "../lib/donutGeometry";
  import {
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

  let chartMetric = $state<MetricMode>("files");
  let rangeDays = $state<RangeDays>(14);
  let hoveredDayIndex = $state<number | null>(null);
  let hoveredCategoryKey = $state<string | null>(null);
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

  function formatShortDate(iso: string): string {
    const parts = iso.split("-");
    if (parts.length !== 3) return iso;
    return `${parts[2]}.${parts[1]}`;
  }

  function formatHumanDate(iso: string | null): string {
    if (!iso) return t("analytics.currentSession");
    const parts = iso.split("-");
    if (parts.length !== 3) return iso;
    return `${parts[2]}.${parts[1]}.${parts[0]}`;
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
  let sessionsCount = $derived(Math.max(1, statistics.SessionCount || 0));
  let avgSessionSeconds = $derived(Math.floor(totalSeconds / sessionsCount));
  let avgLaunchesPerSession = $derived(
    (statistics.TotalToolLaunches / sessionsCount).toFixed(1),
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
    const today = new Date();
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

  function metricValue(day: DailyActivityPoint, mode: MetricMode): number {
    if (mode === "files") return day.Files;
    if (mode === "launches") return day.Launches;
    if (mode === "bytes") return Math.round((day.Bytes / (1024 * 1024)) * 10) / 10;
    return Math.round((day.Seconds / 60) * 10) / 10;
  }

  function formatAxisTick(value: number, mode: MetricMode): string {
    if (value <= 0) return "0";
    if (mode === "bytes") {
      return value >= 1024 ? `${(value / 1024).toFixed(1)}G` : `${Math.round(value)}M`;
    }
    return String(Math.round(value));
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
    timeline30.filter((d) => d.Files > 0 || d.Launches > 0 || d.Seconds > 0).length,
  );
  let activeStreak = $derived.by(() => {
    const hasActivity = (d: DailyActivityPoint) =>
      d.Files > 0 || d.Launches > 0 || d.Seconds > 0;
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
      if (day.Files <= 0 && day.Launches <= 0) continue;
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

  // Media category breakdown for the donut chart.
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
    const arcs = donutSegments(entries.map(([, count]) => count));
    return entries.map(([key, count], index) => {
      const color = CATEGORY_COLORS[key] ?? "var(--accent)";
      const ratio = total > 0 ? count / total : 0;
      const item = {
        key,
        label: categoryTitle(key),
        color,
        count,
        percent: Math.round(ratio * 100),
        path: arcs[index].path,
      };
      return item;
    });
  });

  let totalCategoryFiles = $derived(
    categoryItems.reduce((sum, item) => sum + item.count, 0),
  );

  let activeCategoryItem = $derived(
    hoveredCategoryKey
      ? categoryItems.find((item) => item.key === hoveredCategoryKey) ?? null
      : null,
  );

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
    const maxCount = Math.max(1, ...rows.map((r) => r.count));
    const total = rows.reduce((s, r) => s + r.count, 0);
    return rows.map((r) => ({
      ...r,
      widthPct: Math.max(6, Math.round((r.count / maxCount) * 100)),
      sharePct: total > 0 ? Math.round((r.count / total) * 100) : 0,
    }));
  });

  // Breakdown across primary engines (Converter / Extractor / Downloader).
  let moduleBreakdown = $derived.by(() => {
    const conv = statistics.TotalConversions || 0;
    const ext = statistics.TotalExtractions || 0;
    const dl = statistics.TotalDownloads || 0;
    const total = conv + ext + dl;
    return {
      total,
      items: [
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
      confirmReset = false;
    } catch (error) {
      resetError = t("analytics.resetFailed", { error: String(error) });
    } finally {
      resetting = false;
    }
  }
</script>

<div class="analytics-shell">
  <div class="analytics-container">
  <header class="analytics-header">
    <h1>{t("nav.analytics")}</h1>
  </header>

  <!-- Key performance indicators (KPI) -->
  <section class="kpi-grid tabular" aria-label={t("analytics.kpiAria")}>
    <article class="kpi-card panel">
      <span class="kpi-label">{t("analytics.kpiFiles")}</span>
      <strong class="kpi-value">{statistics.TotalProcessedFiles}</strong>
      <span class="kpi-meta">
        {t("analytics.kpiBreakdown", { conv: statistics.TotalConversions, ext: statistics.TotalExtractions, dl: statistics.TotalDownloads })}
      </span>
    </article>

    <article class="kpi-card panel">
      <span class="kpi-label">{t("analytics.kpiLaunches")}</span>
      <strong class="kpi-value">{statistics.TotalToolLaunches}</strong>
      <span class="kpi-meta">
        {t("analytics.kpiLaunchesSub", { avg: avgLaunchesPerSession, sessions: statistics.SessionCount })}
      </span>
    </article>

    <article class="kpi-card panel">
      <span class="kpi-label">{t("analytics.kpiVolume")}</span>
      <div class="kpi-split">
        <strong class="kpi-value">{formatBytes(statistics.TotalProcessedBytes)}</strong>
        {#if successRatePercent !== null}
          <span class="kpi-pill" class:good={successRatePercent >= 90}>
            {t("analytics.kpiSuccessPct", { pct: successRatePercent })}
          </span>
        {/if}
      </div>
      <span class="kpi-meta">
        {#if totalTrackedJobs > 0}
          {t("analytics.kpiSuccessOf", { ok: statistics.TotalSuccessJobs, total: totalTrackedJobs })}
        {:else}
          {t("analytics.kpiVolumeEmpty")}
        {/if}
      </span>
    </article>

    <article class="kpi-card panel">
      <span class="kpi-label">{t("analytics.kpiTime")}</span>
      <strong class="kpi-value">{formatTicksAsDuration(statistics.TotalTimeInAppTicks)}</strong>
      <span class="kpi-meta">
        {t("analytics.kpiAvgSession", { duration: formatSecondsCompact(avgSessionSeconds) })}
      </span>
    </article>
  </section>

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

  <!-- Main chart row: 14/30-day activity and media category breakdown -->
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
              onclick={() => (chartMetric = "files")}
            >
              {t("analytics.metricFiles")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "launches"}
              onclick={() => (chartMetric = "launches")}
            >
              {t("analytics.metricLaunches")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "minutes"}
              onclick={() => (chartMetric = "minutes")}
            >
              {t("analytics.metricMinutes")}
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={chartMetric === "bytes"}
              onclick={() => (chartMetric = "bytes")}
            >
              {t("analytics.metricVolume")}
            </button>
          </div>
        </div>
      </div>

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
          {#each [0, 0.5, 1] as step (step)}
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

    <!-- Media category donut chart -->
    <article class="chart-card panel donut-card">
      <div class="card-head">
        <div>
          <h2>{t("analytics.typesTitle")}</h2>
          <p class="card-sub">{t("analytics.typesSub")}</p>
        </div>
      </div>

      {#if categoryItems.length > 0}
        <div class="donut-layout">
          <div class="donut-svg-box">
            <svg viewBox="0 0 152 152" class="donut-svg" role="img" aria-label={t("analytics.donutAria")}>
              {#each categoryItems as seg (seg.key)}
                {@const isFocused = hoveredCategoryKey === seg.key}
                <path
                  d={seg.path}
                  fill={seg.color}
                  class:focused={isFocused}
                  opacity={hoveredCategoryKey === null || isFocused ? 1 : 0.45}
                  class="donut-segment"
                  role="presentation"
                  onmouseenter={() => (hoveredCategoryKey = seg.key)}
                  onmouseleave={() => (hoveredCategoryKey = null)}
                />
              {/each}
            </svg>
            <div class="donut-center tabular">
              <strong>{activeCategoryItem ? activeCategoryItem.count : totalCategoryFiles}</strong>
              <span>{activeCategoryItem ? activeCategoryItem.label : t("analytics.totalWord")}</span>
            </div>
          </div>

          <ul class="donut-legend tabular">
            {#each categoryItems as seg (seg.key)}
              <li
                class:focused={hoveredCategoryKey === seg.key}
                onmouseenter={() => (hoveredCategoryKey = seg.key)}
                onmouseleave={() => (hoveredCategoryKey = null)}
              >
                <span class="legend-dot" style="background: {seg.color};"></span>
                <span class="legend-name">{seg.label}</span>
                <span class="legend-val">{seg.count}</span>
                <span class="legend-pct">{seg.percent}%</span>
              </li>
            {/each}
          </ul>
        </div>
      {:else}
        <div class="empty-chart-box">
          <svg viewBox="0 0 100 100" class="empty-ring" aria-hidden="true">
            <circle
              cx="50"
              cy="50"
              r="34"
              fill="none"
              stroke="var(--border-subtle)"
              stroke-width="12"
              stroke-dasharray="6 6"
            />
          </svg>
          <p>{t("analytics.typesEmpty")}</p>
        </div>
      {/if}
    </article>
  </section>

  <!-- Bottom row: top tools and reliability metrics -->
  <section class="charts-bottom-grid">
    <article class="chart-card panel">
      <div class="card-head">
        <div>
          <h2>{t("analytics.topToolsTitle")}</h2>
          <p class="card-sub">{t("analytics.topToolsSub")}</p>
        </div>
      </div>

      {#if toolUsageItems.length > 0}
        <div class="bars-list tabular">
          {#each toolUsageItems as item (item.tag)}
            <div class="bar-row">
              <div class="bar-meta">
                <span class="bar-icon" style="color: {item.color};">
                  <SvgIcon name={item.tag} size={15} strokeWidth={2.1} />
                </span>
                <span class="bar-title">{item.title}</span>
                <span class="bar-count">{item.count} <small>({item.sharePct}%)</small></span>
              </div>
              <div class="bar-track">
                <div
                  class="bar-fill"
                  style="width: {item.widthPct}%; background: {item.color};"
                ></div>
              </div>
            </div>
          {/each}
        </div>
      {:else}
        <div class="empty-block">
          {t("analytics.topToolsEmpty")}
        </div>
      {/if}
    </article>

    <article class="chart-card panel">
      <div class="card-head">
        <div>
          <h2>{t("analytics.modulesTitle")}</h2>
          <p class="card-sub">{t("analytics.modulesSub")}</p>
        </div>
      </div>

      <div class="quality-stack">
        <div class="sub-section">
          <div class="sub-head tabular">
            <span>{t("analytics.modulesByEngine")}</span>
            <span>{t("analytics.modulesTotal", { total: moduleBreakdown.total })}</span>
          </div>
          <div class="stacked-track" role="img" aria-label={t("analytics.modulesAria")}>
            {#if moduleBreakdown.total > 0}
              {#each moduleBreakdown.items as mod (mod.id)}
                {#if mod.pct > 0}
                  <div
                    class="stacked-seg"
                    style="width: {mod.pct}%; background: {mod.color};"
                    title="{mod.label}: {mod.count} ({mod.pct}%)"
                  ></div>
                {/if}
              {/each}
            {:else}
              <div class="stacked-empty"></div>
            {/if}
          </div>
          <div class="mod-pills tabular">
            {#each moduleBreakdown.items as mod (mod.id)}
              <div class="mod-pill">
                <span class="legend-dot" style="background: {mod.color};"></span>
                <span>{mod.label}</span>
                <strong>{mod.count}</strong>
              </div>
            {/each}
          </div>
        </div>

        <div class="sub-section">
          <div class="sub-head tabular">
            <span>{t("analytics.reliabilityTitle")}</span>
            <span>
              {#if totalTrackedJobs > 0}
                {t("analytics.reliabilityCounts", { ok: statistics.TotalSuccessJobs, err: statistics.TotalFailedJobs })}
              {:else}
                {t("analytics.reliabilityEmpty")}
              {/if}
            </span>
          </div>
          <div class="stacked-track">
            {#if totalTrackedJobs > 0}
              <div
                class="stacked-seg"
                style="width: {(statistics.TotalSuccessJobs / totalTrackedJobs) * 100}%; background: var(--success);"
              ></div>
              {#if statistics.TotalFailedJobs > 0}
                <div
                  class="stacked-seg"
                  style="width: {(statistics.TotalFailedJobs / totalTrackedJobs) * 100}%; background: var(--danger);"
                ></div>
              {/if}
            {:else}
              <div class="stacked-empty"></div>
            {/if}
          </div>
          <div class="reliability-note tabular">
            <span>
              {t("analytics.avgOutputSize")}
              <strong>{avgFileSizeText}</strong>
            </span>
            <span>
              {t("analytics.avgPerActiveDay")}
              <strong>{avgFilesPerActiveDay} {t("analytics.filesShort")}</strong>
            </span>
          </div>
        </div>
      </div>
    </article>
  </section>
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
  .analytics-shell {
    height: 100%;
    overflow-y: auto;
    container-type: inline-size;
    container-name: analytics;
    padding: clamp(12px, 1.8vw, 20px) clamp(14px, 2.2vw, 26px) 22px;
  }

  .analytics-container {
    width: 100%;
    max-width: 1280px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .analytics-header {
    display: flex;
    align-items: center;
    min-height: var(--header-row-height);
  }

  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .reset-confirm-group {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .btn-sm {
    padding: 6px 11px;
    font-size: 12px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .btn-danger {
    background: var(--danger-soft);
    border-color: var(--danger-border);
    color: var(--danger-ink);
  }

  .analytics-footer { display: flex; align-items: center; justify-content: space-between; gap: 16px; flex-wrap: wrap; padding: 14px 0 2px; border-top: 1px solid var(--border-subtle); }
  .history-meta, .reset-description, .reset-error { margin: 0; font-size: 11.5px; line-height: 1.5; color: var(--text-muted); }
  .reset-description { margin-top: 3px; }
  .reset-error { color: var(--danger-ink); margin-top: 6px; }

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .kpi-card {
    padding: 14px 16px;
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: 5px;
    background: var(--tool-ready-bg);
    border: 1px solid transparent;
  }

  .insights-strip {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
  }

  .insight-tile {
    padding: 11px 14px;
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: 3px;
    background: var(--surface-card-muted);
    border: 1px solid transparent;
  }

  .insight-label {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .insight-value {
    font-size: 16px;
    line-height: 1.25;
    font-weight: 700;
    color: var(--text-primary);
  }

  .insight-meta {
    font-size: 11px;
    line-height: 1.3;
    color: var(--text-secondary);
  }

  .kpi-label {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .kpi-value {
    font-size: 23px;
    line-height: 1.15;
    font-weight: 700;
    color: var(--text-primary);
  }

  .kpi-split {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .kpi-pill {
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    font-size: 11px;
    font-weight: 600;
    background: var(--warning-soft);
    color: var(--warning-ink);
  }

  .kpi-pill.good {
    background: var(--success-soft);
    color: var(--success-ink);
  }

  .kpi-meta {
    font-size: 11.5px;
    line-height: 1.35;
    color: var(--text-secondary);
  }

  .charts-main-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) minmax(300px, 1fr);
    gap: 10px;
  }

  .charts-bottom-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .chart-card {
    padding: 15px 16px;
    border-radius: var(--radius-lg);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .card-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
    color: var(--text-primary);
  }

  .card-sub {
    margin: 2px 0 0;
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .chart-controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .range-segmented,
  .metric-segmented {
    padding: 3px;
  }

  .range-segmented :global(.seg-btn),
  .metric-segmented :global(.seg-btn) {
    height: 24px;
    padding: 0 9px;
    font-size: 11.5px;
  }

  .svg-wrap {
    width: 100%;
    min-height: 165px;
  }

  .timeline-svg {
    width: 100%;
    height: auto;
    max-height: 235px;
    display: block;
    overflow: visible;
  }

  .axis-text {
    font-size: 10.5px;
    fill: var(--text-muted);
  }

  .axis-active {
    fill: var(--text-primary);
    font-weight: 650;
  }

  .donut-layout {
    display: flex;
    align-items: center;
    gap: 18px;
    flex-wrap: wrap;
    flex: 1;
  }

  .donut-svg-box {
    position: relative;
    width: 212px;
    height: 212px;
    flex-shrink: 0;
  }

  .donut-svg {
    width: 100%;
    height: 100%;
    display: block;
  }

  .donut-segment {
    transition: opacity 180ms var(--ease-standard), filter 180ms var(--ease-standard);
    cursor: pointer;
  }

  .donut-segment.focused { filter: brightness(1.12); }

  .donut-center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    pointer-events: none;
    text-align: center;
  }

  .donut-center strong {
    font-size: 25px;
    line-height: 1.1;
    color: var(--text-primary);
  }

  .donut-center span {
    font-size: 11px;
    color: var(--text-muted);
    max-width: 78px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .donut-legend {
    list-style: none;
    margin: 0;
    padding: 0;
    flex: 1;
    min-width: 150px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .donut-legend li {
    display: grid;
    grid-template-columns: 10px 1fr auto auto;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border-radius: var(--radius-xs);
    font-size: 12px;
    cursor: pointer;
    transition: background-color 200ms var(--ease-standard);
  }

  .donut-legend li:hover,
  .donut-legend li.focused {
    background: var(--surface-hover);
  }

  .legend-dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .legend-name {
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .legend-val {
    font-weight: 650;
    color: var(--text-primary);
  }

  .legend-pct {
    color: var(--text-muted);
    min-width: 32px;
    text-align: right;
  }

  .empty-chart-box,
  .empty-block {
    flex: 1;
    min-height: 145px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 10px;
    padding: 16px;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text-muted);
    background: var(--surface-card-muted);
    border-radius: var(--radius-md);
    border: 1px dashed var(--border-subtle);
  }

  .empty-ring {
    width: 68px;
    height: 68px;
    opacity: 0.7;
  }

  .empty-chart-box p {
    margin: 0;
    max-width: 260px;
  }

  .bars-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .bar-row {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .bar-meta {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
  }

  .bar-icon {
    display: inline-flex;
    align-items: center;
  }

  .bar-title {
    color: var(--text-primary);
    font-weight: 550;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar-count {
    font-weight: 650;
    color: var(--text-primary);
  }

  .bar-count small {
    font-weight: 400;
    color: var(--text-muted);
  }

  .bar-track {
    height: 7px;
    border-radius: var(--radius-pill);
    background: color-mix(in srgb, var(--surface-elevated) 68%, transparent);
    overflow: hidden;
  }

  .bar-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    transition: width 340ms var(--ease-standard);
  }

  .quality-stack {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .sub-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sub-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .stacked-track {
    height: 11px;
    border-radius: var(--radius-pill);
    background: color-mix(in srgb, var(--surface-elevated) 68%, transparent);
    overflow: hidden;
    display: flex;
    gap: 2px;
  }

  .stacked-seg {
    height: 100%;
    transition: width 320ms var(--ease-standard);
  }

  .stacked-empty {
    width: 100%;
    height: 100%;
    background: var(--border-subtle);
    opacity: 0.45;
  }

  .mod-pills {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .mod-pill {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface-elevated);
    border: 1px solid transparent;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .mod-pill strong {
    margin-left: auto;
    color: var(--text-primary);
  }

  .reliability-note {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    font-size: 11.5px;
    color: var(--text-muted);
    padding-top: 2px;
  }

  .reliability-note strong {
    color: var(--text-primary);
  }

  @container analytics (max-width: 980px) {
    .kpi-grid,
    .insights-strip {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .charts-main-grid,
    .charts-bottom-grid {
      grid-template-columns: 1fr;
    }
  }

  @container analytics (max-width: 600px) {
    .kpi-grid,
    .insights-strip {
      grid-template-columns: 1fr;
    }

    .donut-layout {
      flex-direction: column;
      align-items: center;
    }

    .donut-legend {
      width: 100%;
    }

    .mod-pills {
      grid-template-columns: 1fr;
    }

  }

  @media (prefers-reduced-motion: reduce) { .donut-segment { transition: none; } }
</style>
