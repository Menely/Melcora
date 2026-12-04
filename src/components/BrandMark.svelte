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
  const markClipId = `${uid}-mark-clip`;
  const textClipId = `${uid}-text-clip`;
  const coralTideGradId = `${uid}-coral-tide-grad`;
  const sparkGradId = `${uid}-spark-grad`;
  const sheenGradId = `${uid}-sheen-grad`;

  // Каскад задержек лёгкой прорисовки контура для букв `elcora`: [o, e, l, c, a, r].
  const WORDMARK_LETTER_DELAYS_MS = [165, 65, 95, 130, 215, 190];

  // Волна-прилив для кораллового импульса (гребни y=20..185, тело до y=1260, скользит влево).
  const CORAL_WAVE_PATH =
    "M -400,115 C -80,10 240,200 560,95 C 880,-10 1200,205 1520,90 C 1840,-15 2160,195 2480,100 C 2800,5 3120,200 3440,85 C 3760,-15 4080,205 4400,95 C 4720,-5 5040,195 5360,90 C 5680,-10 6000,200 6320,95 C 6520,30 6680,65 6800,115 L 6800,1260 L -400,1260 Z";

  // Контр-волна основной заливки (другой шаг гребней y=20..190, тело до y=1280, скользит вправо).
  const REVEAL_WAVE_PATH =
    "M -400,120 C -40,210 320,-5 680,105 C 1040,215 1400,-10 1760,100 C 2120,210 2480,0 2840,110 C 3200,220 3560,-10 3920,95 C 4280,205 4640,-5 5000,110 C 5360,215 5720,0 6080,105 C 6380,190 6620,60 6800,120 L 6800,1280 L -400,1280 Z";

  // Плавные восходящие капли света внутри букв.
  const RISE_SPARKS = [
    { cx: 480, r: 68, delayMs: 160, durMs: 880, driftX: "32px" },
    { cx: 1380, r: 56, delayMs: 240, durMs: 840, driftX: "-26px" },
    { cx: 1760, r: 62, delayMs: 300, durMs: 900, driftX: "22px" },
    { cx: 2680, r: 60, delayMs: 340, durMs: 850, driftX: "28px" },
    { cx: 3650, r: 64, delayMs: 380, durMs: 870, driftX: "-24px" },
  ];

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
    }, 1680);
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
        <!-- Статические обрезки вместо масок для плавного 60/120fps GPU-композитинга -->
        <clipPath id={markClipId}>
          <path d={WORDMARK_MARK_PATH} />
        </clipPath>
        <clipPath id={textClipId}>
          {#each WORDMARK_TEXT_PATHS as d}
            <path {d} />
          {/each}
        </clipPath>
        <clipPath id={clipId}>
          {#each WORDMARK_TEXT_PATHS as d}
            <path {d} />
          {/each}
          <path d={WORDMARK_MARK_PATH} />
        </clipPath>

        <!-- Мягкий персиково-коралловый гребень волны, переходящий в плотный #FF5126 -->
        <linearGradient
          id={coralTideGradId}
          gradientUnits="userSpaceOnUse"
          x1="0"
          y1="10"
          x2="0"
          y2="265"
          spreadMethod="pad"
        >
          <stop offset="0%" stop-color="#FFE6D9" stop-opacity="0.12" />
          <stop offset="28%" stop-color="#FFB290" stop-opacity="0.88" />
          <stop offset="62%" stop-color="#FF7643" stop-opacity="1" />
          <stop offset="100%" stop-color="#FF5126" stop-opacity="1" />
        </linearGradient>

        <!-- Свечение всплывающих капель энергии внутри букв -->
        <radialGradient id={sparkGradId} cx="50%" cy="50%" r="50%">
          <stop offset="0%" stop-color="#FFE6DA" stop-opacity="0.92" />
          <stop offset="48%" stop-color="#FF784E" stop-opacity="0.6" />
          <stop offset="100%" stop-color="#FF5126" stop-opacity="0" />
        </radialGradient>

        <!-- Мягкий световой градиент для восходящего блика -->
        <linearGradient id={sheenGradId} x1="0" y1="1" x2="0.08" y2="0">
          <stop offset="0%" stop-color="#FFF2EB" stop-opacity="0" />
          <stop offset="28%" stop-color="#FFF2EB" stop-opacity="0.14" />
          <stop offset="50%" stop-color="#FFFFFF" stop-opacity="0.36" />
          <stop offset="72%" stop-color="#FFF2EB" stop-opacity="0.14" />
          <stop offset="100%" stop-color="#FFF2EB" stop-opacity="0" />
        </linearGradient>
      </defs>

      <!-- Буква-волна M: коралловый прилив и финальное коралловое заполнение снизу вверх -->
      <g clip-path="url(#{markClipId})">
        <g class="tide-rise coral-rise">
          <g class="tide-slide coral-slide">
            <path d={CORAL_WAVE_PATH} fill="url(#{coralTideGradId})" />
          </g>
        </g>
        <g class="tide-rise reveal-rise">
          <g class="tide-slide reveal-slide">
            <path d={REVEAL_WAVE_PATH} fill="#FF5126" />
          </g>
        </g>
      </g>

      <!-- Буквы elcora: авангардная коралловая волна + основная волна currentColor в противофазе -->
      <g clip-path="url(#{textClipId})">
        <g class="tide-rise coral-rise">
          <g class="tide-slide coral-slide">
            <path d={CORAL_WAVE_PATH} fill="url(#{coralTideGradId})" />
          </g>
        </g>
        <g class="tide-rise reveal-rise">
          <g class="tide-slide reveal-slide">
            <path d={REVEAL_WAVE_PATH} fill="currentColor" />
          </g>
        </g>
      </g>

      <g clip-path="url(#{clipId})">
        <!-- Плавные восходящие капли света -->
        <g class="rise-sparks">
          {#each RISE_SPARKS as spark}
            <g
              class="spark-rise"
              style="--spark-delay: {spark.delayMs}ms; --spark-dur: {spark.durMs}ms; --spark-drift: {spark.driftX};"
            >
              <circle
                cx={spark.cx}
                cy="0"
                r={spark.r}
                fill="url(#{sparkGradId})"
                class="spark-fade"
                style="--spark-delay: {spark.delayMs}ms; --spark-dur: {spark.durMs}ms;"
              />
            </g>
          {/each}
        </g>

        <!-- Восходящий наклонный блик снизу вверх по завершении заливки -->
        <g class="sheen-beam" onanimationend={() => (drawCompleted = true)}>
          <path
            d="M -300,260 L 4300,-120 L 4300,140 L -300,520 Z"
            fill="url(#{sheenGradId})"
          />
        </g>

        <!-- Лёгкая прорисовка контура букв на старте перед наполнением -->
        <g fill="none" stroke="currentColor">
          {#each WORDMARK_TEXT_PATHS as d, idx}
            <path
              {d}
              class="draw-letter"
              style="--letter-delay: {WORDMARK_LETTER_DELAYS_MS[idx] ?? 140}ms;"
              pathLength="100"
            />
          {/each}
        </g>
        <path
          fill="none"
          stroke="#FF5126"
          d={WORDMARK_MARK_PATH}
          class="draw-letter"
          style="--letter-delay: 35ms;"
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
    stroke-width: 18;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 102;
    stroke-dashoffset: 102;
    stroke-opacity: 0;
    animation:
      melcora-stroke-draw 880ms cubic-bezier(0.22, 1, 0.36, 1) var(--letter-delay, 50ms) forwards,
      melcora-stroke-fade 520ms ease-out 560ms forwards;
  }

  .animate-draw .tide-rise,
  .animate-draw .tide-slide,
  .animate-draw .spark-rise,
  .animate-draw .sheen-beam {
    will-change: transform;
  }

  .animate-draw .coral-rise {
    transform: translate3d(0, 760px, 0);
    animation: melcora-tide-rise 980ms cubic-bezier(0.22, 0.88, 0.34, 1) 110ms forwards;
  }

  .animate-draw .coral-slide {
    transform: translate3d(0, 0, 0);
    animation: melcora-slide-left 1060ms cubic-bezier(0.37, 0, 0.63, 1) 110ms forwards;
  }

  .animate-draw .reveal-rise {
    transform: translate3d(0, 760px, 0);
    animation: melcora-tide-rise-reveal 1020ms cubic-bezier(0.22, 0.86, 0.34, 1) 250ms forwards;
  }

  .animate-draw .reveal-slide {
    transform: translate3d(-2400px, 0, 0);
    animation: melcora-slide-right 1080ms cubic-bezier(0.32, 0.05, 0.25, 1) 250ms forwards;
  }

  .animate-draw .spark-rise {
    transform: translate3d(0, 800px, 0);
    animation: melcora-spark-rise var(--spark-dur, 860ms) cubic-bezier(0.22, 0.85, 0.36, 1)
      var(--spark-delay, 180ms) forwards;
  }

  .animate-draw .spark-fade {
    opacity: 0;
    will-change: opacity;
    animation: melcora-spark-fade var(--spark-dur, 860ms) ease-in-out
      var(--spark-delay, 180ms) forwards;
  }

  .animate-draw .sheen-beam {
    transform: translate3d(0, 880px, 0);
    animation: melcora-sheen-rise 680ms cubic-bezier(0.25, 0.9, 0.35, 1) 820ms forwards;
  }

  .animate-draw.paused .draw-letter,
  .animate-draw.paused .coral-rise,
  .animate-draw.paused .coral-slide,
  .animate-draw.paused .reveal-rise,
  .animate-draw.paused .reveal-slide,
  .animate-draw.paused .spark-rise,
  .animate-draw.paused .spark-fade,
  .animate-draw.paused .sheen-beam {
    animation-play-state: paused;
  }

  @keyframes melcora-stroke-draw {
    0% {
      stroke-dashoffset: 102;
    }
    100% {
      stroke-dashoffset: 0;
    }
  }

  @keyframes melcora-stroke-fade {
    0% {
      stroke-opacity: 0.78;
    }
    100% {
      stroke-opacity: 0;
    }
  }

  @keyframes melcora-tide-rise {
    0% {
      transform: translate3d(0, 760px, 0);
    }
    100% {
      transform: translate3d(0, -210px, 0);
    }
  }

  @keyframes melcora-tide-rise-reveal {
    0% {
      transform: translate3d(0, 760px, 0);
    }
    100% {
      transform: translate3d(0, -220px, 0);
    }
  }

  @keyframes melcora-slide-left {
    0% {
      transform: translate3d(0, 0, 0);
    }
    100% {
      transform: translate3d(-2400px, 0, 0);
    }
  }

  @keyframes melcora-slide-right {
    0% {
      transform: translate3d(-2400px, 0, 0);
    }
    100% {
      transform: translate3d(0, 0, 0);
    }
  }

  @keyframes melcora-spark-rise {
    0% {
      transform: translate3d(0, 800px, 0);
    }
    100% {
      transform: translate3d(var(--spark-drift, 24px), -140px, 0);
    }
  }

  @keyframes melcora-spark-fade {
    0% {
      opacity: 0;
    }
    35% {
      opacity: 0.78;
    }
    100% {
      opacity: 0;
    }
  }

  @keyframes melcora-sheen-rise {
    0% {
      transform: translate3d(0, 880px, 0);
    }
    100% {
      transform: translate3d(0, -760px, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .animate-draw .draw-letter {
      animation: none;
      stroke-dashoffset: 0;
      stroke-opacity: 0;
    }

    .animate-draw .coral-rise {
      animation: none;
      transform: translate3d(0, -210px, 0);
    }

    .animate-draw .reveal-rise {
      animation: none;
      transform: translate3d(0, -220px, 0);
    }

    .animate-draw .coral-slide {
      animation: none;
      transform: translate3d(-2400px, 0, 0);
    }

    .animate-draw .reveal-slide {
      animation: none;
      transform: translate3d(0, 0, 0);
    }

    .animate-draw .spark-rise,
    .animate-draw .spark-fade,
    .animate-draw .sheen-beam {
      animation: none;
      opacity: 0;
    }
  }
</style>
