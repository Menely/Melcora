<script module lang="ts">
  let liquidInstanceCounter = 0;
</script>

<script lang="ts">
  import { onMount } from "svelte";

  /**
   * Универсальный бесшовный физический индикатор жидкой заливки прогресса
   * по образцу L-MPV (`LiquidProgressFill`):
   * - единый SVG-контур на всю ширину области исключает вертикальные швы;
   * - C1-гладкие сплайны Catmull-Rom с несоизмеримыми гармониками формируют живые волны;
   * - внутренний переливающийся свет и поверхностное свечение мениска следуют по фронту;
   * - цикл requestAnimationFrame с нулевыми аллокациями в кадре и автоостановкой на 100%.
   */

  interface WavePoint {
    x: number;
    y: number;
  }

  const WAVE_SEGMENTS = 8;

  let {
    progress = 0,
    status = "running",
    indeterminate = false,
    vivid = false,
    className = "",
  }: {
    /** Текущий прогресс операции (0..100). */
    progress?: number;
    /** Состояние операции: активное волнение или плавное завершение до 100%. */
    status?: "running" | "completed";
    /** Режим неопределённой длительности (плавное дыхание фронта волны). */
    indeterminate?: boolean;
    /** Повышенная плотность заливки для акцентированных треков. */
    vivid?: boolean;
    /** Дополнительный CSS-класс контейнера. */
    className?: string;
  } = $props();

  liquidInstanceCounter += 1;
  const uid = `melcora-liquid-${liquidInstanceCounter}`;
  const shineGradId = `liquid-shine-${uid}`;
  const rimGradId = `liquid-rim-${uid}`;

  let containerEl: HTMLSpanElement | undefined = $state();
  let svgEl: SVGSVGElement | undefined = $state();
  let subWaveEl: SVGPathElement | undefined = $state();
  let mainWaveEl: SVGPathElement | undefined = $state();
  let shineWaveEl: SVGPathElement | undefined = $state();
  let rimWaveEl: SVGPathElement | undefined = $state();
  let shineGradEl: SVGLinearGradientElement | undefined = $state();
  let rimGradEl: SVGLinearGradientElement | undefined = $state();

  let motionAllowed = $state(true);

  let clampedTarget = $derived(
    status === "completed"
      ? 100
      : indeterminate
        ? 45
        : Math.max(9, Math.min(100, progress <= 0 ? 9 : progress)),
  );

  // Обычные переменные для цикла RAF без лишних перерисовок Svelte.
  let targetRef = 9;
  let statusRef: "running" | "completed" = "running";
  let indeterminateRef = false;
  let smoothProgress = 9;
  let size = { width: 280, height: 32 };
  let wakeRaf: (() => void) | null = null;

  function createPreallocatedWavePoints(): WavePoint[] {
    return Array.from({ length: WAVE_SEGMENTS + 1 }, () => ({ x: 0, y: 0 }));
  }

  function buildLiquidWavePath(points: ReadonlyArray<WavePoint>, height: number): string {
    const count = points.length;
    if (count < 2) {
      return "";
    }

    let d = `M 0,-2 L ${points[0].x.toFixed(2)},${points[0].y.toFixed(2)}`;

    for (let i = 0; i < count - 1; i += 1) {
      const p0 = points[i === 0 ? 0 : i - 1];
      const p1 = points[i];
      const p2 = points[i + 1];
      const p3 = points[i + 2 >= count ? count - 1 : i + 2];

      const cp1x = p1.x + (p2.x - p0.x) / 6;
      const cp1y = p1.y + (p2.y - p0.y) / 6;
      const cp2x = p2.x - (p3.x - p1.x) / 6;
      const cp2y = p2.y - (p3.y - p1.y) / 6;

      d += ` C ${cp1x.toFixed(2)},${cp1y.toFixed(2)} ${cp2x.toFixed(2)},${cp2y.toFixed(2)} ${p2.x.toFixed(2)},${p2.y.toFixed(2)}`;
    }

    d += ` L 0,${(height + 2).toFixed(2)} Z`;
    return d;
  }

  function evaluateMainWaveX(
    baseFrontX: number,
    u: number,
    timeSec: number,
    ampScale: number,
    maxWidth: number,
  ): number {
    const swell = Math.sin(timeSec * 1.07 + 0.55 * Math.sin(timeSec * 0.41));
    const arc = Math.sin(u * 3.6 - timeSec * 1.38 + 0.3);
    const cross = Math.sin(u * 5.6 + timeSec * 2.04 + 1.85);
    const tilt = Math.sin(u * 2.1 + timeSec * 0.79 + 3.2);

    const delta = (2.35 * arc + 1.05 * cross + 0.85 * tilt + 1.35 * swell) * ampScale;
    return Math.max(2, Math.min(maxWidth + 4, baseFrontX + delta));
  }

  function evaluateSubWaveX(
    baseFrontX: number,
    u: number,
    timeSec: number,
    ampScale: number,
    maxWidth: number,
  ): number {
    const swell = Math.cos(timeSec * 0.89 + 0.6 * Math.sin(timeSec * 0.34));
    const arc = Math.sin(u * 3.25 + timeSec * 1.13 + 2.4);
    const cross = Math.sin(u * 5.15 - timeSec * 1.76 + 0.7);
    const tilt = Math.sin(u * 2.35 - timeSec * 0.71 + 4.1);

    const delta = (2.1 + 2.45 * arc + 1.15 * cross + 0.95 * tilt + 1.45 * swell) * ampScale;
    return Math.max(2, Math.min(maxWidth + 6, baseFrontX + delta));
  }

  $effect(() => {
    targetRef = clampedTarget;
    statusRef = status;
    indeterminateRef = indeterminate;
    wakeRaf?.();
  });

  onMount(() => {
    const mediaQuery = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    const syncMotion = () => {
      motionAllowed = !(mediaQuery?.matches ?? false);
      wakeRaf?.();
    };
    syncMotion();
    mediaQuery?.addEventListener?.("change", syncMotion);

    const updateSize = (w: number, h: number) => {
      if (w > 1 && h > 1) {
        size = { width: w, height: h };
        svgEl?.setAttribute("viewBox", `0 0 ${w.toFixed(1)} ${h.toFixed(1)}`);
        wakeRaf?.();
      }
    };

    if (containerEl) {
      const rect = containerEl.getBoundingClientRect();
      updateSize(rect.width, rect.height);
    }

    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        updateSize(entry.contentRect.width, entry.contentRect.height);
      }
    });
    if (containerEl) {
      observer.observe(containerEl);
    }

    const mainPoints = createPreallocatedWavePoints();
    const subPoints = createPreallocatedWavePoints();

    const applyFrame = (timeSec: number, dt: number): boolean => {
      const { width, height } = size;
      const target =
        indeterminateRef && statusRef !== "completed" && motionAllowed
          ? 48 + 18 * Math.sin(timeSec * 1.08)
          : targetRef;
      const prev = smoothProgress;

      let current = prev;
      if (motionAllowed) {
        const factor = 1 - Math.exp(-dt * 5.6);
        current = prev + (target - prev) * factor;
        if (Math.abs(target - current) < 0.03) {
          current = target;
        }
      } else {
        current = target;
      }
      smoothProgress = current;

      const velocityPxPerSec =
        dt > 0.0001 ? (((current - prev) / 100) * width) / dt : 0;
      const frontX = Math.max(6, (width * current) / 100);

      const edgeFade = Math.max(0, Math.min(1, (width - frontX + 4) / 12));
      const isSettledComplete = statusRef === "completed" && current >= 99.95;
      const completeFade = statusRef === "completed" && current > 98.5 ? 0 : 1;
      const motionAmplitude = motionAllowed
        ? edgeFade *
          completeFade *
          (1 + Math.min(0.45, Math.abs(velocityPxPerSec) * 0.008))
        : 0;

      const totalSpan = height + 4;
      const safeHeight = Math.max(1, height);

      for (let i = 0; i <= WAVE_SEGMENTS; i += 1) {
        const y = -2 + (totalSpan * i) / WAVE_SEGMENTS;
        const u = Math.max(0, Math.min(1, y / safeHeight));
        mainPoints[i].x = evaluateMainWaveX(frontX, u, timeSec, motionAmplitude, width);
        mainPoints[i].y = y;
        subPoints[i].x = evaluateSubWaveX(frontX, u, timeSec, motionAmplitude, width);
        subPoints[i].y = y;
      }

      const mainD = buildLiquidWavePath(mainPoints, height);
      const subD = buildLiquidWavePath(subPoints, height);

      subWaveEl?.setAttribute("d", subD);
      mainWaveEl?.setAttribute("d", mainD);
      shineWaveEl?.setAttribute("d", mainD);
      rimWaveEl?.setAttribute("d", mainD);

      if (shineGradEl && motionAllowed) {
        const shineSpan = Math.max(54, frontX * 0.72);
        const linearPhase = (timeSec * 0.34) % 1;
        const organicPhase = linearPhase - 0.055 * Math.sin(linearPhase * Math.PI * 2);
        const travelStart = -shineSpan * 1.05;
        const travelEnd = frontX + Math.max(20, shineSpan * 0.35);
        const shineStartX = travelStart + (travelEnd - travelStart) * organicPhase;

        shineGradEl.setAttribute("x1", shineStartX.toFixed(1));
        shineGradEl.setAttribute("y1", "0");
        shineGradEl.setAttribute("x2", (shineStartX + shineSpan).toFixed(1));
        shineGradEl.setAttribute("y2", height.toFixed(1));
      }

      if (rimGradEl) {
        const rimAlphaScale = edgeFade * completeFade;
        const rimX1 = Math.max(-4, frontX - 16);
        const rimX2 = frontX + 6;
        rimGradEl.setAttribute("x1", rimX1.toFixed(1));
        rimGradEl.setAttribute("y1", "0");
        rimGradEl.setAttribute("x2", rimX2.toFixed(1));
        rimGradEl.setAttribute("y2", "0");
        rimWaveEl?.setAttribute("opacity", rimAlphaScale.toFixed(3));
      }

      return motionAllowed && (!isSettledComplete || indeterminateRef);
    };

    let visible = true;
    let rafId = 0;
    let lastTime = performance.now();
    const phaseOffset = (lastTime % 10000) * 0.001;

    const tick = (now: number) => {
      rafId = 0;
      if (!visible || document.hidden) return;
      const dt = Math.min(0.05, Math.max(0.001, (now - lastTime) * 0.001));
      lastTime = now;
      const keepRunning = applyFrame(now * 0.00134 + phaseOffset, dt);
      if (keepRunning) {
        rafId = window.requestAnimationFrame(tick);
      }
    };

    const startOrWake = () => {
      if (!visible || document.hidden) {
        if (rafId) window.cancelAnimationFrame(rafId);
        rafId = 0;
        return;
      }
      if (!motionAllowed) {
        if (rafId) {
          window.cancelAnimationFrame(rafId);
          rafId = 0;
        }
        applyFrame(0, 0);
        return;
      }
      if (!rafId) {
        lastTime = performance.now();
        const keepRunning = applyFrame(lastTime * 0.00134 + phaseOffset, 0.016);
        if (keepRunning) {
          rafId = window.requestAnimationFrame(tick);
        }
      }
    };

    const visibilityObserver = typeof IntersectionObserver === "undefined" ? null : new IntersectionObserver((entries) => {
      visible = entries.some((entry) => entry.isIntersecting);
      startOrWake();
    });
    if (containerEl) visibilityObserver?.observe(containerEl);
    document.addEventListener("visibilitychange", startOrWake);
    wakeRaf = startOrWake;
    startOrWake();

    return () => {
      wakeRaf = null;
      if (rafId) {
        window.cancelAnimationFrame(rafId);
      }
      observer.disconnect();
      visibilityObserver?.disconnect();
      document.removeEventListener("visibilitychange", startOrWake);
      mediaQuery?.removeEventListener?.("change", syncMotion);
    };
  });
</script>

<span
  bind:this={containerEl}
  class={["track-liquid-fill", vivid && "track-liquid-fill--vivid", status === "completed" && "track-liquid-fill--completed", className]}
  aria-hidden="true"
>
  <svg
    bind:this={svgEl}
    class="track-liquid-fill__svg"
    viewBox="0 0 280 32"
    preserveAspectRatio="none"
  >
    <defs>
      <linearGradient
        bind:this={shineGradEl}
        id={shineGradId}
        gradientUnits="userSpaceOnUse"
        x1="-60"
        y1="0"
        x2="20"
        y2="32"
      >
        <stop offset="0%" stop-color="#ffffff" stop-opacity="0" />
        <stop offset="28%" stop-color="#ffffff" stop-opacity="0.08" />
        <stop offset="50%" stop-color="#ffffff" stop-opacity="0.28" />
        <stop offset="72%" stop-color="#ffffff" stop-opacity="0.08" />
        <stop offset="100%" stop-color="#ffffff" stop-opacity="0" />
      </linearGradient>

      <linearGradient
        bind:this={rimGradEl}
        id={rimGradId}
        gradientUnits="userSpaceOnUse"
        x1="0"
        y1="0"
        x2="20"
        y2="0"
      >
        <stop offset="0%" stop-color="#ffffff" stop-opacity="0" />
        <stop offset="55%" stop-color="#ffffff" stop-opacity="0.1" />
        <stop offset="88%" stop-color="#ffffff" stop-opacity="0.24" />
        <stop offset="100%" stop-color="#ffffff" stop-opacity="0.32" />
      </linearGradient>
    </defs>

    <path bind:this={subWaveEl} fill="currentColor" fill-opacity="0.48" />
    <path bind:this={mainWaveEl} fill="currentColor" />
    {#if motionAllowed}
      <path bind:this={shineWaveEl} fill="url(#{shineGradId})" />
    {/if}
    <path bind:this={rimWaveEl} fill="url(#{rimGradId})" />
  </svg>
</span>

<style>
  /* Единый бесшовный слой жидкой заливки прогресса, адаптированный под темы Melcora. */
  .track-liquid-fill {
    --track-liquid-opacity: 0.34;
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    pointer-events: none;
    z-index: 0;
  }

  :global(:root[data-theme="light"]) .track-liquid-fill {
    --track-liquid-opacity: 0.28;
  }

  .track-liquid-fill--vivid {
    --track-liquid-opacity: 0.44;
  }

  .track-liquid-fill--completed {
    animation: trackLiquidFadeOut 500ms cubic-bezier(0.22, 1, 0.36, 1) 850ms forwards;
  }

  .track-liquid-fill__svg {
    display: block;
    width: 100%;
    height: 100%;
    opacity: var(--track-liquid-opacity);
    color: var(--accent);
    pointer-events: none;
  }

  @keyframes trackLiquidFadeOut {
    0% {
      opacity: 1;
    }
    100% {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .track-liquid-fill--completed {
      animation: none;
    }
  }
</style>
