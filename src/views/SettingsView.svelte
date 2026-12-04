<script lang="ts">
  import { onMount } from "svelte";
  import BrandMark from "../components/BrandMark.svelte";
  import CustomSelect, { type SelectOption } from "../components/CustomSelect.svelte";
  import SvgIcon from "../components/SvgIcon.svelte";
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
  import type { AppSettings, AuthPreset } from "../lib/types";

  let {
    settings,
    appVersion = "0.0.1",
    tempDir = "",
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
    tempDir?: string;
    osFamily?: string;
    backdropActive?: boolean;
    appThemeId?: AppThemeId;
    accentColor?: string;
    onSelectAppTheme?: (theme: AppThemeId) => void;
    onSelectAccentColor?: (hex: string) => void;
    onSettingsSaved?: (s: AppSettings, active: boolean) => void;
  } = $props();

  const MACOS_BACKDROP_OPTIONS: SelectOption[] = [
    { value: 0, label: "Подложка (UnderWindow)" },
    { value: 1, label: "Sidebar" },
    { value: 2, label: "Матовое стекло (HUD)" },
    { value: 4, label: "Popover" },
    { value: 5, label: "Насыщенное (FullScreenUI)" },
    { value: 6, label: "Liquid Glass (macOS 26+)" },
    { value: 3, label: "Без эффекта" },
  ];

  const ATMOSPHERE_OPTIONS = ["Нет", "Аврора", "Зерно", "Аврора + зерно"] as const;

  let draftAppName = $state("");
  let themeIndex = $state(2);
  let backdropIndex = $state(2);
  let backdropIntensity = $state(50);
  let backdropAtmosphere = $state(0);
  let backdropImagePath = $state("");
  let backdropImageBlur = $state(18);
  let backdropImageOpacity = $state(35);
  let isApplyingBackdropImage = $state(false);
  let rememberWindowSize = $state(false);
  let statusMsg = $state("");

  let customColors = $state<string[]>(loadCustomColors());
  let showCustomPicker = $state(false);
  let pickerHex = $state(DEFAULT_ACCENT_COLOR);

  let activeThemeConfig = $derived(APP_THEMES[appThemeId] ?? APP_THEMES[DEFAULT_APP_THEME]);
  let isLightMode = $derived.by(() => {
    const prefersDark =
      typeof window !== "undefined"
        ? (window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true)
        : true;
    return themeIndex === 0 || (themeIndex === 2 && !prefersDark);
  });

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
      statusMsg = "Укажите корректный HEX-цвет (например #7fc7ff)";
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
    draftAppName = settings.AppName;
    themeIndex = settings.SelectedThemeIndex;
    backdropIndex = settings.SelectedBackdropIndex;
    backdropIntensity = settings.BackdropIntensity ?? 50;
    backdropAtmosphere = settings.BackdropAtmosphere ?? 0;
    backdropImagePath = settings.BackdropImagePath ?? "";
    backdropImageBlur = settings.BackdropImageBlur ?? 18;
    backdropImageOpacity = settings.BackdropImageOpacity ?? 35;
    rememberWindowSize = settings.RememberWindowSize;
  });

  onMount(async () => {
    try {
      const auth = await api.getAuthState();
      authPresets = auth.presets;
      selectedPresetIdx = auth.selectedIndex;
    } catch {
      authPresets = [];
    }
  });

  async function saveAppearanceAndName() {
    const next: AppSettings = {
      ...settings,
      AppName: draftAppName.trim() || "Melcora",
      SelectedThemeIndex: themeIndex,
      SelectedBackdropIndex: backdropIndex,
      BackdropIntensity: backdropIntensity,
      BackdropAtmosphere: backdropAtmosphere,
      BackdropImagePath: backdropImagePath,
      BackdropImageBlur: backdropImageBlur,
      BackdropImageOpacity: backdropImageOpacity,
      RememberWindowSize: rememberWindowSize,
    };
    try {
      const [saved, active] = await api.saveSettings(next);
      onSettingsSaved(saved, active);
      statusMsg = "Настройки сохранены";
    } catch (err) {
      statusMsg = `Ошибка сохранения: ${String(err)}`;
    }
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
    if (isApplyingBackdropImage) return;
    const picked = await pickFilesDialog(
      [
        {
          name: "Изображения (PNG, JPG, WebP, AVIF, GIF, BMP)",
          extensions: ["png", "jpg", "jpeg", "webp", "avif", "gif", "bmp"],
        },
      ],
      false,
    );
    if (picked.length === 0) return;
    isApplyingBackdropImage = true;
    try {
      const [saved] = await api.setBackdropImage(picked[0]);
      backdropImagePath = saved.BackdropImagePath ?? "";
      onSettingsSaved(saved, backdropActive);
      statusMsg = "Фоновое изображение установлено";
    } catch (err) {
      statusMsg = `Ошибка загрузки обоев: ${String(err)}`;
    } finally {
      isApplyingBackdropImage = false;
    }
  }

  async function handleClearBackdropImage() {
    if (isApplyingBackdropImage) return;
    isApplyingBackdropImage = true;
    try {
      const saved = await api.clearBackdropImage();
      backdropImagePath = "";
      onSettingsSaved(saved, backdropActive);
      statusMsg = "Фоновое изображение убрано";
    } catch (err) {
      statusMsg = `Ошибка удаления обоев: ${String(err)}`;
    } finally {
      isApplyingBackdropImage = false;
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
    await api.applyAppearance(themeIndex, backdropIndex, backdropIntensity);
    await saveAppearanceAndName();
  }

  async function handleClearTemp() {
    try {
      const count = await api.clearTempDirectory();
      statusMsg = `Удалено временных объектов: ${count}`;
    } catch (err) {
      statusMsg = `Не удалось очистить temp: ${String(err)}`;
    }
  }

  async function addPreset() {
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
    if (!deletedBackup) return;
    const { preset, index, prevSelected } = deletedBackup;
    const next = [...authPresets];
    next.splice(Math.min(index, next.length), 0, preset);
    authPresets = next;
    selectedPresetIdx = prevSelected >= 0 && prevSelected < next.length ? prevSelected : index;
    deletedBackup = null;
    await persistAuth();
  }

  async function persistAuth() {
    try {
      await api.saveAuthState({
        presets: authPresets,
        selectedIndex: selectedPresetIdx,
      });
      statusMsg = "Пресеты авторизации сохранены";
    } catch (err) {
      statusMsg = `Ошибка шифрования: ${String(err)}`;
    }
  }
</script>

<div class="settings-scroll scroll-area">
  <div class="settings-page">
    <header class="page-head">
      <h2>Настройки</h2>
      {#if statusMsg}
        <span class="status-badge">{statusMsg}</span>
      {/if}
    </header>

    <div class="section-label">Внешний вид</div>
    <section class="settings-card module-card">
      <div class="row-control">
        <div>
          <div class="row-title">Режим оформления</div>
          <div class="row-sub">Переключает светлую, тёмную или системную палитру</div>
        </div>
        <div class="segmented" use:slidingPill={themeIndex}>
          {#each ["Светлая", "Тёмная", "Системная"] as label, idx (idx)}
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

      <div class="row-control">
        <div>
          <div class="row-title">Эффект материала окна</div>
          <div class="row-sub">
            {#if osFamily === "windows"}
              Acrylic, Glass Blur (прозрачное стекло DWM) или сплошной фон
            {:else if osFamily === "macos"}
              Материалы NSVisualEffectView, Liquid Glass (macOS 26+) или сплошной фон
            {:else}
              Сплошной фон или прозрачный буфер для размытия композитором (KDE/Hyprland/Picom)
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
              Без эффекта
            </button>
          </div>
        {:else if osFamily === "macos"}
          <CustomSelect
            ariaLabel="Материал окна macOS"
            options={MACOS_BACKDROP_OPTIONS}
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
              Прозрачный буфер
            </button>
            <button
              type="button"
              class="seg-btn accent-active"
              class:active={backdropIndex !== 2}
              onclick={() => previewAppearance(themeIndex, 3)}
            >
              Сплошной фон
            </button>
          </div>
        {/if}
      </div>

      {#if hasActiveWindowMaterial}
        <div class="row-control">
          <div>
            <label class="row-title" for="backdrop-intensity-range">Интенсивность эффекта</label>
            <div class="row-sub">Плотность тонирования поверх прозрачности, Blur или Acrylic</div>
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
          <div class="row-title">Атмосфера фона</div>
          <div class="row-sub">
            Свечение «Аврора» и тактильная микротекстура зерна (работают на Windows, Linux и macOS)
          </div>
        </div>
        <div class="segmented" use:slidingPill={backdropAtmosphere}>
          {#each ATMOSPHERE_OPTIONS as label, idx (idx)}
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

      <div class="row-control">
        <div class="min-w-0">
          <div class="row-title">Пользовательские обои</div>
          <div class="row-sub">
            {#if backdropImagePath.trim()}
              Активно портативное изображение ({backdropImagePath}) — работает на всех ОС
            {:else}
              Размытое фоновое изображение внутри окна (PNG, JPG, WebP, AVIF, GIF, BMP до 25 МБ)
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
            {backdropImagePath.trim() ? "Заменить обои..." : "Выбрать изображение..."}
          </button>
          {#if backdropImagePath.trim()}
            <button
              type="button"
              class="btn btn-danger"
              disabled={isApplyingBackdropImage}
              onclick={handleClearBackdropImage}
            >
              Убрать
            </button>
          {/if}
        </div>
      </div>

      {#if backdropImagePath.trim()}
        <div class="row-control">
          <div>
            <label class="row-title" for="backdrop-img-blur-range">Размытие обоев</label>
            <div class="row-sub">Радиус мягкого размытия фоновой картинки (0 — чёткое изображение)</div>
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
            <label class="row-title" for="backdrop-img-opacity-range">Прозрачность обоев</label>
            <div class="row-sub">Видимость пользовательского изображения под панелями интерфейса</div>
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
      {/if}

      {#if osFamily !== "windows" && osFamily !== "macos" && backdropIndex === 2}
        <div class="backdrop-note">
          {#if backdropActive}
            Прозрачный буфер WebKitGTK активен. Само размытие (аналог Acrylic) выполняется композитором:
            в KDE Plasma через правило окна «Размытие позади» для <code>melcora</code>, в Hyprland через
            <code>blur</code> или в GNOME с расширением Blur My Shell.
          {:else}
            Для активации прозрачного буфера WebKitGTK требуется перезапуск приложения. После перезапуска
            размытие фона (аналог Acrylic) обеспечит композитор (KDE KWin, Hyprland, SwayFX или GNOME Blur My Shell).
          {/if}
        </div>
      {/if}

      <div class="row-control">
        <div>
          <label class="row-title" for="settings-remember-window">Сохранять размер и положение окна</label>
          <div class="row-sub">Если выключено, программа всегда открывается в размере по умолчанию (1200×805)</div>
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

      <div class="row-control">
        <div>
          <label class="row-title" for="settings-app-name">Название программы</label>
          <div class="row-sub">Выводится в заголовке окна и на главной странице</div>
        </div>
        <div class="inline-form">
          <input
            id="settings-app-name"
            class="field name-input"
            bind:value={draftAppName}
            placeholder="Melcora"
          />
          <button type="button" class="btn btn-primary" onclick={saveAppearanceAndName}>Применить</button>
        </div>
      </div>
    </section>

    <section class="settings-card module-card">
      <div class="theme-block-head">
        <div class="theme-title-group">
          <span class="theme-head-icon"><SvgIcon name="Palette" size={20} /></span>
          <div>
            <div class="row-title">Цветовая тема приложения</div>
            <div class="row-sub">{activeThemeConfig.desc}</div>
          </div>
        </div>
        <div class="theme-head-actions">
          {#if appThemeId !== DEFAULT_APP_THEME}
            <button
              type="button"
              class="btn btn-icon"
              title="Сбросить тему по умолчанию"
              aria-label="Сбросить цветовую тему к стандартной"
              onclick={() => chooseAppTheme(DEFAULT_APP_THEME)}
            >
              <SvgIcon name="Reset" size={16} strokeWidth={2.25} />
            </button>
          {/if}
          <span class="active-theme-tag">{activeThemeConfig.name}</span>
        </div>
      </div>

      <div class="app-themes-grid" role="group" aria-label="Цветовые темы приложения">
        {#each APP_THEME_LIST as theme (theme.id)}
          {@const preview = isLightMode ? theme.light : theme.dark}
          {@const previewAccent = theme.recommendedAccents[0] ?? DEFAULT_ACCENT_COLOR}
          {@const previewRoles = buildThemeSurfaceRoles(preview, previewAccent, isLightMode, theme.id === "oled")}
          <button
            type="button"
            class="theme-tile"
            class:active={appThemeId === theme.id}
            title={`${theme.name} — ${theme.desc}`}
            aria-label={theme.name}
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
                <span class="theme-preview-aa">Аа</span>
                <span class="theme-preview-bar" style="background: {previewAccent};"></span>
              </span>
            </span>
            <span class="theme-tile-name">{theme.name}</span>
          </button>
        {/each}
      </div>
    </section>

    <section class="settings-card module-card">
      <div class="theme-block-head">
        <div>
          <div class="row-title">Акцентный цвет</div>
          <div class="row-sub">Меткой обозначены оттенки, подходящие к выбранной теме</div>
        </div>
        <div class="theme-head-actions">
          {#if accentColor.toLowerCase() !== DEFAULT_ACCENT_COLOR}
            <button
              type="button"
              class="btn btn-icon"
              title="Сбросить акцентный цвет"
              aria-label="Сбросить акцентный цвет по умолчанию"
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
          { title: "Пастельные", presets: PASTEL_PRESETS },
          { title: "Стандартные", presets: STANDARD_PRESETS },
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
                  title={isRec ? `${hex} (рекомендован для темы)` : hex}
                  aria-label={`Выбрать цвет ${hex}`}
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
            <span class="accent-col-title">Мои цвета</span>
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
                  aria-label={`Выбрать свой цвет ${hex}`}
                  aria-pressed={isActive}
                  onclick={() => onSelectAccentColor(hex)}
                ></button>
                <button
                  type="button"
                  class="swatch-remove"
                  title={`Удалить цвет ${hex}`}
                  aria-label={`Удалить цвет ${hex}`}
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
                title="Добавить свой цвет"
                aria-label="Добавить свой акцентный цвет"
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
            aria-label="Палитра выбора цвета"
            bind:value={pickerHex}
          />
          <input
            class="field mono hex-input"
            aria-label="HEX-код цвета"
            bind:value={pickerHex}
            placeholder="#ff5126"
            onkeydown={(e) => {
              if (e.key === "Enter") addCustomColor();
              if (e.key === "Escape") showCustomPicker = false;
            }}
          />
          <button type="button" class="btn btn-primary" onclick={addCustomColor}>Добавить</button>
          <button type="button" class="btn" onclick={() => (showCustomPicker = false)}>Отмена</button>
        </div>
      {/if}
    </section>

    <div class="section-label">Портативность и хранение</div>
    <section class="settings-card module-card">
      <div class="row-control">
        <div class="min-w-0">
          <div class="row-title">Временная директория</div>
          <div class="row-sub mono">{tempDir || "temp/ рядом с программой"}</div>
        </div>
        {#if tempDir}
          <button class="btn" onclick={() => api.openPathInShell(tempDir, false)}>
            <SvgIcon name="Folder" size={14} />
            <span>Открыть</span>
          </button>
        {/if}
      </div>

      <div class="row-control">
        <div>
          <div class="row-title">Очистить временные файлы</div>
          <div class="row-sub">Удаляет остаточные профили утилит, не трогая профиль WebView2</div>
        </div>
        <button class="btn" onclick={handleClearTemp}>
          <SvgIcon name="Trash" size={14} />
          <span>Очистить temp/</span>
        </button>
      </div>
    </section>

    <div class="section-label">Учётные пресеты (AES-256-GCM)</div>
    <section class="settings-card module-card">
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
                    selectedPresetIdx = idx;
                    persistAuth();
                  }}
                />
                <span class="preset-name">{preset.Name}</span>
                <span class="preset-meta">{preset.Url} • {preset.Login}</span>
              </label>
              <button class="btn btn-danger" onclick={() => removePreset(idx)}>Удалить</button>
            </div>
          {/each}
        </div>
      {/if}

      {#if deletedBackup}
        <div class="undo-bar" role="status">
          <span>Пресет «{deletedBackup.preset.Name}» удалён.</span>
          <div class="undo-actions">
            <button type="button" class="btn" onclick={undoRemovePreset}>Отменить</button>
            <button
              type="button"
              class="btn"
              aria-label="Скрыть уведомление об удалении"
              onclick={() => (deletedBackup = null)}
            >
              Скрыть
            </button>
          </div>
        </div>
      {/if}

      <div class="new-preset-grid">
        <input
          class="field"
          bind:value={newName}
          placeholder="Название"
          aria-label="Название учётного пресета"
        />
        <input
          class="field"
          bind:value={newUrl}
          placeholder="URL / домен"
          aria-label="URL или домен учётного пресета"
        />
        <input
          class="field"
          bind:value={newLogin}
          placeholder="Логин"
          aria-label="Логин учётного пресета"
        />
        <input
          class="field"
          type="password"
          bind:value={newPassword}
          placeholder="Пароль"
          aria-label="Пароль учётного пресета"
        />
        <button
          type="button"
          class="btn btn-primary"
          disabled={!newName.trim() || !newUrl.trim()}
          onclick={addPreset}
        >
          Добавить
        </button>
      </div>
    </section>

    <div class="section-label">О программе</div>
    <section class="settings-card module-card">
      <div class="row-control">
        <div class="about-brand-col">
          <div class="about-brand-row">
            <BrandMark variant="wordmark" height={20} label="Melcora" />
            <span class="about-version tabular">v{appVersion}</span>
          </div>
          <div class="row-sub">Rust + Tauri v2 + Svelte 5 • Портативная редакция</div>
        </div>
        <span class="license-pill">GNU GPLv3 (GPL-3.0-only)</span>
      </div>
    </section>
  </div>
</div>

<style>
  .settings-scroll {
    height: 100%;
    padding: var(--layout-top) var(--layout-inset) var(--layout-inset);
  }

  .settings-page {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--card-gap);
  }

  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    height: var(--header-row-height);
    min-height: var(--header-row-height);
  }

  h2 {
    margin: 0;
    font-size: 24px;
    font-weight: 700;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }

  .section-label {
    font-size: 13px;
    font-weight: 600;
    color: var(--text-primary);
    margin-top: 6px;
  }

  .status-badge {
    padding: 4px 10px;
    border-radius: 999px;
    font-size: 11.5px;
    background: var(--success-soft);
    border: 1px solid var(--success-border);
    color: var(--success-ink);
  }

  .settings-card {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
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
    font-size: 11.5px;
    color: var(--text-secondary);
    word-break: break-all;
  }

  .backdrop-note {
    padding: 8px 11px;
    border-radius: var(--radius-sm);
    font-size: 11.5px;
    line-height: 1.4;
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
    color: var(--text-secondary);
  }

  .backdrop-note code {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 11px;
    color: var(--text-primary);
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

  .theme-title-group {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .theme-head-icon {
    width: 24px;
    height: 24px;
    color: var(--accent-ink);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .theme-head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .active-theme-tag {
    font-size: 11.5px;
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
    font-size: 11px;
    font-weight: 600;
    color: var(--text-secondary);
  }

  .accent-col-count {
    font-size: 10.5px;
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
    font-size: 11.5px;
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
    font-size: 11.5px;
    color: var(--text-secondary);
    padding: 3px 9px;
    border-radius: var(--radius-sm);
    background: var(--surface-input);
    border: 1px solid var(--border-subtle);
  }
</style>
