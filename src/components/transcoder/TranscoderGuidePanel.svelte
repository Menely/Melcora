<script lang="ts">
  import ToolGuidePanel from "../ToolGuidePanel.svelte";
</script>

<ToolGuidePanel
  loadRu={() => import("../../content/transcoder-guide.ru.md?raw")}
  loadEn={() => import("../../content/transcoder-guide.en.md?raw")}
/>
