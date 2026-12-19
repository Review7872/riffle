import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  BuiltinSources,
  PreviewResult,
  RescanReport,
  Settings,
  SourceInfo,
  SourcePatch,
} from "../../types";
import { t } from "../../i18n";
import { translateError } from "../../errors";
import { builtinSourceLabel } from "./sourceLabels";
import { Icon, SettingRow, ToggleSwitch, type IconName } from "../../components/ui";

interface SourceEdit {
  recursive: boolean;
  include: string;
  exclude: string;
}

interface Notice {
  kind: "ok" | "error";
  text: string;
}

type BuiltinKey = keyof BuiltinSources;

function parseExts(text: string): string[] {
  return text
    .split(/[,，\s]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function toEdit(source: SourceInfo): SourceEdit {
  return {
    recursive: source.recursive ?? true,
    include: source.include_ext.join(", "),
    exclude: source.exclude_ext.join(", "),
  };
}

function builtinIcon(type: SourceInfo["source_type"]): IconName {
  switch (type) {
    case "start_menu_user":
      return "sparkles";
    case "start_menu_system":
      return "layers";
    case "desktop":
      return "monitor";
    default:
      return "grid";
  }
}

function builtinKey(type: SourceInfo["source_type"]): BuiltinKey {
  switch (type) {
    case "start_menu_user":
      return "start_menu_user";
    case "start_menu_system":
      return "start_menu_system";
    case "desktop":
      return "desktop";
    default:
      return "uwp";
  }
}

export default function SourcesTab({ settings }: { settings: Settings }) {
  const [sources, setSources] = useState<SourceInfo[]>([]);
  const [edits, setEdits] = useState<Record<string, SourceEdit>>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [pendingFolder, setPendingFolder] = useState<{ path: string; count: number } | null>(null);

  const refreshSources = useCallback(async () => {
    try {
      const list = await invoke<SourceInfo[]>("list_sources");
      setSources(list);
      const nextEdits: Record<string, SourceEdit> = {};
      for (const src of list) {
        if (!src.builtin && src.source_type === "folder") {
          nextEdits[src.id] = toEdit(src);
        }
      }
      setEdits(nextEdits);
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    }
  }, []);

  useEffect(() => {
    void refreshSources();
  }, [refreshSources, settings]);

  const builtin = sources.filter((s) => s.builtin);
  const manual = sources.filter((s) => !s.builtin);

  const toggleBuiltin = async (key: BuiltinKey, value: boolean) => {
    setBusy(`builtin:${key}`);
    setNotice(null);
    try {
      const nextSources: BuiltinSources = { ...settings.sources, [key]: value };
      await invoke<Settings>("update_settings", {
        settings: { ...settings, sources: nextSources },
      });
      await refreshSources();
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    } finally {
      setBusy(null);
    }
  };

  const addFile = async () => {
    setNotice(null);
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: t("addFileDialogTitle"),
      });
      if (!selected || typeof selected !== "string") return;
      setBusy("add");
      const info = await invoke<SourceInfo>("add_source_file", { path: selected });
      await refreshSources();
      setNotice({ kind: "ok", text: t("sourceAdded", { name: info.label }) });
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    } finally {
      setBusy(null);
    }
  };

  const addFolder = async () => {
    setNotice(null);
    try {
      const selected = await open({
        multiple: false,
        directory: true,
        title: t("addFolderDialogTitle"),
      });
      if (!selected || typeof selected !== "string") return;
      setBusy("add");
      const preview = await invoke<PreviewResult>("preview_folder", {
        path: selected,
        recursive: true,
      });
      if (preview.overflow) {
        setBusy(null);
        setPendingFolder({ path: selected, count: preview.count });
        return;
      }
      const info = await invoke<SourceInfo>("add_source_folder", {
        path: selected,
        recursive: true,
        force: false,
      });
      await refreshSources();
      setNotice({ kind: "ok", text: t("sourceAdded", { name: info.label }) });
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    } finally {
      setBusy(null);
    }
  };

  const forceAddFolder = async () => {
    if (!pendingFolder) return;
    const { path } = pendingFolder;
    setPendingFolder(null);
    setBusy("add");
    setNotice(null);
    try {
      const info = await invoke<SourceInfo>("add_source_folder", {
        path,
        recursive: true,
        force: true,
      });
      await refreshSources();
      setNotice({ kind: "ok", text: t("sourceAdded", { name: info.label }) });
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    } finally {
      setBusy(null);
    }
  };

  const toggleManual = async (source: SourceInfo, enabled: boolean) => {
    setBusy(`toggle:${source.id}`);
    setNotice(null);
    try {
      const patch: SourcePatch = { enabled };
      await invoke<SourceInfo>("update_source", { id: source.id, patch });
      await refreshSources();
    } catch (error) {
      setNotice({ kind: "error", text: `${t("sourceSaveFailed")}: ${translateError(error)}` });
    } finally {
      setBusy(null);
    }
  };

  const saveManual = async (source: SourceInfo) => {
    const edit = edits[source.id];
    if (!edit) return;
    setBusy(`save:${source.id}`);
    setNotice(null);
    try {
      const patch: SourcePatch = {
        recursive: edit.recursive,
        include_ext: parseExts(edit.include),
        exclude_ext: parseExts(edit.exclude),
      };
      await invoke<SourceInfo>("update_source", { id: source.id, patch });
      await refreshSources();
      setNotice({ kind: "ok", text: t("sourceSaved") });
    } catch (error) {
      setNotice({ kind: "error", text: `${t("sourceSaveFailed")}: ${translateError(error)}` });
    } finally {
      setBusy(null);
    }
  };

  const removeManual = async (source: SourceInfo) => {
    if (!window.confirm(t("confirmRemoveSource", { name: source.label }))) return;
    setBusy(`remove:${source.id}`);
    setNotice(null);
    try {
      await invoke("remove_source", { id: source.id });
      await refreshSources();
      setNotice({ kind: "ok", text: t("sourceRemoved") });
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    } finally {
      setBusy(null);
    }
  };

  const runRescan = async (sourceId: string | null) => {
    setBusy(sourceId ? `rescan:${sourceId}` : "all");
    setNotice(null);
    try {
      const report = await invoke<RescanReport>("rescan", { sourceId });
      await refreshSources();
      setNotice({ kind: "ok", text: t("scanDone", { count: report.total_items }) });
    } catch (error) {
      setNotice({ kind: "error", text: `${t("rescanFailed")}: ${translateError(error)}` });
    } finally {
      setBusy(null);
    }
  };

  const busyAny = busy !== null;

  return (
    <section className="tab">
      <header className="tab__header">
        <h2 className="tab__title">{t("sourcesTitle")}</h2>
        <p className="tab__subtitle">{t("sourcesDesc")}</p>
      </header>

      {notice && (
        <div className={`notice notice--${notice.kind}`}>
          <Icon name={notice.kind === "ok" ? "check" : "alert"} size={15} />
          <span>{notice.text}</span>
        </div>
      )}

      <div className="card">
        <div className="card__title">{t("builtinSourcesTitle")}</div>
        {builtin.map((source) => (
          <SettingRow
            key={source.id}
            icon={builtinIcon(source.source_type)}
            title={builtinSourceLabel(source.source_type)}
            desc={t("itemCount", { count: source.item_count })}
          >
            <ToggleSwitch
              checked={source.enabled}
              disabled={busyAny}
              label={builtinSourceLabel(source.source_type)}
              onChange={(checked) => void toggleBuiltin(builtinKey(source.source_type), checked)}
            />
          </SettingRow>
        ))}
      </div>

      <div className="card">
        <div className="card__head">
          <div>
            <div className="card__title">{t("manualSourcesTitle")}</div>
            <div className="card__desc">{t("manualSourcesDesc")}</div>
          </div>
          <div className="card__actions">
            <button type="button" className="btn btn--primary" disabled={busyAny} onClick={() => void addFile()}>
              <Icon name="file" size={15} />
              <span>{t("addFile")}</span>
            </button>
            <button type="button" className="btn btn--primary" disabled={busyAny} onClick={() => void addFolder()}>
              <Icon name="folder" size={15} />
              <span>{t("addFolder")}</span>
            </button>
            <button type="button" className="btn" disabled={busyAny} onClick={() => void runRescan(null)}>
              <Icon name="refresh" size={15} className={busy === "all" ? "spin" : ""} />
              <span>{busy === "all" ? t("scanning") : t("rescanAll")}</span>
            </button>
          </div>
        </div>

        {manual.length === 0 && (
          <div className="empty empty--rich">
            <span className="empty__tile">
              <Icon name="folder" size={22} />
            </span>
            <span>{t("noManualSources")}</span>
          </div>
        )}

        <div className="source-list">
          {manual.map((source) => {
            const edit = edits[source.id];
            return (
              <div className="source-card" key={source.id}>
                <div className="source-card__top">
                  <span className="setting-row__tile source-card__tile">
                    <Icon name={source.source_type === "folder" ? "folder" : "file"} size={18} />
                  </span>
                  <div className="source-card__info">
                    <div className="source-card__name">
                      <span>{source.label}</span>
                      <span className="badge">
                        {source.source_type === "folder" ? t("sourceFolder") : t("sourceFile")}
                      </span>
                      <span className="source-card__count">{t("itemCount", { count: source.item_count })}</span>
                    </div>
                    <div className="source-card__path" title={source.path ?? ""}>
                      {source.path}
                    </div>
                  </div>
                  <div className="source-card__actions">
                    <ToggleSwitch
                      small
                      checked={source.enabled}
                      disabled={busyAny}
                      label={`${t("enabled")}: ${source.label}`}
                      onChange={(checked) => void toggleManual(source, checked)}
                    />
                    <button
                      type="button"
                      className="btn btn--small btn--icon"
                      title={t("rescan")}
                      aria-label={t("rescan")}
                      disabled={busyAny}
                      onClick={() => void runRescan(source.id)}
                    >
                      <Icon name="refresh" size={15} className={busy === `rescan:${source.id}` ? "spin" : ""} />
                    </button>
                    <button
                      type="button"
                      className="btn btn--small btn--icon btn--danger"
                      title={t("removeSource")}
                      aria-label={t("removeSource")}
                      disabled={busyAny}
                      onClick={() => void removeManual(source)}
                    >
                      <Icon name="trash" size={15} />
                    </button>
                  </div>
                </div>

                {source.source_type === "folder" && edit && (
                  <div className="source-card__editor">
                    <div className="source-card__toggle-row">
                      <ToggleSwitch
                        small
                        checked={edit.recursive}
                        label={t("recursive")}
                        onChange={(checked) =>
                          setEdits((prev) => ({
                            ...prev,
                            [source.id]: { ...edit, recursive: checked },
                          }))
                        }
                      />
                      <span>{t("recursive")}</span>
                    </div>
                    <div className="source-card__grid">
                      <div className="form-field">
                        <label className="form-field__label">{t("includeExt")}</label>
                        <input
                          className="input"
                          value={edit.include}
                          placeholder=".mp3, .mp4"
                          onChange={(e) =>
                            setEdits((prev) => ({
                              ...prev,
                              [source.id]: { ...edit, include: e.target.value },
                            }))
                          }
                        />
                      </div>
                      <div className="form-field">
                        <label className="form-field__label">{t("excludeExt")}</label>
                        <input
                          className="input"
                          value={edit.exclude}
                          placeholder=".tmp, .log"
                          onChange={(e) =>
                            setEdits((prev) => ({
                              ...prev,
                              [source.id]: { ...edit, exclude: e.target.value },
                            }))
                          }
                        />
                      </div>
                    </div>
                    <div className="source-card__editor-actions">
                      <button
                        type="button"
                        className="btn btn--small btn--primary"
                        disabled={busyAny}
                        onClick={() => void saveManual(source)}
                      >
                        <Icon name="check" size={14} />
                        <span>{busy === `save:${source.id}` ? t("saving") : t("saveSource")}</span>
                      </button>
                    </div>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {pendingFolder && (
        <div className="modal-backdrop" role="dialog" aria-modal="true">
          <div className="modal">
            <div className="modal__header">
              <span className="modal__tile modal__tile--warn">
                <Icon name="alert" size={20} />
              </span>
              <div>
                <h3>{t("folderTooManyTitle")}</h3>
                <div className="modal__sub">{pendingFolder.path}</div>
              </div>
            </div>
            <p className="modal__body">{t("folderTooManyBody", { count: pendingFolder.count })}</p>
            <div className="modal__actions">
              <button type="button" className="btn" onClick={() => setPendingFolder(null)}>
                {t("cancel")}
              </button>
              <button type="button" className="btn btn--primary" onClick={() => void forceAddFolder()}>
                {t("forceAdd")}
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
