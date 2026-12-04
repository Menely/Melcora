<script module lang="ts">
  let brandInstanceCounter = 0;
</script>

<script lang="ts">
  /**
   * Фирменная векторная айдентика Melcora (точные исходники из `assets/`):
   * - `mark` — самостоятельный логотип-волна (`assets/melcora-mark.svg`, `viewBox="0 0 1036.31 731.08"`);
   * - `wordmark` — полное написание «Melcora» (`assets/melcora-wordmark.svg`, `viewBox="0 0 3938.52 733.03"`),
   *   где первая буква-волна фирменного цвета `#FF5126`, а буквы `elcora` адаптируются к теме через `currentColor`.
   */

  let {
    variant = "mark",
    height = 24,
    label,
    animateDraw = false,
    paused = false,
    className = "",
  }: {
    variant?: "mark" | "wordmark";
    height?: number;
    label?: string;
    animateDraw?: boolean;
    paused?: boolean;
    className?: string;
  } = $props();

  brandInstanceCounter += 1;
  const uid = `melcora-brand-${brandInstanceCounter}`;
  const clipId = `${uid}-clip`;
  const waveBlurId = `${uid}-wave-blur`;
  const sheenBlurId = `${uid}-sheen-blur`;
  const revealMaskId = `${uid}-reveal-mask`;
  const sheenGradId = `${uid}-sheen-grad`;

  const MARK_PATH =
    "M324.32,486.6l-69.9,131.12c-16.4,30.76-34.84,58.82-60.23,82.01-41.45,37.85-102.25,42.47-145.03,5.73-21.33-18.32-34.2-43.15-41.37-70.62-23.67-90.78,14.9-244.6,54.28-334.98,31.25-71.73,91.42-143.67,165.82-165.92,53.03-15.86,106.98-1.09,147.94,34.82l43.76,44.1,60.83,68.52c21.82,24.58,60.28,32.36,87.41,11.73,9.6-7.3,21.9-18.72,28.81-28.41l75.03-105.23C721.7,89.3,791.89,10.56,879,1.23c67.07-7.18,126.14,32.15,146.1,95.23,12.96,40.96,12.15,81.9,7.77,125.03l-21.32,210.36-19.68,163.42c-3.42,28.37-14.5,56.09-27.76,80.19-17.66,32.1-48.88,51.11-80.79,54.48-37.75,3.99-73.57-8.94-97.79-37.89-16.75-20.03-31.26-43.1-40.85-67.58l-45.98-117.32c-5.46-13.92-21.69-33.39-39.59-29.37-23.49,5.28-44.78,24.39-62.86,40.36l-37.95,33.51c-13.31,11.75-26.48,20.63-43.55,20.17-16.49-.45-28.83-9.76-41.86-21.97l-26.15-24.53-50.51-48.22c-20.02-19.11-57.15-18.2-71.92,9.49Z";

  const WORDMARK_MARK_PATH =
    "M329.31,487.24l-69.9,131.12c-16.4,30.76-34.84,58.82-60.23,82.01-41.45,37.85-102.25,42.47-145.03,5.73-21.33-18.32-34.2-43.15-41.37-70.62-23.67-90.78,14.9-244.6,54.28-334.98,31.25-71.73,91.42-143.67,165.82-165.92,53.03-15.86,106.98-1.09,147.94,34.82l43.76,44.1,60.83,68.52c21.82,24.58,60.28,32.36,87.41,11.73,9.6-7.3,21.9-18.72,28.81-28.41l75.03-105.23C726.7,89.94,796.89,11.21,884,1.88c67.07-7.18,126.14,32.15,146.1,95.23,12.96,40.96,12.15,81.9,7.77,125.03l-21.32,210.36-19.68,163.42c-3.42,28.37-14.5,56.09-27.76,80.19-17.66,32.1-48.88,51.11-80.79,54.48-37.75,3.99-73.57-8.94-97.79-37.89-16.75-20.03-31.26-43.1-40.85-67.58l-45.98-117.32c-5.46-13.92-21.69-33.39-39.59-29.37-23.49,5.28-44.78,24.39-62.86,40.36l-37.95,33.51c-13.31,11.75-26.48,20.63-43.55,20.17-16.49-.45-28.83-9.76-41.86-21.97l-26.15-24.53-50.51-48.22c-20.02-19.11-57.15-18.2-71.92,9.49Z";

  // Отдельные векторные контуры для каждой буквы (включая 'l'), чтобы они рисовали синхронный контур.
  const WORDMARK_TEXT_PATHS = [
    "M2985.7,469.72c-16.62,188.54-191.51,292.64-372.26,254.43-128.12-27.08-216.81-135.6-222.12-266.4-3.67-90.47,31.48-176.39,102.94-234.21,97.92-79.23,238.39-89.31,348.53-28.2,99.3,55.09,152.75,162.81,142.91,274.37ZM2821.36,445.77c0-73.33-59.47-132.78-132.84-132.78s-132.84,59.45-132.84,132.78,59.47,132.78,132.84,132.78,132.84-59.45,132.84-132.78Z",
    "M1601.74,627.62c-96.15,102.36-251.79,132.9-378.55,73.89-105.56-49.14-166.55-154.93-160.3-270.33,3.33-61.51,24.57-117.92,63.59-165.64,109.84-134.32,335.77-142.87,448.83-8.64,15.62,18.54,28.33,38.73,38.25,60.2,16.51,35.72,24.63,74.74,24.81,114.09l.31,67.6-411.42.32c18.26,62.26,80.18,96.57,143.31,93.5,50.23-2.45,95.73-21.24,135.39-56.29l95.79,91.3ZM1483.06,389.53c-7.08-36.41-29.31-58.2-57.11-76.13-52.87-30.93-122.12-22.07-165.91,20.74-15.76,15.41-28.14,30.01-31.7,55.42l254.72-.02Z",
    "M1674.29,1.03h171.29v716.16h-171.29Z",
    "M2316.03,533.25l84.62,104.39c-26.48,23.52-51.6,45.46-83.43,60.92-86.28,41.91-187.03,44.09-274.91,3.9-92.8-42.44-152.22-134.18-158.28-235.49-5.48-91.52,28.47-177.78,98.69-236.6,119.94-100.47,310.46-93.98,416.71,24.87l-82.93,105.98c-75.04-56.5-174.79-72.37-235.23-1.69-34.57,40.42-42.36,95.38-20.03,144.18,20.18,44.09,65.05,74.12,118,76.34,48.93,2.05,94.48-15.08,136.79-46.8Z",
    "M3932.6,716.97h-133.52l-18.51-43.09c-69.69,54.16-150.9,70.47-237.4,47.06-68.32-18.49-132.88-71.95-167.52-144.5-45.91-96.13-39.17-206.41,20.07-295.83,52.14-78.71,139.75-121.24,232.99-120.47,56.99.47,107.29,15.57,154.5,52.89l44.63-45.08,105.15-.15-.38,549.16ZM3770.86,445.64c0-74.44-59-134.78-131.79-134.78s-131.79,60.34-131.79,134.78,59,134.78,131.79,134.78,131.79-60.34,131.79-134.78Z",
    "M3180.52,393.81l-.46,323.11-156.09.27,1.17-334.55c.23-66.53,31.42-124.83,78.4-168.07,89.63-72.6,195.18-61.44,304.21-30.56l-91.5,127.79c-14.58-2.58-27.91-3.82-41.25-3.88-23.52-.1-46.61,7.52-64.51,22.82-17.84,15.26-29.93,36.74-29.97,63.07Z",
  ];
  let drawCompleted = $state(false);
  let showDrawLayers = $derived(animateDraw && !drawCompleted);

  $effect(() => {
    if (!animateDraw || drawCompleted || paused) return;
    if (
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    ) {
      drawCompleted = true;
      return;
    }
    const timer = window.setTimeout(() => {
      drawCompleted = true;
    }, 2100);
    return () => window.clearTimeout(timer);
  });
</script>

{#if variant === "wordmark"}
  <svg
    class={["brand-svg", showDrawLayers && "animate-draw", paused && "paused", className]}
    style="height: {height}px; width: auto;"
    viewBox="0 0 3938.52 733.03"
    fill="none"
    shape-rendering="geometricPrecision"
    role={label ? "img" : undefined}
    aria-label={label}
    aria-hidden={label ? undefined : true}
  >
    {#if showDrawLayers}
      <defs>
        <!-- Обрезка только для временного контура и блика; сама заливка остаётся чистым вектором без clipPath -->
        <clipPath id={clipId}>
          {#each WORDMARK_TEXT_PATHS as d}
            <path {d} />
          {/each}
          <path d={WORDMARK_MARK_PATH} />
        </clipPath>

        <!-- Мягкое растушёванное размытие края для плавной волновой кривой и блика -->
        <filter
          id={waveBlurId}
          filterUnits="userSpaceOnUse"
          x="-750"
          y="750"
          width="5500"
          height="2400"
        >
          <feGaussianBlur stdDeviation="34" />
        </filter>
        <filter
          id={sheenBlurId}
          filterUnits="userSpaceOnUse"
          x="-2250"
          y="-320"
          width="2050"
          height="1400"
        >
          <feGaussianBlur stdDeviation="38" />
        </filter>

        <!-- Органичная S-образная волна вместо прямой полосы для плавного заполнения цветом -->
        <mask id={revealMaskId} maskUnits="userSpaceOnUse" x="-300" y="-200" width="4600" height="1200">
          <g class="reveal-wave">
            <path
              d="M -550,1080 C 180,950 920,1290 1680,1270 C 2420,1250 2960,970 3640,1040 C 4020,1080 4300,1170 4550,1130 L 4550,2850 L -550,2850 Z"
              fill="#ffffff"
              filter="url(#{waveBlurId})"
            />
          </g>
        </mask>

        <!-- Мягкий световой градиент для изогнутой волны блика -->
        <linearGradient id={sheenGradId} x1="0" y1="0.1" x2="1" y2="0.25">
          <stop offset="0%" stop-color="#ffffff" stop-opacity="0" />
          <stop offset="30%" stop-color="#ffffff" stop-opacity="0.16" />
          <stop offset="50%" stop-color="#ffffff" stop-opacity="0.40" />
          <stop offset="70%" stop-color="#ffffff" stop-opacity="0.16" />
          <stop offset="100%" stop-color="#ffffff" stop-opacity="0" />
        </linearGradient>
      </defs>

      <!-- Слой проявления заливки без clipPath, чтобы Skia не отключала сглаживание краёв букв -->
      <g mask="url(#{revealMaskId})">
        <g fill="currentColor">
          {#each WORDMARK_TEXT_PATHS as d}
            <path {d} />
          {/each}
        </g>
        <path fill="#FF5126" d={WORDMARK_MARK_PATH} />
      </g>

      <g clip-path="url(#{clipId})">
        <!-- Изогнутая волна света поверх букв в момент окрашивания -->
        <g class="sheen-beam" onanimationend={() => (drawCompleted = true)}>
          <path
            d="M -820,-160 C -420,160 -1160,520 -680,900 L -1580,900 C -2060,520 -1320,160 -1720,-160 Z"
            fill="url(#{sheenGradId})"
            filter="url(#{sheenBlurId})"
          />
        </g>

        <!-- Точный внутренний контур: внешняя половина обрезана clipPath, размер букв остаётся 1:1 -->
        <g fill="none" stroke="currentColor">
          {#each WORDMARK_TEXT_PATHS as d}
            <path {d} class="draw-letter" pathLength="100" />
          {/each}
        </g>
        <path
          fill="none"
          stroke="#FF5126"
          d={WORDMARK_MARK_PATH}
          class="draw-letter"
          pathLength="100"
        />
      </g>
    {:else}
      <g fill="currentColor">
        {#each WORDMARK_TEXT_PATHS as d}
          <path {d} />
        {/each}
      </g>
      <path fill="#FF5126" d={WORDMARK_MARK_PATH} />
    {/if}
  </svg>
{:else}
  <svg
    class={["brand-svg", className]}
    style="height: {height}px; width: auto;"
    viewBox="0 0 1036.31 731.08"
    fill="none"
    shape-rendering="geometricPrecision"
    role={label ? "img" : undefined}
    aria-label={label}
    aria-hidden={label ? undefined : true}
  >
    <path fill="#FF5126" d={MARK_PATH} />
  </svg>
{/if}

<style>
  .brand-svg {
    display: block;
    flex-shrink: 0;
  }

  .animate-draw .draw-letter {
    stroke-width: 24;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 102;
    stroke-dashoffset: 102;
    stroke-opacity: 0;
    animation: melcora-stroke-draw 1850ms cubic-bezier(0.22, 0.78, 0.26, 1) 80ms forwards;
  }

  .animate-draw .reveal-wave {
    transform: translate(-220px, 0);
    animation: melcora-color-rise 1040ms cubic-bezier(0.22, 1, 0.36, 1) 660ms forwards;
  }

  .animate-draw .sheen-beam {
    opacity: 0;
    transform: translateX(0);
    animation: melcora-sheen-sweep 1160ms cubic-bezier(0.22, 1, 0.36, 1) 800ms forwards;
  }

  .animate-draw.paused .draw-letter,
  .animate-draw.paused .reveal-wave,
  .animate-draw.paused .sheen-beam {
    animation-play-state: paused;
  }

  @keyframes melcora-stroke-draw {
    0% {
      stroke-dashoffset: 102;
      stroke-opacity: 0;
    }
    10% {
      stroke-opacity: 0.96;
    }
    72% {
      stroke-dashoffset: 0;
      stroke-opacity: 0.9;
    }
    100% {
      stroke-dashoffset: 0;
      stroke-opacity: 0;
    }
  }

  @keyframes melcora-color-rise {
    from {
      transform: translate(-220px, 0);
    }
    to {
      transform: translate(220px, -1500px);
    }
  }

  @keyframes melcora-sheen-sweep {
    0% {
      opacity: 0;
      transform: translateX(0);
    }
    24% {
      opacity: 0.92;
    }
    76% {
      opacity: 0.7;
    }
    100% {
      opacity: 0;
      transform: translateX(6250px);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .animate-draw .draw-letter {
      animation: none;
      stroke-dashoffset: 0;
      stroke-opacity: 0;
    }

    .animate-draw .reveal-wave {
      animation: none;
      transform: translate(220px, -1500px);
    }

    .animate-draw .sheen-beam {
      animation: none;
      opacity: 0;
    }
  }
</style>
