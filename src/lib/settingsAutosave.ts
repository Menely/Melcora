import { mergeSettingsDraft } from "./settingsDraft";
import type { AppSettings } from "./types";

export interface SettingsSaveApi {
  saveSettings: (settings: AppSettings) => Promise<[AppSettings, boolean]>;
}

/**
 * Coordinates snapshot hydration (`mergeSettingsDraft`), 150ms debounced autosave,
 * explicit immediate persistence, `beforeunload` flushing, and disposal protection.
 */
export class ToolSettingsSync {
  private synced = false;
  private previousSettings: AppSettings | null = null;
  private lastSavedSig = "";
  private timer: ReturnType<typeof setTimeout> | null = null;
  private pending: AppSettings | null = null;
  private disposed = false;

  constructor(
    private readonly saveApi: SettingsSaveApi,
    private readonly onSaved: (saved: AppSettings) => void,
    private readonly onError?: (error: unknown) => void,
    private readonly debounceMs = 150,
  ) {}

  get isSynced(): boolean {
    return this.synced;
  }

  /** Merges an incoming server settings snapshot with local uncommitted edits. */
  syncIncoming(
    incoming: AppSettings | undefined,
    localDraft: AppSettings,
    applySnapshot: (effective: AppSettings) => void,
  ): boolean {
    if (!incoming || incoming === this.previousSettings) return false;
    const effective = mergeSettingsDraft(this.previousSettings, incoming, localDraft);
    this.clearTimer();
    this.pending = null;
    this.previousSettings = incoming;
    applySnapshot(effective);
    this.synced = true;
    this.lastSavedSig = JSON.stringify(incoming);
    return true;
  }

  /** Schedules an autosave when the serialized local snapshot diverges from the last saved version. */
  scheduleSave(next: AppSettings | null): void {
    if (!this.synced || !next || this.disposed) return;
    const sig = JSON.stringify(next);
    if (sig === this.lastSavedSig) return;
    this.pending = next;
    this.clearTimer();
    this.timer = setTimeout(() => {
      this.timer = null;
      const toSave = this.pending;
      this.pending = null;
      if (!toSave || this.disposed) return;
      void this.commitSave(toSave, sig);
    }, this.debounceMs);
  }

  /** Immediately persists the given snapshot (e.g. before starting a tool batch). */
  async persistNow(next: AppSettings | null): Promise<void> {
    this.clearTimer();
    this.pending = null;
    if (!next || this.disposed) return;
    const sig = JSON.stringify(next);
    if (sig === this.lastSavedSig) return;
    await this.commitSave(next, sig);
  }

  /** Synchronously dispatches any buffered changes before unload or component disposal. */
  flush(): void {
    this.clearTimer();
    if (!this.pending || this.disposed) return;
    const toSave = this.pending;
    this.pending = null;
    const sig = JSON.stringify(toSave);
    void this.commitSave(toSave, sig);
  }

  /** Flushes remaining changes, detaches listeners, and ignores future async replies. */
  dispose(): void {
    this.flush();
    this.disposed = true;
    this.clearTimer();
    this.pending = null;
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }

  private async commitSave(snapshot: AppSettings, sig: string): Promise<void> {
    if (typeof this.saveApi?.saveSettings !== "function") return;
    this.lastSavedSig = sig;
    try {
      const [saved] = await this.saveApi.saveSettings(snapshot);
      if (this.disposed) return;
      this.onSaved(saved);
    } catch (error) {
      if (this.disposed) return;
      this.lastSavedSig = "";
      this.onError?.(error);
    }
  }
}
