<script lang="ts">
  import { onMount, untrack } from "svelte";
  import BrandMark from "../components/BrandMark.svelte";
  import CustomSelect, { type SelectOption } from "../components/CustomSelect.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
  import StoragePathsPanel from "../components/StoragePathsPanel.svelte";
  import ToolPackagesPanel from "../components/ToolPackagesPanel.svelte";
  import {
    localizeThemeDesc,
    localizeThemeName,
    normalizeLocale,
    setLocale,
    t,
    type AppLocale,
  } from "../lib/i18n/index.svelte";
  import { createSettingsWriteQueue, mergeSettingsEditor, settingsEditorPatch } from "../lib/settingsEditor";
  import { api, pickFilesDialog } from "../lib/ipc";
  import { animateList } from "../lib/motion";
  import { slidingPill } from "../lib/slidingPill";
  import { buildThemeSurfaceRoles, normalizeHex, onColor } from "../lib/theme/colorMath";
  import {
    DEFAULT_ACCENT_COLOR,
    DEFAULT_APP_THEME,
    MAX_CUSTOM_COLORS,
    applyAppearanceTheme,
    loadCustomColors,
    saveCustomColors,
  } from "../lib/theme/manager";
  import {
    APP_THEMES,
    APP_THEME_LIST,
    PASTEL_PRESETS,
    STANDARD_PRESETS,
    type AppThemeId,
  } from "../lib/theme/palettes";
  import type { AppSettings, AuthPreset, StorageReport } from "../lib/types";

  let {
    settings,
    appVersion = "0.0.1",
    storage,
    osFamily = "windows",
    backdropActive = false,
    appThemeId = DEFAULT_APP_THEME,
    accentColor = DEFAULT_ACCENT_COLOR,
    onSelectAppTheme = (_theme: AppThemeId) => {},
    onSelectAccentColor = (_hex: string) => {},
    onSettingsSaved = (_s: AppSettings, _active: boolean) => {},
  }: {
    settings: AppSettings;
    appVersion?: string;
    storage?: StorageReport;
    osFamily?: string;
    backdropActive?: boolean;
    appThemeId?: AppThemeId;
    accentColor?: string;
    onSelectAppTheme?: (theme: AppThemeId) => void;
    onSelectAccentColor?: (hex: string) => void;
    onSettingsSaved?: (s: AppSettings, active: boolean) => void;
  } = $props();

  let macosBackdropOptions = $derived<SelectOption[]>([
    { value: 0, label: t("settings.backdropMacUnderWindow") },
    { value: 1, label: t("settings.backdropMacSidebar") },
    { value: 2, label: t("settings.backdropMacHud") },
    { value: 4, label: t("settings.backdropMacPopover") },
    { value: 5, label: t("settings.backdropMacFullScreen") },
    { value: 6, label: t("settings.backdropMacLiquidGlass") },
    { value: 3, label: t("settings.backdropNone") },
  ]);

  let atmosphereOptions = $derived([
    t("settings.atmNone"),
    t("settings.atmAurora"),
    t("settings.atmGrain"),
    t("settings.atmBoth"),
  ]);

  let draftAppName = $state(untrack(() => settings.AppName));
  let language = $state<AppLocale>(untrack(() => normalizeLocale(settings.Language)));
  let themeIndex = $state(untrack(() => settings.SelectedThemeIndex));
  let backdropIndex = $state(untrack(() => settings.SelectedBackdropIndex));
  let backdropIntensity = $state(untrack(() => settings.BackdropIntensity ?? 50));
  let backdropAtmosphere = $state(untrack(() => settings.BackdropAtmosphere ?? 0));
  let backdropImagePath = $state(untrack(() => settings.BackdropImagePath ?? ""));
  let backdropImageBlur = $state(untrack(() => settings.BackdropImageBlur ?? 18));
  let backdropImageOpacity = $state(untrack(() => settings.BackdropImageOpacity ?? 35));
  let isApplyingBackdropImage = $state(false);
  let rememberWindowSize = $state(untrack(() => settings.RememberWindowSize));
  let statusMsg = $state("");
  let statusError = $state(false);
  function setStatus(message: string, error = false) { if (!disposed) { statusMsg = message; statusError = error; } }
  let savingSettings = $state(false);
  let disposed = false;
  let previousSettings: AppSettings | null = untrack(() => ({ ...settings }));
  let latestServerSettings: AppSettings | null = null;
  let previousSubmission: AppSettings | null = null;
  let pendingSaves = 0;
  let saveRevision = 0;
  let authRevision = 0;
  const settingsWrites = createSettingsWriteQueue();
  const authWrites = createSettingsWriteQueue();

  function editorSnapshot(base: AppSettings = previousSettings ?? settings): AppSettings {
    return { ...base, AppName: draftAppName, Language: language, SelectedThemeIndex: themeIndex,
      SelectedBackdropIndex: backdropIndex, BackdropIntensity: backdropIntensity,
      BackdropAtmosphere: backdropAtmosphere, BackdropImagePath: backdropImagePath,
      BackdropImageBlur: backdropImageBlur, BackdropImageOpacity: backdropImageOpacity,
      RememberWindowSize: rememberWindowSize };
  }
  function acceptEditorSnapshot(incoming: AppSettings, baseline: AppSettings | null = previousSettings) {
    const merged = mergeSettingsEditor(baseline, incoming, editorSnapshot());
    draftAppName = merged.AppName;
    language = normalizeLocale(merged.Language);
    themeIndex = merged.SelectedThemeIndex;
    backdropIndex = merged.SelectedBackdropIndex;
    backdropIntensity = merged.BackdropIntensity ?? 50;
    backdropAtmosphere = merged.BackdropAtmosphere ?? 0;
    backdropImagePath = merged.BackdropImagePath ?? "";
    backdropImageBlur = merged.BackdropImageBlur ?? 18;
    backdropImageOpacity = merged.BackdropImageOpacity ?? 35;
    rememberWindowSize = merged.RememberWindowSize;
    previousSettings = incoming;
  }

  let customColors = $state<string[]>(loadCustomColors());
  let showCustomPicker = $state(false);
  let pickerHex = $state(DEFAULT_ACCENT_COLOR);

  let activeThemeConfig = $derived(APP_THEMES[appThemeId] ?? APP_THEMES[DEFAULT_APP_THEME]);
  let systemDark = $state(true);
  let isLightMode = $derived(themeIndex === 0 || (themeIndex === 2 && !systemDark));

  function isRecommendedAccent(hex: string): boolean {
    const norm = hex.toLowerCase();
    return activeThemeConfig.recommendedAccents.some((rec) => rec.toLowerCase() === norm);
  }

  function chooseAppTheme(nextTheme: AppThemeId) {
    onSelectAppTheme(nextTheme);
  }

  function addCustomColor() {
    const norm = normalizeHex(pickerHex);
    if (!norm) {
      setStatus(t("settings.invalidHex"), true);
      return;
    }
    if (!customColors.includes(norm) && customColors.length < MAX_CUSTOM_COLORS) {
      const next = [norm, ...customColors].slice(0, MAX_CUSTOM_COLORS);
      customColors = next;
      saveCustomColors(next);
    }
    onSelectAccentColor(norm);
    showCustomPicker = false;
  }

  function removeCustomColor(idx: number) {
    const next = customColors.filter((_, i) => i !== idx);
    customColors = next;
    saveCustomColors(next);
  }

  let authPresets = $state<AuthPreset[]>([]);
  let authLoaded = $state(false);
  let authLoading = $state(false);
  let authLoadError = $state("");
  let selectedPresetIdx = $state(-1);
  let newName = $state("");
  let newUrl = $state("");
  let newLogin = $state("");
  let newPassword = $state("");
  let deletedBackup = $state<{
    preset: AuthPreset;
    index: number;
    prevSelected: number;
  } | null>(null);

  $effect(() => {
    const incoming = settings;
    untrack(() => {
      latestServerSettings = incoming;
      if (!disposed && pendingSaves === 0) acceptEditorSnapshot(incoming);
    });
  });

  onMount(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    systemDark = media.matches;
    const syncSystemTheme = (event: MediaQueryListEvent) => { if (!disposed) systemDark = event.matches; };
    media.addEventListener("change", syncSystemTheme);
    void loadAuth();
    return () => { disposed = true; media.removeEventListener("change", syncSystemTheme); };
  });

  async function loadAuth() {
    if (disposed || authLoading || authLoaded) return;
    authLoading = true;
    authLoadError = "";
    try {
      const auth = await api.getAuthState();
      if (disposed) return;
      authPresets = auth.presets;
      selectedPresetIdx = auth.selectedIndex;
      authLoaded = true;
    } catch (error) {
      if (!disposed) authLoadError = t("settings.designAuthLoadError", { error: String(error) });
    } finally { if (!disposed) authLoading = false; }
  }

  async function saveAppearanceAndName(nextLang: AppLocale = language, preview = false) {
    const base = previousSettings ?? settings;
    const next = { ...editorSnapshot(base), AppName: draftAppName.trim() || "Melcora", Language: nextLang };
    const patch = settingsEditorPatch(base, next, previousSubmission);
    previousSubmission = next;
    const revision = ++saveRevision;
    pendingSaves += 1;
    savingSettings = true;
    try {
      const [saved, active] = await settingsWrites.run(async () => {
        if (preview) await api.applyAppearance(next.SelectedThemeIndex, next.SelectedBackdropIndex, next.BackdropIntensity);
        return api.saveSettings({ ...(latestServerSettings ?? settings), ...patch });
      });
      if (disposed) return;
      latestServerSettings = saved;
      acceptEditorSnapshot(saved, next);
      onSettingsSaved(saved, active);
      if (revision === saveRevision) setStatus(t("settings.saved"));
    } catch (err) {
      if (!disposed && revision === saveRevision) setStatus(t("settings.saveFailed", { error: String(err) }), true);
    } finally {
      pendingSaves -= 1;
      if (!disposed) savingSettings = pendingSaves > 0;
    }
  }

  async function selectLanguage(nextLang: AppLocale) {
    language = nextLang;
    setLocale(nextLang);
    await saveAppearanceAndName(nextLang);
  }

  async function toggleRememberWindowSize(checked: boolean) {
    rememberWindowSize = checked;
    await saveAppearanceAndName();
  }

  let hasActiveWindowMaterial = $derived(
    osFamily === "windows" || osFamily === "macos" ? backdropIndex !== 3 : backdropIndex === 2,
  );

  function livePreviewDomIntensity(
    nextIntensity = backdropIntensity,
    nextAtmosphere = backdropAtmosphere,
    nextImageBlur = backdropImageBlur,
    nextImageOpacity = backdropImageOpacity,
  ) {
    const isWindowsOs = osFamily === "windows";
    const hasVibrancy = backdropActive && hasActiveWindowMaterial;
    const hasCustomImage = Boolean(backdropImagePath.trim());
    const isAcrylic = hasVibrancy && (isWindowsOs || backdropIndex === 2);
    applyAppearanceTheme(appThemeId, accentColor, {
      isLight: isLightMode,
      hasVibrancy,
      hasCustomImage,
      isAcrylic,
      backdropIntensity: nextIntensity,
      backdropAtmosphere: nextAtmosphere,
      backdropImageBlur: nextImageBlur,
      backdropImageOpacity: nextImageOpacity,
    });
  }

  async function handleChooseBackdropImage() {
    if (disposed || isApplyingBackdropImage) return;
    isApplyingBackdropImage = true;
    try {
      const picked = await pickFilesDialog([{ name: t("settings.wallpaperPickerName"),
        extensions: ["png", "jpg", "jpeg", "webp", "avif", "gif", "bmp"] }], false);
      if (disposed || picked.length === 0) return;
      const [saved] = await settingsWrites.run(() => api.setBackdropImage(picked[0]));
      if (disposed) return;
      latestServerSettings = saved;
      acceptEditorSnapshot(saved);
      onSettingsSaved(saved, backdropActive);
      setStatus(t("settings.wallpaperApplied"));
    } catch (err) {
      setStatus(t("settings.wallpaperError", { error: String(err) }), true);
    } finally { if (!disposed) isApplyingBackdropImage = false; }
  }

  async function handleClearBackdropImage() {
    if (isApplyingBackdropImage) return;
    isApplyingBackdropImage = true;
    try {
      const saved = await settingsWrites.run(() => api.clearBackdropImage());
      if (disposed) return;
      latestServerSettings = saved;
      acceptEditorSnapshot(saved);
      onSettingsSaved(saved, backdropActive);
      setStatus(t("settings.wallpaperCleared"));
    } catch (err) {
      setStatus(t("settings.wallpaperClearError", { error: String(err) }), true);
    } finally {
      if (!disposed) isApplyingBackdropImage = false;
    }
  }

  async function previewAppearance(
    nextTheme: number,
    nextBackdrop: number,
    nextIntensity = backdropIntensity,
    nextAtmosphere = backdropAtmosphere,
  ) {
    themeIndex = nextTheme;
    backdropIndex = nextBackdrop;
    backdropIntensity = nextIntensity;
    backdropAtmosphere = nextAtmosphere;
    await saveAppearanceAndName(language, true);
  }

  async function handleClearTemp() {
    try {
      const count = await api.clearTempDirectory();
      setStatus(t("settings.tempCleared", { count }));
    } catch (err) {
      setStatus(t("settings.tempClearError", { error: String(err) }), true);
    }
  }

  async function addPreset() {
    if (disposed || !authLoaded || authLoading) return;
    if (!newName.trim() || !newUrl.trim()) return;
    const nextList = [
      ...authPresets,
      {
        Name: newName.trim(),
        Url: newUrl.trim(),
        Login: newLogin.trim(),
        Password: newPassword,
      },
    ];
    authPresets = nextList;
    selectedPresetIdx = nextList.length - 1;
    newName = "";
    newUrl = "";
    newLogin = "";
    newPassword = "";
    await persistAuth();
  }

  async function removePreset(idx: number) {
    if (disposed || !authLoaded || authLoading) return;
    const target = authPresets[idx];
    if (!target) return;
    deletedBackup = {
      preset: target,
      index: idx,
      prevSelected: selectedPresetIdx,
    };
    authPresets = authPresets.filter((_, i) => i !== idx);
    if (selectedPresetIdx >= authPresets.length) {
      selectedPresetIdx = authPresets.length - 1;
    }
    await persistAuth();
  }

  async function undoRemovePreset() {
    if (disposed || !authLoaded || authLoading) return;
    if (!deletedBackup) return;
    const { preset, index, prevSelected } = deletedBackup;
    const next = [...authPresets];
    next.splice(Math.min(index, next.length), 0, preset);
    authPresets = next;
    selectedPresetIdx = prevSelected >= 0 && prevSelected < next.length ? prevSelected : index;
    deletedBackup = null;
    await persistAuth();
  }

  type SettingsCategoryId =
    | "general"
    | "appearance"
    | "themes"
    | "tools"
    | "storage"
    | "auth"
    | "about";

  let activeCategory = $state<SettingsCategoryId>("general");
  let searchQuery = $state("");
  let advancedAppearance = $state(false);
  let toolsSummary = $state<{ installed: number; total: number } | null>(null);
  let sectionVersion = $state(0);
  const sectionRefs: Partial<Record<SettingsCategoryId, HTMLElement>> = {};
  function bindSectionRef(node: HTMLElement, id: SettingsCategoryId) {
    sectionRefs[id] = node;
    queueMicrotask(() => { if (!disposed) sectionVersion += 1; });
    return { destroy() { delete sectionRefs[id]; } };
  }
  function jumpToCategory(id: SettingsCategoryId) { activeCategory = id; }
  let matchingCategories = $derived.by(() => {
    void sectionVersion;
    void language;
    const query = searchQuery.trim().toLocaleLowerCase();
    return categoriesNav.filter(cat => !query ||
      `${cat.title} ${sectionRefs[cat.id]?.textContent ?? ""}`.toLocaleLowerCase().includes(query));
  });
  let visibleCategory = $derived(matchingCategories.some(cat => cat.id === activeCategory)
    ? activeCategory : matchingCategories[0]?.id);
  $effect(() => {
    if (searchQuery.trim() && visibleCategory === "appearance") advancedAppearance = true;
  });

  let appearanceBadge = $derived.by(() => {
    const mode =
      themeIndex === 0
        ? t("settings.themeLight")
        : themeIndex === 1
          ? t("settings.themeDark")
          : t("settings.themeSystem");
    if (osFamily === "windows") {
      const mat = backdropIndex === 3 ? t("settings.backdropNone") : backdropIndex === 4 ? "Glass Blur" : "Acrylic";
      return `${mode} · ${mat}`;
    }
    return mode;
  });

  let categoriesNav = $derived<
    {
      id: SettingsCategoryId;
      icon: string;
      title: string;
      badge?: string;
    }[]
  >([
    { id: "general", icon: "Settings", title: t("settings.catGeneral"), badge: language.toUpperCase() },
    { id: "themes", icon: "Palette", title: t("settings.catThemes") },
    { id: "appearance", icon: "Layers", title: t("settings.catAppearance") },
    {
      id: "tools",
      icon: "Wrench",
      title: t("settings.catTools"),
      badge: toolsSummary ? `${toolsSummary.installed}/${toolsSummary.total}` : undefined,
    },
    { id: "storage", icon: "Folder", title: t("settings.catStorage") },
    {
      id: "auth",
      icon: "Metadata",
      title: t("settings.catAuth"),
      badge: authPresets.length > 0 ? String(authPresets.length) : undefined,
    },
    { id: "about", icon: "Info", title: t("settings.catAbout"), badge: `v${appVersion}` },
  ]);

  async function persistAuth() {
    if (disposed || !authLoaded || authLoading) return;
    const revision = ++authRevision;
    const snapshot = { presets: authPresets.map(preset => ({ ...preset })), selectedIndex: selectedPresetIdx };
    try {
      await authWrites.run(() => api.saveAuthState(snapshot));
      if (!disposed && revision === authRevision) setStatus(t("settings.authSaved"));
    } catch (err) {
      if (!disposed && revision === authRevision) setStatus(t("settings.authError", { error: String(err) }), true);
    }
  }
</script>

<div class="settings-scroll scroll-area">
  <div class="settings-shell">
    <header class="page-head">
      <div class="head-left">
        <h2>{t("settings.title")}</h2>
        <span class="status-badge" class:error={statusError} class:idle={!statusMsg} role="status">{savingSettings ? t("settings.designSaving") : statusMsg || t("settings.designAutoSave")}</span>
      </div>
      <input class="field settings-search" type="search" bind:value={searchQuery}
        placeholder={t("settings.designSearch")} aria-label={t("settings.designSearch")} />
    </header>

    <div class="settings-layout">
      <nav class="cat-nav module-card" aria-label={t("settings.categoriesAria")}>
        {#each matchingCategories as cat (cat.id)}
          <button
            type="button"
            class="cat-nav-btn"
            class:active={visibleCategory === cat.id}
            onclick={() => jumpToCategory(cat.id)}
          >
            <span class="cat-nav-icon">
              <SvgIcon name={cat.icon} size={15} strokeWidth={2} />
            </span>
            <span class="cat-nav-label">{cat.title}</span>
            {#if cat.badge}
              <span class="cat-nav-badge tabular">{cat.badge}</span>
            {/if}
          </button>
        {/each}
      </nav>

      <div class="settings-stack">
        {#if matchingCategories.length === 0}<p class="search-empty">{t("settings.designNoResults")}</p>{/if}
        {#snippet sectionCard(
          id: SettingsCategoryId,
          icon: string,
          title: string,
          subtitle: string,
          badge: string | undefined,
          body: import("svelte").Snippet,
        )}
          {@const isOpen = true}
          <section
            use:bindSectionRef={id}
            class="acc-card module-card"
            class:is-open={isOpen}
            style:display={visibleCategory === id ? undefined : "none"}
          >
            <div class="acc-header">
              <span class="acc-head-left">
                <span class="acc-icon">
                  <SvgIcon name={icon} size={16} strokeWidth={2} />
                </span>
                <span class="acc-titles">
                  <span class="acc-title">{title}</span>
                  <span class="acc-sub">{subtitle}</span>
                </span>
              </span>
              <span class="acc-head-right">
                {#if badge}
                  <span class="acc-badge tabular">{badge}</span>
                {/if}
              </span>
            </div>

            <div
              id={`settings-sec-${id}`}
              class="acc-collapse"
              class:open={isOpen}
              inert={!isOpen}
              aria-hidden={!isOpen}
            >
              <div class="acc-collapse-inner">
                <div class="acc-body">
                  {@render body()}
                </div>
              </div>
            </div>
          </section>
        {/snippet}

        {#snippet generalBody()}
          <div class="row-control">
            <div>
              <div class="row-title">{t("settings.languageTitle")}</div>
              <div class="row-sub">{t("settings.languageSub")}</div>
            </div>
            <div class="segmented" use:slidingPill={language === "en" ? 1 : 0}>
              <button
                type="button"
                class="seg-btn accent-active"
                class:active={language === "ru"}
                onclick={() => selectLanguage("ru")}
              >
                {t("settings.languageRu")}
              </button>
              <button
                type="button"
                class="seg-btn accent-active"
                class:active={language === "en"}
                onclick={() => selectLanguage("en")}
              >
                {t("settings.languageEn")}
              </button>
            </div>
          </div>

          <div class="row-control">
            <div>
              <label class="row-title" for="settings-app-name">{t("settings.appNameTitle")}</label>
              <div class="row-sub">{t("settings.appNameSub")}</div>
            </div>
            <div class="inline-form">
              <input
                id="settings-app-name"
                class="field name-input"
                bind:value={draftAppName}
                onblur={() => { if ((draftAppName.trim() || "Melcora") !== (pendingSaves > 0 ? previousSubmission?.AppName ?? settings.AppName : settings.AppName)) void saveAppearanceAndName(); }}
                placeholder="Melcora"
                onkeydown={(e) => {
                  if (e.key === "Enter") void saveAppearanceAndName();
                }}
              />

            </div>
          </div>

          <div class="row-control">
            <div>
              <label class="row-title" for="settings-remember-window">{t("settings.rememberWindowTitle")}</label>
              <div class="row-sub">{t("settings.rememberWindowSub")}</div>
            </div>
            <label class="switch">
              <input
                id="settings-remember-window"
                type="checkbox"
                checked={rememberWindowSize}
                onchange={(e) => toggleRememberWindowSize(e.currentTarget.checked)}
              />
              <span class="switch-track"></span>
            </label>
          </div>
        {/snippet}

        {#snippet appearanceBody()}
          <div class="appearance-sample" aria-label={t("settings.designPreview")}>
            <span class="row-sub">{t("settings.designPreview")}</span>
            <strong>Melcora</strong><span class="sample-line"></span>
            <span class="sample-chip">{localizeThemeName(activeThemeConfig.id, activeThemeConfig.name)}</span>
          </div>
          <div class="row-control">
            <div>
              <div class="row-title">{t("settings.themeModeTitle")}</div>
              <div class="row-sub">{t("settings.themeModeSub")}</div>
            </div>
            <div class="segmented" use:slidingPill={themeIndex}>
              {#each [t("settings.themeLight"), t("settings.themeDark"), t("settings.themeSystem")] as label, idx (idx)}
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={themeIndex === idx}
                  onclick={() => previewAppearance(idx, backdropIndex)}
                >
                  {label}
                </button>
              {/each}
            </div>
          </div>

          <details class="advanced-appearance" bind:open={advancedAppearance}>
            <summary>{t("settings.designAdvanced")}</summary>
          <div class="row-control">
            <div>
              <div class="row-title">{t("settings.backdropTitle")}</div>
              <div class="row-sub">
                {#if osFamily === "windows"}
                  {t("settings.backdropSubWin")}
                {:else if osFamily === "macos"}
                  {t("settings.backdropSubMac")}
                {:else}
                  {t("settings.backdropSubLinux")}
                {/if}
              </div>
            </div>
            {#if osFamily === "windows"}
              {@const winBackdropSlot = backdropIndex === 3 ? 3 : backdropIndex === 4 ? 4 : 2}
              <div class="segmented" use:slidingPill={winBackdropSlot}>
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={winBackdropSlot === 2}
                  onclick={() => previewAppearance(themeIndex, 2)}
                >
                  Acrylic
                </button>
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={winBackdropSlot === 4}
                  onclick={() => previewAppearance(themeIndex, 4)}
                >
                  Glass Blur
                </button>
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={winBackdropSlot === 3}
                  onclick={() => previewAppearance(themeIndex, 3)}
                >
                  {t("settings.backdropNone")}
                </button>
              </div>
            {:else if osFamily === "macos"}
              <CustomSelect
                ariaLabel={t("settings.backdropMacAria")}
                options={macosBackdropOptions}
                value={backdropIndex}
                width="224px"
                onchange={(nextVal) => previewAppearance(themeIndex, nextVal)}
              />
            {:else}
              <div class="segmented" use:slidingPill={backdropIndex === 2 ? 2 : 3}>
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={backdropIndex === 2}
                  onclick={() => previewAppearance(themeIndex, 2)}
                >
                  {t("settings.backdropLinuxTransparent")}
                </button>
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={backdropIndex !== 2}
                  onclick={() => previewAppearance(themeIndex, 3)}
                >
                  {t("settings.backdropLinuxSolid")}
                </button>
              </div>
            {/if}
          </div>

          {#if hasActiveWindowMaterial}
            <div class="row-control">
              <div>
                <label class="row-title" for="backdrop-intensity-range">{t("settings.backdropIntensityTitle")}</label>
                <div class="row-sub">{t("settings.backdropIntensitySub")}</div>
              </div>
              <div class="intensity-control">
                <input
                  id="backdrop-intensity-range"
                  type="range"
                  class="intensity-range"
                  min={10}
                  max={95}
                  step={5}
                  value={backdropIntensity}
                  oninput={(e) => {
                    backdropIntensity = Number(e.currentTarget.value);
                    livePreviewDomIntensity(backdropIntensity);
                  }}
                  onchange={() => previewAppearance(themeIndex, backdropIndex, backdropIntensity)}
                />
                <span class="intensity-val tabular">{backdropIntensity}%</span>
              </div>
            </div>
          {/if}

          <div class="row-control">
            <div>
              <div class="row-title">{t("settings.atmosphereTitle")}</div>
              <div class="row-sub">{t("settings.atmosphereSub")}</div>
            </div>
            <div class="segmented" use:slidingPill={backdropAtmosphere}>
              {#each atmosphereOptions as label, idx (idx)}
                <button
                  type="button"
                  class="seg-btn accent-active"
                  class:active={backdropAtmosphere === idx}
                  onclick={() => previewAppearance(themeIndex, backdropIndex, backdropIntensity, idx)}
                >
                  {label}
                </button>
              {/each}
            </div>
          </div>

          </details>
          <div class="row-control">
            <div class="min-w-0">
              <div class="row-title">{t("settings.wallpaperTitle")}</div>
              <div class="row-sub">
                {#if backdropImagePath.trim()}
                  {t("settings.wallpaperActive", { path: backdropImagePath })}
                {:else}
                  {t("settings.wallpaperSub")}
                {/if}
              </div>
            </div>
            <div class="inline-form">
              <button
                type="button"
                class="btn"
                disabled={isApplyingBackdropImage}
                onclick={handleChooseBackdropImage}
              >
                {backdropImagePath.trim() ? t("settings.wallpaperReplace") : t("settings.wallpaperPick")}
              </button>
              {#if backdropImagePath.trim()}
                <button
                  type="button"
                  class="btn btn-danger"
                  disabled={isApplyingBackdropImage}
                  onclick={handleClearBackdropImage}
                >
                  {t("common.remove")}
                </button>
              {/if}
            </div>
          </div>

          {#if backdropImagePath.trim()}
            <div class="nested-box">
              <div class="row-control">
                <div>
                  <label class="row-title" for="backdrop-img-blur-range">{t("settings.wallpaperBlurTitle")}</label>
                  <div class="row-sub">{t("settings.wallpaperBlurSub")}</div>
                </div>
                <div class="intensity-control">
                  <input
                    id="backdrop-img-blur-range"
                    type="range"
                    class="intensity-range"
                    min={0}
                    max={64}
                    step={1}
                    value={backdropImageBlur}
                    oninput={(e) => {
                      backdropImageBlur = Number(e.currentTarget.value);
                      livePreviewDomIntensity(
                        backdropIntensity,
                        backdropAtmosphere,
                        backdropImageBlur,
                        backdropImageOpacity,
                      );
                    }}
                    onchange={() => void saveAppearanceAndName()}
                  />
                  <span class="intensity-val tabular">{backdropImageBlur} px</span>
                </div>
              </div>

              <div class="row-control">
                <div>
                  <label class="row-title" for="backdrop-img-opacity-range">{t("settings.wallpaperOpacityTitle")}</label>
                  <div class="row-sub">{t("settings.wallpaperOpacitySub")}</div>
                </div>
                <div class="intensity-control">
                  <input
                    id="backdrop-img-opacity-range"
                    type="range"
                    class="intensity-range"
                    min={5}
                    max={100}
                    step={5}
                    value={backdropImageOpacity}
                    oninput={(e) => {
                      backdropImageOpacity = Number(e.currentTarget.value);
                      livePreviewDomIntensity(
                        backdropIntensity,
                        backdropAtmosphere,
                        backdropImageBlur,
                        backdropImageOpacity,
                      );
                    }}
                    onchange={() => void saveAppearanceAndName()}
                  />
                  <span class="intensity-val tabular">{backdropImageOpacity}%</span>
                </div>
              </div>
            </div>
          {/if}

          {#if osFamily !== "windows" && osFamily !== "macos" && backdropIndex === 2}
            <div class="backdrop-note">
              {backdropActive ? t("settings.linuxBlurActiveNote") : t("settings.linuxBlurRestartNote")}
            </div>
          {/if}
        {/snippet}

        {#snippet themesBody()}
          <div class="theme-block-head">
            <div>
              <div class="row-title">{t("settings.colorThemeTitle")}</div>
              <div class="row-sub">{localizeThemeDesc(activeThemeConfig.id, activeThemeConfig.desc)}</div>
            </div>
            <div class="theme-head-actions">
              {#if appThemeId !== DEFAULT_APP_THEME}
                <button
                  type="button"
                  class="btn btn-icon"
                  title={t("settings.resetThemeTitle")}
                  aria-label={t("settings.resetThemeAria")}
                  onclick={() => chooseAppTheme(DEFAULT_APP_THEME)}
                >
                  <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
                </button>
              {/if}
              <span class="active-theme-tag">
                {localizeThemeName(activeThemeConfig.id, activeThemeConfig.name)}
              </span>
            </div>
          </div>

          <div class="app-themes-grid" role="group" aria-label={t("settings.themesGridAria")}>
            {#each APP_THEME_LIST as theme (theme.id)}
              {@const preview = isLightMode ? theme.light : theme.dark}
              {@const previewAccent = theme.recommendedAccents[0] ?? DEFAULT_ACCENT_COLOR}
              {@const previewRoles = buildThemeSurfaceRoles(preview, previewAccent, isLightMode, theme.id === "oled")}
              {@const themeName = localizeThemeName(theme.id, theme.name)}
              {@const themeDesc = localizeThemeDesc(theme.id, theme.desc)}
              <button
                type="button"
                class="theme-tile"
                class:active={appThemeId === theme.id}
                title={`${themeName} — ${themeDesc}`}
                aria-label={themeName}
                aria-pressed={appThemeId === theme.id}
                onclick={() => chooseAppTheme(theme.id)}
              >
                <span
                  class="theme-preview"
                  style="background: {previewRoles.baseBg}; border-color: rgba(128, 134, 150, 0.25);"
                  aria-hidden="true"
                >
                  <span
                    class="theme-preview-card"
                    style="background: {previewRoles.cardBg}; color: {previewRoles.primary};"
                  >
                    <span class="theme-preview-aa">{t("settings.themePreviewSample")}</span>
                    <span class="theme-preview-bar" style="background: {previewAccent};"></span>
                  </span>
                </span>
                <span class="theme-tile-name">{themeName}</span>
              </button>
            {/each}
          </div>

          <div class="theme-divider"></div>

          <div class="theme-block-head">
            <div>
              <div class="row-title">{t("settings.accentTitle")}</div>
              <div class="row-sub">{t("settings.accentSub")}</div>
            </div>
            <div class="theme-head-actions">
              {#if accentColor.toLowerCase() !== DEFAULT_ACCENT_COLOR}
                <button
                  type="button"
                  class="btn btn-icon"
                  title={t("settings.resetAccentTitle")}
                  aria-label={t("settings.resetAccentAria")}
                  onclick={() => onSelectAccentColor(DEFAULT_ACCENT_COLOR)}
                >
                  <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
                </button>
              {/if}
              <span class="active-theme-tag mono">{accentColor.toUpperCase()}</span>
            </div>
          </div>

          <div class="accent-columns-grid">
            {#each [
              { title: t("settings.pastelAccents"), presets: PASTEL_PRESETS },
              { title: t("settings.standardAccents"), presets: STANDARD_PRESETS },
            ] as col (col.title)}
              <div class="accent-col-card">
                <div class="accent-col-head">
                  <span class="accent-col-title">{col.title}</span>
                </div>
                <div class="swatch-grid">
                  {#each col.presets as hex (hex)}
                    {@const isActive = accentColor.toLowerCase() === hex.toLowerCase()}
                    {@const isRec = isRecommendedAccent(hex)}
                    <button
                      type="button"
                      class="swatch-btn"
                      class:active={isActive}
                      style="background: {hex};"
                      title={isRec ? t("settings.accentRecommended", { hex }) : hex}
                      aria-label={t("settings.pickColorAria", { hex })}
                      aria-pressed={isActive}
                      onclick={() => onSelectAccentColor(hex)}
                    >
                      {#if isRec && !isActive}
                        <span class="rec-mark" style="background: {onColor(hex)};"></span>
                      {/if}
                    </button>
                  {/each}
                </div>
              </div>
            {/each}

            <div class="accent-col-card">
              <div class="accent-col-head">
                <span class="accent-col-title">{t("settings.customColors")}</span>
                <span class="accent-col-count tabular">{customColors.length}/{MAX_CUSTOM_COLORS}</span>
              </div>
              <div class="swatch-grid">
                {#each customColors as hex, idx (hex)}
                  {@const isActive = accentColor.toLowerCase() === hex.toLowerCase()}
                  <div class="swatch-wrap">
                    <button
                      type="button"
                      class="swatch-btn"
                      class:active={isActive}
                      style="background: {hex};"
                      title={hex}
                      aria-label={t("settings.pickCustomColorAria", { hex })}
                      aria-pressed={isActive}
                      onclick={() => onSelectAccentColor(hex)}
                    ></button>
                    <button
                      type="button"
                      class="swatch-remove"
                      title={t("settings.deleteColorTitle", { hex })}
                      aria-label={t("settings.deleteCustomColorAria", { hex })}
                      onclick={() => removeCustomColor(idx)}
                    >
                      <SvgIcon name="Close" size={9} />
                    </button>
                  </div>
                {/each}

                {#if customColors.length < MAX_CUSTOM_COLORS}
                  <button
                    type="button"
                    class="swatch-btn swatch-add"
                    title={t("settings.addCustomColorTitle")}
                    aria-label={t("settings.addCustomColorAria")}
                    aria-expanded={showCustomPicker}
                    onclick={() => {
                      pickerHex = accentColor;
                      showCustomPicker = !showCustomPicker;
                    }}
                  >
                    <SvgIcon name="Plus" size={14} />
                  </button>
                {/if}

                {#each Array.from(
                  {
                    length: Math.max(
                      0,
                      16 - customColors.length - (customColors.length < MAX_CUSTOM_COLORS ? 1 : 0),
                    ),
                  },
                  (_, i) => i,
                ) as slot (slot)}
                  <div class="swatch-btn swatch-empty" aria-hidden="true"></div>
                {/each}
              </div>
            </div>
          </div>

          {#if showCustomPicker}
            <div class="custom-picker-bar">
              <input
                type="color"
                class="color-native"
                aria-label={t("settings.colorPickerAria")}
                bind:value={pickerHex}
              />
              <input
                class="field mono hex-input"
                aria-label={t("settings.colorHexAria")}
                bind:value={pickerHex}
                placeholder="#ff5126"
                onkeydown={(e) => {
                  if (e.key === "Enter") addCustomColor();
                  if (e.key === "Escape") showCustomPicker = false;
                }}
              />
              <button type="button" class="btn btn-primary" onclick={addCustomColor}>{t("common.add")}</button>
              <button type="button" class="btn" onclick={() => (showCustomPicker = false)}>{t("common.cancel")}</button>
            </div>
          {/if}
        {/snippet}

        {#snippet toolsBody()}
          <ToolPackagesPanel
            embedded={true}
            onCatalogSummary={(summary) => {
              toolsSummary = summary;
            }}
          />
        {/snippet}

        {#snippet storageBody()}
          <StoragePathsPanel embedded={true} {storage} onClearTemp={handleClearTemp} />
        {/snippet}

        {#snippet authBody()}
          {#if authLoading}
            <p role="status">{t("settings.designAuthLoading")}</p>
          {:else if authLoadError}
            <p class="auth-load-error" role="alert">{authLoadError}</p>
            <button type="button" class="btn" onclick={() => void loadAuth()}>{t("common.retry")}</button>
          {/if}
          <fieldset class="auth-editor" disabled={!authLoaded || authLoading}>
          {#if authPresets.length > 0}
            <div class="presets-list" use:animateList={{ duration: 230 }}>
              {#each authPresets as preset, idx (`${preset.Name}-${idx}`)}
                <div class="preset-row">
                  <label class="preset-radio">
                    <input
                      type="radio"
                      name="auth-preset"
                      checked={selectedPresetIdx === idx}
                      onchange={() => {
                        if (!authLoaded || authLoading) return;
                        selectedPresetIdx = idx;
                        persistAuth();
                      }}
                    />
                    <span class="preset-name">{preset.Name}</span>
                    <span class="preset-meta">{preset.Url} • {preset.Login}</span>
                  </label>
                  <button class="btn btn-danger" onclick={() => removePreset(idx)}>{t("common.delete")}</button>
                </div>
              {/each}
            </div>
          {/if}

          {#if deletedBackup}
            <div class="undo-bar" role="status">
              <span>{t("settings.authDeletedNotice", { name: deletedBackup.preset.Name })}</span>
              <div class="undo-actions">
                <button type="button" class="btn" onclick={undoRemovePreset}>{t("settings.authUndo")}</button>
                <button
                  type="button"
                  class="btn"
                  aria-label={t("settings.authHideNoticeAria")}
                  onclick={() => (deletedBackup = null)}
                >
                  {t("settings.authHide")}
                </button>
              </div>
            </div>
          {/if}

          <div class="new-preset-grid">
            <input
              class="field"
              bind:value={newName}
              placeholder={t("settings.authNamePlaceholder")}
              aria-label={t("settings.authNameAria")}
            />
            <input
              class="field"
              bind:value={newUrl}
              placeholder={t("settings.authUrlPlaceholder")}
              aria-label={t("settings.authUrlAria")}
            />
            <input
              class="field"
              bind:value={newLogin}
              placeholder={t("settings.authLoginPlaceholder")}
              aria-label={t("settings.authLoginAria")}
            />
            <input
              class="field"
              type="password"
              bind:value={newPassword}
              placeholder={t("settings.authPasswordPlaceholder")}
              aria-label={t("settings.authPasswordAria")}
            />
            <button
              type="button"
              class="btn btn-primary"
              disabled={!authLoaded || authLoading || !newName.trim() || !newUrl.trim()}
              onclick={addPreset}
            >
              {t("common.add")}
            </button>
          </div>
          </fieldset>
        {/snippet}

        {#snippet aboutBody()}
          <div class="row-control">
            <div class="about-brand-col">
              <div class="about-brand-row">
                <BrandMark variant="wordmark" height={20} label="Melcora" />
                <span class="about-version tabular">v{appVersion}</span>
              </div>
              <div class="row-sub">{t("settings.aboutSub")}</div>
            </div>
            <span class="license-pill">GNU GPLv3 (GPL-3.0-only)</span>
          </div>
        {/snippet}

        {@render sectionCard(
          "general",
          "Settings",
          t("settings.catGeneral"),
          t("settings.catGeneralDesc"),
          language.toUpperCase(),
          generalBody,
        )}
        {@render sectionCard(
          "appearance",
          "Layers",
          t("settings.catAppearance"),
          t("settings.catAppearanceDesc"),
          appearanceBadge,
          appearanceBody,
        )}
        {@render sectionCard(
          "themes",
          "Palette",
          t("settings.catThemes"),
          t("settings.catThemesDesc"),
          `${localizeThemeName(activeThemeConfig.id, activeThemeConfig.name)} · ${accentColor.toUpperCase()}`,
          themesBody,
        )}
        {@render sectionCard(
          "tools",
          "Wrench",
          t("settings.catTools"),
          t("settings.catToolsDesc"),
          toolsSummary ? `${toolsSummary.installed}/${toolsSummary.total}` : undefined,
          toolsBody,
        )}
        {@render sectionCard(
          "storage",
          "Folder",
          t("settings.catStorage"),
          t("settings.catStorageDesc"),
          storage ? `${storage.entries.length}` : undefined,
          storageBody,
        )}
        {@render sectionCard(
          "auth",
          "Metadata",
          t("settings.catAuth"),
          t("settings.catAuthDesc"),
          authPresets.length > 0
            ? t("settings.presetsCount", { count: authPresets.length })
            : t("settings.presetsEmpty"),
          authBody,
        )}
        {@render sectionCard(
          "about",
          "Info",
          t("settings.catAbout"),
          t("settings.aboutSub"),
          `v${appVersion}`,
          aboutBody,
        )}
      </div>
    </div>
  </div>
</div>

<style>
  .auth-editor { padding: 0; margin: 0; border: 0; min-width: 0; }
  .auth-load-error { color: var(--danger-ink); overflow-wrap: anywhere; }
  .settings-search { width: min(320px, 42%); }
  .appearance-sample { display: grid; grid-template-columns: 1fr auto; gap: 6px; padding: 16px; margin-bottom: 12px; border: 1px solid var(--border-subtle); border-radius: 12px; background: var(--surface-input); }
  .appearance-sample strong { font-size: 22px; grid-column: 1; }
  .sample-line { height: 6px; width: 70%; background: var(--surface-hover); border-radius: 3px; }
  .sample-chip { color: var(--accent-ink); grid-column: 2; grid-row: 2; align-self: center; }
  .advanced-appearance { margin: 12px 0; }
  .advanced-appearance summary { cursor: pointer; padding: 10px 0; font-size: 13px; }
  .search-empty { padding: 16px; color: var(--text-secondary); }
  .settings-stack { gap: 12px; }
  .row-control, .inline-form, .theme-head-actions { gap: 6px; }

  .settings-scroll {
    height: 100%;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
  }

  .settings-shell {
    width: 100%;
    max-width: 1080px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    height: var(--header-row-height);
    min-height: var(--header-row-height);
  }

  .head-left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }

  .status-badge.error { color: var(--danger-ink); background: var(--danger-soft); border-color: var(--danger-border); }
  .status-badge.idle { color: var(--text-muted); background: transparent; border-color: transparent; }
  .status-badge {
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 12px;
    background: var(--success-soft);
    border: 1px solid var(--success-border);
    color: var(--success-ink);
    white-space: normal;
    overflow-wrap: anywhere;
  }


  .settings-layout {
    display: grid;
    grid-template-columns: 214px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }

  .cat-nav {
    position: sticky;
    top: 4px;
    padding: 6px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .cat-nav-btn {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    font-size: 12.5px;
    font-weight: 500;
    text-align: left;
    transition:
      background-color 150ms var(--ease-standard),
      color 150ms var(--ease-standard),
      border-color 150ms var(--ease-standard);
  }

  .cat-nav-btn:hover {
    background: var(--surface-hover-accent);
    color: var(--text-primary);
  }

  .cat-nav-btn.active {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--text-primary);
    font-weight: 600;
  }

  .cat-nav-btn.active .cat-nav-icon {
    color: var(--accent-ink);
  }

  .cat-nav-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    flex-shrink: 0;
  }

  .cat-nav-label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .cat-nav-badge {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
    background: var(--surface-input);
    padding: 1px 6px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .cat-nav-btn.active .cat-nav-badge {
    color: var(--accent-ink);
  }

  .settings-stack {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .acc-card {
    overflow: hidden;
    transition: border-color 180ms var(--ease-standard);
  }


  .acc-header {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 16px;
    background: transparent;
    border: none;
    color: var(--text-primary);
    text-align: left;
    cursor: pointer;
    transition: background-color 160ms var(--ease-standard);
  }

  .acc-header:hover {
    background: var(--surface-hover-accent);
  }

  .acc-head-left {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
  }

  .acc-icon {
    width: 30px;
    height: 30px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition:
      background-color 180ms var(--ease-standard),
      color 180ms var(--ease-standard),
      border-color 180ms var(--ease-standard);
  }

  .acc-card.is-open .acc-icon {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent-ink);
  }

  .acc-titles {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .acc-title {
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.2;
  }

  .acc-sub {
    font-size: 12px;
    color: var(--text-secondary);
    line-height: 1.25;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .acc-head-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .acc-badge {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    padding: 2px 8px;
    border-radius: 999px;
    max-width: 190px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }



  .acc-collapse {
    display: grid;
    grid-template-rows: 0fr;
    opacity: 0;
    transition:
      grid-template-rows 220ms var(--ease-standard),
      opacity 180ms var(--ease-standard);
  }

  .acc-collapse.open {
    grid-template-rows: 1fr;
    opacity: 1;
  }

  .acc-collapse-inner {
    overflow: hidden;
    min-height: 0;
  }

  .acc-body {
    padding: 12px 16px 15px;
    border-top: 1px solid var(--border-subtle);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .nested-box {
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .theme-divider {
    height: 1px;
    background: var(--border-subtle);
    margin: 2px 0;
  }

  @media (max-width: 860px) {
    .settings-layout {
      grid-template-columns: 1fr;
      gap: 12px;
    }

    .cat-nav {
      position: static;
      flex-direction: row;
      flex-wrap: wrap;
      gap: 4px;
    }

    .cat-nav-btn {
      width: auto;
      flex: 0 1 auto;
      padding: 6px 10px;
    }
  }

  @media (max-width: 560px) {
    .acc-sub,
    .acc-badge {
      display: none;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .acc-collapse,
    .cat-nav-btn {
      transition: none;
    }
  }

  .row-control {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    padding-top: 10px;
    border-top: 1px solid var(--border-subtle);
  }

  .row-control:first-of-type {
    border-top: none;
    padding-top: 0;
  }

  .min-w-0 {
    min-width: 0;
  }

  .row-title {
    font-size: 13px;
    font-weight: 550;
  }

  .row-sub {
    margin-top: 2px;
    font-size: 12px;
    color: var(--text-secondary);
    word-break: break-all;
  }

  .backdrop-note {
    padding: 8px 11px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    line-height: 1.4;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .intensity-control {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }

  .intensity-range {
    width: 150px;
    height: 4px;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .intensity-val {
    min-width: 38px;
    text-align: right;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .inline-form {
    display: flex;
    gap: 8px;
  }

  .theme-block-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .theme-head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .active-theme-tag {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-ink);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    padding: 3px 9px;
    border-radius: 999px;
  }

  .app-themes-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(158px, 1fr));
    gap: 8px;
  }

  .theme-tile {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 6px 8px;
    border-radius: 12px;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-primary);
    text-align: left;
    min-width: 0;
  }

  .theme-tile:hover {
    background: var(--surface-hover-accent);
  }

  .theme-tile.active {
    background: var(--accent-soft);
    border-color: var(--accent-edge);
  }

  .theme-preview {
    width: 34px;
    height: 24px;
    padding: 3px;
    border-radius: 6px;
    border: 1px solid;
    display: inline-flex;
    align-items: stretch;
    flex-shrink: 0;
  }

  .theme-preview-card {
    flex: 1;
    border-radius: 4px;
    padding: 0 3px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 2px;
  }

  .theme-preview-aa {
    font-size: 9px;
    font-weight: 700;
    line-height: 1;
  }

  .theme-preview-bar {
    width: 4px;
    height: 10px;
    border-radius: 2px;
    flex-shrink: 0;
  }

  .theme-tile-name {
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .accent-columns-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .accent-col-card {
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    border-radius: 14px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .accent-col-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .accent-col-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .accent-col-count {
    font-size: 12px;
    font-weight: 600;
    color: var(--accent-ink);
    background: var(--accent-soft);
    padding: 1px 6px;
    border-radius: var(--radius-xs);
  }

  .swatch-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    justify-items: center;
    align-items: center;
  }

  .swatch-wrap {
    position: relative;
    display: inline-flex;
  }

  .swatch-btn {
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 6px;
    border: 1.5px solid transparent;
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition: border-color 120ms ease, opacity 120ms ease;
  }

  .swatch-btn:hover:not(:disabled):not(.swatch-empty) {
    transform: scale(1.06);
  }

  .swatch-btn.active {
    outline: none;
    box-shadow: 0 0 0 2px var(--accent-ink);
    border-color: transparent;
  }

  .rec-mark {
    position: absolute;
    right: 3px;
    bottom: 3px;
    width: 5px;
    height: 5px;
    border-radius: 1.5px;
    pointer-events: none;
  }

  .swatch-add {
    background: var(--surface-panel);
    border: 1.5px solid transparent;
    color: var(--text-secondary);
  }

  .swatch-add:hover {
    background: var(--surface-hover-accent);
    color: var(--accent-ink);
  }

  .swatch-empty {
    background: transparent;
    border: 1px dashed var(--border-subtle);
    opacity: 0.45;
    cursor: default;
    pointer-events: none;
  }

  .swatch-remove {
    position: absolute;
    top: -5px;
    right: -5px;
    width: 15px;
    height: 15px;
    padding: 0;
    border-radius: 999px;
    background: var(--surface-overlay);
    border: 1px solid var(--border-strong);
    color: var(--text-primary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transition: opacity 120ms ease, background-color 120ms ease;
  }

  .swatch-wrap:hover .swatch-remove,
  .swatch-wrap:focus-within .swatch-remove {
    opacity: 1;
  }

  .swatch-remove:hover {
    background: var(--danger);
    color: #ffffff;
    border-color: transparent;
  }

  .custom-picker-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding: 6px 8px;
    border-radius: 14px;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
  }

  .color-native {
    width: 34px;
    height: 30px;
    padding: 0;
    border: 1px solid var(--border-subtle);
    border-radius: 7px;
    background: transparent;
    cursor: pointer;
  }

  .hex-input {
    width: 112px;
  }

  @media (max-width: 720px) {
    .accent-columns-grid {
      grid-template-columns: 1fr;
    }

    .swatch-grid {
      grid-template-columns: repeat(8, minmax(0, 1fr));
    }
  }

  .name-input {
    width: 170px;
  }

  .presets-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .preset-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 8px;
    border-radius: 14px;
    background: var(--surface-input);
  }

  .preset-radio {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 12.5px;
  }

  .preset-name {
    font-weight: 600;
  }

  .preset-meta {
    color: var(--text-secondary);
    font-size: 12px;
  }

  .new-preset-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(110px, 1fr)) auto;
    gap: 8px;
  }

  .undo-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    border-radius: 14px;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    font-size: 12px;
  }

  .undo-actions {
    display: flex;
    gap: 6px;
  }

  @media (max-width: 720px) {
    .new-preset-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .new-preset-grid > button {
      grid-column: 1 / -1;
    }
  }

  @media (max-width: 480px) {
    .new-preset-grid {
      grid-template-columns: 1fr;
    }
  }

  .about-brand-col {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .about-brand-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .about-version {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .license-pill {
    font-size: 12px;
    color: var(--text-secondary);
    padding: 3px 9px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
  }
</style>
