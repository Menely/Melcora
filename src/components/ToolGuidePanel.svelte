<script lang="ts">
  import MarkdownView from "./MarkdownView.svelte";
  import { getLocale } from "../lib/i18n/index.svelte";

  let {
    loadRu,
    loadEn,
  }: {
    loadRu: () => Promise<{ default: string }>;
    loadEn: () => Promise<{ default: string }>;
  } = $props();

  let content = $state("");

  $effect(() => {
    const locale = getLocale();
    let cancelled = false;
    const loader = locale === "en" ? loadEn : loadRu;
    void loader().then((mod) => {
      if (!cancelled) content = mod.default;
    });
    return () => {
      cancelled = true;
    };
  });
</script>

<MarkdownView {content} collapsibleHeadings={true} defaultExpanded={false} />
