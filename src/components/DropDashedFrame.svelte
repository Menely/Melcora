<script lang="ts">
  import { onMount } from "svelte";

  let {
    subtle = false,
    radius = 15,
    inset = 2,
  }: {
    subtle?: boolean;
    radius?: number;
    inset?: number;
  } = $props();

  let svgEl = $state<SVGSVGElement | null>(null);
  let pathEl = $state<SVGPathElement | null>(null);
  let width = $state(0);
  let height = $state(0);
  let dashArray = $state("12 8");
  let dashOffset = $state("0");

  let pathD = $derived.by(() => {
    if (width <= inset * 2 + 4 || height <= inset * 2 + 4) return "";
    const x0 = inset;
    const y0 = inset;
    const x1 = width - inset;
    const y1 = height - inset;
    const r = Math.min(radius, (x1 - x0) / 2, (y1 - y0) / 2);
    const midX = (x0 + x1) / 2;

    return [
      `M ${midX} ${y0}`,
      `L ${x1 - r} ${y0}`,
      `A ${r} ${r} 0 0 1 ${x1} ${y0 + r}`,
      `L ${x1} ${y1 - r}`,
      `A ${r} ${r} 0 0 1 ${x1 - r} ${y1}`,
      `L ${x0 + r} ${y1}`,
      `A ${r} ${r} 0 0 1 ${x0} ${y1 - r}`,
      `L ${x0} ${y0 + r}`,
      `A ${r} ${r} 0 0 1 ${x0 + r} ${y0}`,
      "Z",
    ].join(" ");
  });

  $effect(() => {
    if (!pathEl || !pathD) return;
    const total = pathEl.getTotalLength();
    if (!Number.isFinite(total) || total <= 0) return;

    let count = Math.max(8, Math.round(total / 26));
    if (count % 2 !== 0) count += 1;
    const period = total / count;
    const dash = period * 0.56;
    const gap = period - dash;

    dashArray = `${dash.toFixed(3)} ${gap.toFixed(3)}`;
    dashOffset = (dash / 2).toFixed(3);
  });

  onMount(() => {
    if (!svgEl || typeof ResizeObserver === "undefined") return;
    const syncSize = (entryRect?: DOMRectReadOnly) => {
      if (!svgEl) return;
      // Используем локальные размеры (clientWidth/contentRect), не зависящие от CSS transform/scale предков
      const nextW = svgEl.clientWidth || entryRect?.width || 0;
      const nextH = svgEl.clientHeight || entryRect?.height || 0;
      // При скрытой вкладке (display: none) размеры обнуляются — сохраняем последние валидные габариты
      if (nextW > inset * 2 + 4 && nextH > inset * 2 + 4) {
        width = nextW;
        height = nextH;
      }
    };
    syncSize();
    const ro = new ResizeObserver((entries) => {
      syncSize(entries[0]?.contentRect);
    });
    ro.observe(svgEl);
    return () => ro.disconnect();
  });
</script>

<svg
  bind:this={svgEl}
  class="drop-dash-frame"
  class:subtle
  aria-hidden="true"
>
  {#if pathD}
    <path
      bind:this={pathEl}
      class="drop-dash-path"
      d={pathD}
      stroke-dasharray={dashArray}
      stroke-dashoffset={dashOffset}
    />
  {/if}
</svg>

<style>
  .drop-dash-frame {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    overflow: visible;
    z-index: 2;
  }

  .drop-dash-path {
    fill: none;
    stroke: color-mix(in srgb, var(--accent-border) 78%, var(--border-strong));
    stroke-width: 2.2;
    stroke-linecap: round;
    transition:
      stroke 220ms var(--ease-standard),
      opacity 220ms var(--ease-standard);
  }

  .drop-dash-frame.subtle .drop-dash-path {
    stroke: color-mix(in srgb, var(--accent-border) 52%, var(--border-subtle));
  }
</style>
