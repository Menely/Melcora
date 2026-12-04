<script lang="ts">
  import SvgIcon from "../components/SvgIcon.svelte";
  import { categoryAccent, formatTicksAsDuration } from "../lib/icons";
  import type { DailyActivityPoint, StatisticsData, ToolDefinition } from "../lib/types";

  type MetricMode = "files" | "launches" | "minutes";

  let {
    statistics,
    tools = [],
    onRefresh = () => {},
    onReset = async () => {},
  }: {
    statistics: StatisticsData;
    tools?: ToolDefinition[];
    onRefresh?: () => void;
    onReset?: () => Promise<void> | void;
  } = $props();

  let chartMetric = $state<MetricMode>("files");
  let hoveredDayIndex = $state<number | null>(null);
  let hoveredCategoryKey = $state<string | null>(null);
  let confirmReset = $state(false);
  let resetting = $state(false);

  const CATEGORY_META: Record<string, { label: string; color: string }> = {
    Video: { label: "Видео", color: "var(--cat-video, #aba0d4)" },
    Audio: { label: "Аудио", color: "var(--cat-audio, #7fb4b6)" },
    Images: { label: "Изображения", color: "var(--cat-images, #c9b086)" },
    Documents: { label: "Документы", color: "var(--cat-documents, #7fae98)" },
    Subtitles: { label: "Субтитры", color: "var(--cat-general, #88a3cc)" },
    Other: { label: "Прочее", color: "var(--text-muted)" },
  };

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
    if (!iso) return "текущей сессии";
    const parts = iso.split("-");
    if (parts.length !== 3) return iso;
    return `${parts[2]}.${parts[1]}.${parts[0]}`;
  }

  function formatBytes(bytes: number): string {
    if (!bytes || bytes <= 0) return "0 Б";
    const units = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    let value = bytes;
    let idx = 0;
    while (value >= 1024 && idx < units.length - 1) {
      value /= 1024;
      idx += 1;
    }
    return idx === 0 ? `${Math.round(value)} ${units[idx]}` : `${value.toFixed(value >= 100 ? 0 : 1)} ${units[idx]}`;
  }

  function formatSecondsCompact(seconds: number): string {
    if (!seconds || seconds <= 0) return "0 мин";
    const h = Math.floor(seconds / 3600);
    const m = Math.floor((seconds % 3600) / 60);
    if (h > 0) return `${h} ч ${m} мин`;
    if (m > 0) return `${m} мин`;
    return `${seconds} с`;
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

  // Непрерывная шкала последних 14 дней UTC для честного отображения динамики
  let timeline14 = $derived.by(() => {
    const byDate = new Map<string, DailyActivityPoint>();
    for (const item of statistics.DailyActivity ?? []) {
      byDate.set(item.Date, item);
    }
    const today = new Date();
    const out: DailyActivityPoint[] = [];
    for (let offset = 13; offset >= 0; offset -= 1) {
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

  function metricValue(day: DailyActivityPoint, mode: MetricMode): number {
    if (mode === "files") return day.Files;
    if (mode === "launches") return day.Launches;
    return Math.round((day.Seconds / 60) * 10) / 10;
  }

  let metricSeries = $derived(timeline14.map((d) => metricValue(d, chartMetric)));
  let chartMax = $derived(Math.max(1, ...metricSeries));
  let hasTimelineActivity = $derived(metricSeries.some((v) => v > 0));

  // Координаты SVG-графика 620x190
  const CHART_W = 620;
  const CHART_H = 190;
  const PAD_L = 34;
  const PAD_R = 14;
  const PAD_T = 16;
  const PAD_B = 26;
  const PLOT_W = CHART_W - PAD_L - PAD_R;
  const PLOT_H = CHART_H - PAD_T - PAD_B;

  let barGeometry = $derived.by(() => {
    const slotW = PLOT_W / 14;
    const barW = Math.min(24, slotW * 0.56);
    return timeline14.map((day, idx) => {
      const val = metricSeries[idx];
      const ratio = chartMax > 0 ? val / chartMax : 0;
      const barH = val > 0 ? Math.max(4, ratio * PLOT_H) : 2;
      const x = PAD_L + idx * slotW + (slotW - barW) / 2;
      const cx = PAD_L + idx * slotW + slotW / 2;
      const y = PAD_T + PLOT_H - barH;
      const lineY = PAD_T + PLOT_H - ratio * PLOT_H;
      return { day, idx, val, x, cx, y, lineY, barW, barH };
    });
  });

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

  // Распределение по категориям медиафайлов для кольцевой диаграммы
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
    const radius = 52;
    const circumference = 2 * Math.PI * radius;
    let offset = 0;
    return entries.map(([key, count]) => {
      const meta = CATEGORY_META[key] ?? { label: key, color: "var(--accent)" };
      const ratio = total > 0 ? count / total : 0;
      const dash = ratio * circumference;
      const item = {
        key,
        label: meta.label,
        color: meta.color,
        count,
        percent: Math.round(ratio * 100),
        dash,
        gap: circumference - dash,
        offset,
      };
      offset += dash;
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

  // Рейтинг модулей по ToolLaunchesByTag
  let toolUsageItems = $derived.by(() => {
    const map = statistics.ToolLaunchesByTag ?? {};
    const rows = Object.entries(map)
      .filter(([, count]) => count > 0)
      .map(([tag, count]) => {
        const def = tools.find((t) => t.tag.toLowerCase() === tag.toLowerCase());
        return {
          tag,
          title: def?.title ?? tag,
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

  // Разбивка по основным операциям (Конвертер / Экстрактор / Загрузчик)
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
          label: "Конвертер",
          count: conv,
          pct: total > 0 ? Math.round((conv / total) * 100) : 0,
          color: "var(--cat-general, #88a3cc)",
        },
        {
          id: "extractor",
          label: "Экстрактор",
          count: ext,
          pct: total > 0 ? Math.round((ext / total) * 100) : 0,
          color: "var(--cat-video, #aba0d4)",
        },
        {
          id: "downloader",
          label: "Загрузчик",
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
    try {
      await onReset();
      confirmReset = false;
    } finally {
      resetting = false;
    }
  }
</script>

<div class="analytics-shell">
  <!-- Заголовок и быстрые действия -->
  <header class="analytics-header panel">
    <div class="header-title-block">
      <span class="header-badge" aria-hidden="true">
        <SvgIcon name="Analytics" size={20} strokeWidth={2.2} />
      </span>
      <div class="header-text">
        <h1>Аналитика и статистика</h1>
        <p class="header-sub tabular">
          Сбор с {formatHumanDate(statistics.FirstSeenDate)} · Сессий: {statistics.SessionCount}
        </p>
      </div>
    </div>

    <div class="header-actions">
      <button type="button" class="btn btn-sm" onclick={onRefresh}>
        <SvgIcon name="Reset" size={14} strokeWidth={2} />
        <span>Обновить</span>
      </button>

      {#if confirmReset}
        <div class="reset-confirm-group">
          <button
            type="button"
            class="btn btn-sm btn-danger"
            disabled={resetting}
            onclick={handleConfirmReset}
          >
            {resetting ? "Сброс..." : "Подтвердить сброс"}
          </button>
          <button
            type="button"
            class="btn btn-sm"
            disabled={resetting}
            onclick={() => (confirmReset = false)}
          >
            Отмена
          </button>
        </div>
      {:else}
        <button
          type="button"
          class="btn btn-icon"
          title="Сбросить статистику"
          aria-label="Сбросить статистику"
          onclick={() => (confirmReset = true)}
        >
          <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
        </button>
      {/if}
    </div>
  </header>

  <!-- Ключевые показатели (KPI) -->
  <section class="kpi-grid tabular" aria-label="Ключевые показатели">
    <article class="kpi-card panel">
      <span class="kpi-label">Обработано файлов</span>
      <strong class="kpi-value">{statistics.TotalProcessedFiles}</strong>
      <span class="kpi-meta">
        Конвертер: {statistics.TotalConversions} · Экстрактор: {statistics.TotalExtractions} · Загрузки: {statistics.TotalDownloads}
      </span>
    </article>

    <article class="kpi-card panel">
      <span class="kpi-label">Открытий инструментов</span>
      <strong class="kpi-value">{statistics.TotalToolLaunches}</strong>
      <span class="kpi-meta">
        В среднем {avgLaunchesPerSession} за сессию · Сессий: {statistics.SessionCount}
      </span>
    </article>

    <article class="kpi-card panel">
      <span class="kpi-label">Объём и успешность</span>
      <div class="kpi-split">
        <strong class="kpi-value">{formatBytes(statistics.TotalProcessedBytes)}</strong>
        {#if successRatePercent !== null}
          <span class="kpi-pill" class:good={successRatePercent >= 90}>
            {successRatePercent}% успешно
          </span>
        {/if}
      </div>
      <span class="kpi-meta">
        {#if totalTrackedJobs > 0}
          Успешно {statistics.TotalSuccessJobs} из {totalTrackedJobs} задач
        {:else}
          Объём готовых файлов появится после обработки
        {/if}
      </span>
    </article>

    <article class="kpi-card panel">
      <span class="kpi-label">Время в приложении</span>
      <strong class="kpi-value">{formatTicksAsDuration(statistics.TotalTimeInAppTicks)}</strong>
      <span class="kpi-meta">
        Средняя сессия: {formatSecondsCompact(avgSessionSeconds)}
      </span>
    </article>
  </section>

  <!-- Основной ряд графиков: 14-дневная активность + типы медиафайлов -->
  <section class="charts-main-grid">
    <article class="chart-card panel timeline-card">
      <div class="card-head">
        <div>
          <h2>Активность за 14 дней</h2>
          <p class="card-sub">
            {#if activeDayInfo}
              <span class="tabular">
                {formatShortDate(activeDayInfo.day.Date)} — файлов: {activeDayInfo.day.Files}, запусков: {activeDayInfo.day.Launches}, время: {formatSecondsCompact(activeDayInfo.day.Seconds)}
              </span>
            {:else}
              Посуточная динамика работы (UTC) · наведите на столбец
            {/if}
          </p>
        </div>

        <div class="metric-switch" role="tablist" aria-label="Показатель графика">
          <button
            type="button"
            class="switch-btn"
            class:active={chartMetric === "files"}
            onclick={() => (chartMetric = "files")}
          >
            Файлы
          </button>
          <button
            type="button"
            class="switch-btn"
            class:active={chartMetric === "launches"}
            onclick={() => (chartMetric = "launches")}
          >
            Запуски
          </button>
          <button
            type="button"
            class="switch-btn"
            class:active={chartMetric === "minutes"}
            onclick={() => (chartMetric = "minutes")}
          >
            Минуты
          </button>
        </div>
      </div>

      <div class="svg-wrap">
        <svg
          class="timeline-svg"
          viewBox="0 0 {CHART_W} {CHART_H}"
          role="img"
          aria-label="График активности за 14 дней"
        >
          <defs>
            <linearGradient id="melcoraAreaGrad" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stop-color="var(--accent)" stop-opacity="0.26" />
              <stop offset="100%" stop-color="var(--accent)" stop-opacity="0.01" />
            </linearGradient>
          </defs>

          <!-- Горизонтальная сетка и подписи Y -->
          {#each [0, 0.5, 1] as step}
            {@const gridY = PAD_T + PLOT_H * (1 - step)}
            {@const labelVal = Math.round(chartMax * step)}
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

          <!-- Заливка и линия тренда -->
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

          <!-- Столбцы по дням -->
          {#each barGeometry as item (item.day.Date)}
            {@const isHovered = hoveredDayIndex === item.idx}
            <g
              role="presentation"
              onmouseenter={() => (hoveredDayIndex = item.idx)}
              onmouseleave={() => (hoveredDayIndex = null)}
            >
              <!-- Невидимая широкая зона для удобного наведения -->
              <rect
                x={item.cx - 18}
                y={PAD_T}
                width="36"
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
              {#if item.idx % 2 === 0 || item.idx === 13 || isHovered}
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

    <!-- Кольцевая диаграмма типов медиафайлов -->
    <article class="chart-card panel donut-card">
      <div class="card-head">
        <div>
          <h2>Типы медиафайлов</h2>
          <p class="card-sub">Распределение по категориям обработки</p>
        </div>
      </div>

      {#if categoryItems.length > 0}
        <div class="donut-layout">
          <div class="donut-svg-box">
            <svg viewBox="0 0 152 152" class="donut-svg" role="img" aria-label="Диаграмма типов медиа">
              <circle
                cx="76"
                cy="76"
                r="52"
                fill="none"
                stroke="var(--border-subtle)"
                stroke-width="18"
              />
              {#each categoryItems as seg (seg.key)}
                {@const isFocused = hoveredCategoryKey === seg.key}
                <circle
                  cx="76"
                  cy="76"
                  r="52"
                  fill="none"
                  stroke={seg.color}
                  stroke-width={isFocused ? 21 : 18}
                  stroke-dasharray="{seg.dash} {seg.gap}"
                  stroke-dashoffset={-seg.offset}
                  transform="rotate(-90 76 76)"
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
              <span>{activeCategoryItem ? activeCategoryItem.label : "всего"}</span>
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
          <p>Категории появятся после конвертации, извлечения дорожек или скачивания файлов.</p>
        </div>
      {/if}
    </article>
  </section>

  <!-- Нижний ряд: популярные инструменты + модули и надёжность -->
  <section class="charts-bottom-grid">
    <article class="chart-card panel">
      <div class="card-head">
        <div>
          <h2>Популярные инструменты</h2>
          <p class="card-sub">Частота открытий модулей в текущей истории</p>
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
          Открывайте инструменты на главной или в боковом меню, чтобы сформировать рейтинг модулей.
        </div>
      {/if}
    </article>

    <article class="chart-card panel">
      <div class="card-head">
        <div>
          <h2>Модули и качество обработки</h2>
          <p class="card-sub">Доля рабочих движков и статистика завершения</p>
        </div>
      </div>

      <div class="quality-stack">
        <div class="sub-section">
          <div class="sub-head tabular">
            <span>Обработка по модулям</span>
            <span>Всего: {moduleBreakdown.total}</span>
          </div>
          <div class="stacked-track" role="img" aria-label="Распределение по модулям">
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
            <span>Надёжность задач</span>
            <span>
              {#if totalTrackedJobs > 0}
                Успех: {statistics.TotalSuccessJobs} · Ошибки: {statistics.TotalFailedJobs}
              {:else}
                Нет завершённых задач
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
              Средний размер выхода:
              <strong>
                {statistics.TotalConversions > 0 && statistics.TotalProcessedBytes > 0
                  ? formatBytes(statistics.TotalProcessedBytes / statistics.TotalConversions)
                  : "—"}
              </strong>
            </span>
            <span>
              Среднее в день (акт.):
              <strong>
                {statistics.DailyActivity.length > 0
                  ? Math.round(
                      statistics.DailyActivity.reduce((s, d) => s + d.Files, 0) /
                        statistics.DailyActivity.length,
                    )
                  : 0} ф.
              </strong>
            </span>
          </div>
        </div>
      </div>
    </article>
  </section>
</div>

<style>
  .analytics-shell {
    height: 100%;
    overflow-y: auto;
    padding: 12px 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .analytics-header {
    padding: 14px 18px;
    border-radius: var(--radius-lg);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .header-title-block {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .header-badge {
    width: 38px;
    height: 38px;
    border-radius: var(--radius-md);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background: var(--accent-soft);
    color: var(--accent-ink);
    border: 1px solid var(--accent-border);
  }

  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 700;
    color: var(--text-primary);
  }

  .header-sub {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .header-actions,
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

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(190px, 1fr));
    gap: 10px;
  }

  .kpi-card {
    padding: 13px 15px;
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: 5px;
    background: var(--tool-ready-bg);
    border: 1px solid var(--border-subtle);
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
    grid-template-columns: minmax(0, 1.45fr) minmax(300px, 1fr);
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

  .metric-switch {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    gap: 2px;
  }

  .switch-btn {
    padding: 4px 9px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--text-secondary);
    transition: background-color 200ms var(--ease-standard), color 200ms var(--ease-standard);
  }

  .switch-btn:hover {
    color: var(--text-primary);
  }

  .switch-btn.active {
    background: var(--accent);
    color: var(--accent-text);
    font-weight: 650;
  }

  .svg-wrap {
    width: 100%;
    min-height: 185px;
  }

  .timeline-svg {
    width: 100%;
    height: auto;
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
    width: 152px;
    height: 152px;
    flex-shrink: 0;
  }

  .donut-svg {
    width: 100%;
    height: 100%;
    display: block;
  }

  .donut-segment {
    transition: stroke-width 220ms var(--ease-standard), opacity 220ms var(--ease-standard);
    cursor: pointer;
  }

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
    font-size: 20px;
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
    background: var(--surface-input);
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
    background: var(--surface-input);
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
    padding: 6px 9px;
    border-radius: var(--radius-sm);
    background: var(--tool-ready-bg);
    border: 1px solid var(--border-subtle);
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

  @media (max-width: 1060px) {
    .kpi-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .charts-main-grid,
    .charts-bottom-grid {
      grid-template-columns: 1fr;
    }
  }
</style>
