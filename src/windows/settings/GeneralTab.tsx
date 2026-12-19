import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open, save as saveFile } from "@tauri-apps/plugin-dialog";
import type { FontInfo, Settings } from "../../types";
import { t } from "../../i18n";
import { errorCode, translateError } from "../../errors";
import {
  Icon,
  Segmented,
  Select,
  SettingRow,
  SkinPreview,
  ToggleSwitch,
  type SelectOption,
} from "../../components/ui";

interface Draft {
  hotkey: string;
  autostart: boolean;
  hide_tray_icon: boolean;
  language: Settings["language"];
  skin: Settings["skin"];
  color_mode: Settings["color_mode"];
  font_id: string | null;
  clear_query_on_show: boolean;
  max_results: number;
}

function toDraft(settings: Settings): Draft {
  return {
    hotkey: settings.hotkey,
    autostart: settings.autostart,
    hide_tray_icon: settings.hide_tray_icon,
    language: settings.language,
    skin: settings.skin,
    color_mode: settings.color_mode,
    font_id: settings.font_id,
    clear_query_on_show: settings.clear_query_on_show,
    max_results: settings.max_results,
  };
}

const MODIFIER_CODES = new Set([
  "AltLeft",
  "AltRight",
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
]);

/** 把 KeyboardEvent.code 映射为 global-hotkey 可解析的按键名；不支持的按键返回 null。 */
function keyNameFromCode(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  const map: Record<string, string> = {
    Space: "Space",
    Enter: "Enter",
    NumpadEnter: "Enter",
    Tab: "Tab",
    Backspace: "Backspace",
    Delete: "Delete",
    Insert: "Insert",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Minus: "-",
    Equal: "=",
    Comma: ",",
    Period: ".",
    Slash: "/",
    Semicolon: ";",
    Quote: "'",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    Backquote: "`",
  };
  return map[code] ?? null;
}

export default function GeneralTab({ settings }: { settings: Settings }) {
  const [draft, setDraft] = useState<Draft>(() => toDraft(settings));
  const [fonts, setFonts] = useState<FontInfo[]>([]);
  const [recording, setRecording] = useState(false);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<{ kind: "ok" | "error"; text: string } | null>(null);
  const recorderRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    setDraft(toDraft(settings));
  }, [settings]);

  const refreshFonts = useCallback(async () => {
    try {
      setFonts(await invoke<FontInfo[]>("list_fonts"));
    } catch (error) {
      console.error("[settings] 读取字体列表失败", error);
    }
  }, []);

  useEffect(() => {
    void refreshFonts();
  }, [refreshFonts]);

  useEffect(() => {
    if (recording) recorderRef.current?.focus();
  }, [recording]);

  const onRecorderKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    event.preventDefault();
    event.stopPropagation();
    if (event.code === "Escape" && !event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey) {
      setRecording(false);
      return;
    }
    if (MODIFIER_CODES.has(event.code)) return; // 仅按下修饰键时继续等待
    const key = keyNameFromCode(event.code);
    if (!key) return;
    const mods: string[] = [];
    if (event.ctrlKey) mods.push("Ctrl");
    if (event.altKey) mods.push("Alt");
    if (event.shiftKey) mods.push("Shift");
    if (event.metaKey) mods.push("Super");
    if (mods.length === 0) {
      setMessage({ kind: "error", text: t("hotkeyNeedModifier") });
      setRecording(false);
      return;
    }
    const accelerator = [...mods, key].join("+");
    setDraft((d) => ({ ...d, hotkey: accelerator }));
    setRecording(false);
    setMessage(null);
  };

  const save = async () => {
    setSaving(true);
    setMessage(null);
    const payload: Settings = {
      ...settings,
      hotkey: draft.hotkey,
      autostart: draft.autostart,
      hide_tray_icon: draft.hide_tray_icon,
      language: draft.language,
      skin: draft.skin,
      color_mode: draft.color_mode,
      font_id: draft.font_id,
      clear_query_on_show: draft.clear_query_on_show,
      max_results: Number.isFinite(Number(draft.max_results)) ? Number(draft.max_results) : 50,
    };
    try {
      await invoke<Settings>("update_settings", { settings: payload });
      setMessage({ kind: "ok", text: t("saved") });
    } catch (error) {
      const code = errorCode(error);
      let text = translateError(error);
      if (code === "ERR_HOTKEY_REGISTER") text = t("hotkeyConflict");
      else if (code === "ERR_HOTKEY_INVALID") text = t("hotkeyInvalid");
      setMessage({ kind: "error", text });
    } finally {
      setSaving(false);
    }
  };

  /** 外观相关选项点击后立即应用并持久化（实时预览皮肤与深浅色）。 */
  const applyAppearance = async (patch: Partial<Pick<Settings, "skin" | "color_mode">>) => {
    setMessage(null);
    try {
      await invoke<Settings>("update_settings", { settings: { ...settings, ...patch } });
    } catch (error) {
      setMessage({ kind: "error", text: translateError(error) });
    }
  };

  const importFont = async () => {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: t("fontImportTitle"),
        filters: [{ name: t("fontFilterName"), extensions: ["ttf", "otf", "ttc"] }],
      });
      if (!selected || typeof selected !== "string") return;
      const info = await invoke<FontInfo>("import_font", { path: selected });
      await refreshFonts();
      setDraft((d) => ({ ...d, font_id: info.id }));
      setMessage({ kind: "ok", text: t("fontImportSuccess", { name: info.display_name }) });
    } catch (error) {
      setMessage({ kind: "error", text: translateError(error) });
    }
  };

  const exportPreset = async () => {
    try {
      const target = await saveFile({
        title: t("presetExportTitle"),
        defaultPath: "riffle-preset.json",
        filters: [{ name: t("presetFilter"), extensions: ["json"] }],
      });
      if (!target) return;
      await invoke("export_settings_preset", { path: target });
      setMessage({ kind: "ok", text: t("presetExported") });
    } catch (error) {
      setMessage({ kind: "error", text: translateError(error) });
    }
  };

  const importPreset = async () => {
    try {
      const selected = await open({
        multiple: false,
        directory: false,
        title: t("presetImportTitle"),
        filters: [{ name: t("presetFilter"), extensions: ["json"] }],
      });
      if (!selected || typeof selected !== "string") return;
      await invoke<Settings>("import_settings_preset", { path: selected });
      setMessage({ kind: "ok", text: t("presetImported") });
    } catch (error) {
      setMessage({ kind: "error", text: translateError(error) });
    }
  };

  const deleteFont = async () => {
    if (!draft.font_id) return;
    const target = fonts.find((f) => f.id === draft.font_id);
    const name = target?.display_name ?? draft.font_id;
    if (!window.confirm(t("fontDeleteConfirm", { name }))) return;
    try {
      await invoke("remove_font", { id: draft.font_id });
      await refreshFonts();
      setDraft((d) => ({ ...d, font_id: d.font_id === draft.font_id ? null : d.font_id }));
      setMessage({ kind: "ok", text: t("fontDeleted") });
    } catch (error) {
      setMessage({ kind: "error", text: translateError(error) });
    }
  };

  const skinOptions: { value: Settings["skin"]; label: string }[] = [
    { value: "win11", label: t("skinWin11") },
    { value: "win10", label: t("skinWin10") },
    { value: "macos", label: t("skinMacos") },
  ];

  const languageOptions: SelectOption<Settings["language"]>[] = [
    { value: "system", label: t("languageSystem"), icon: "monitor" },
    { value: "zh-CN", label: t("languageZh"), icon: "globe" },
    { value: "en-US", label: t("languageEn"), icon: "globe" },
  ];

  const fontOptions: SelectOption<string>[] = [
    { value: "", label: t("fontDefault"), icon: "font" },
    ...fonts.map((font) => ({ value: font.id, label: font.display_name, icon: "font" as const })),
  ];

  return (
    <section className="tab">
      <header className="tab__header">
        <h2 className="tab__title">{t("generalTitle")}</h2>
        <p className="tab__subtitle">{t("generalSaveHint")}</p>
      </header>

      {message && (
        <div className={`notice notice--${message.kind}`}>
          <Icon name={message.kind === "ok" ? "check" : "alert"} size={15} />
          <span>{message.text}</span>
        </div>
      )}

      <div className="card">
        <div className="card__title">{t("sectionAppearance")}</div>
        <div className="setting-block">
          <span className="setting-row__tile">
            <Icon name="palette" size={18} />
          </span>
          <div className="setting-row__text">
            <div className="setting-row__title">{t("skinLabel")}</div>
            <div className="setting-row__desc">{t("skinNote")}</div>
          </div>
        </div>
        <div className="skin-picker" role="radiogroup" aria-label={t("skinLabel")}>
          {skinOptions.map((option) => {
            const active = draft.skin === option.value;
            return (
              <button
                key={option.value}
                type="button"
                role="radio"
                aria-checked={active}
                className={`skin-option${active ? " is-active" : ""}`}
                onClick={() => {
                  setDraft((d) => ({ ...d, skin: option.value }));
                  void applyAppearance({ skin: option.value });
                }}
              >
                <SkinPreview skin={option.value} />
                <span className="skin-option__name">{option.label}</span>
                {active && (
                  <span className="skin-option__check">
                    <Icon name="check" size={12} strokeWidth={2.6} />
                  </span>
                )}
              </button>
            );
          })}
        </div>
        <SettingRow icon="moon" title={t("colorModeLabel")}>
          <Segmented
            ariaLabel={t("colorModeLabel")}
            value={draft.color_mode}
            onChange={(value) => {
              setDraft((d) => ({ ...d, color_mode: value }));
              void applyAppearance({ color_mode: value });
            }}
            options={[
              { value: "system", label: t("colorSystem"), icon: "monitor" },
              { value: "light", label: t("colorLight"), icon: "sun" },
              { value: "dark", label: t("colorDark"), icon: "moon" },
            ]}
          />
        </SettingRow>
      </div>

      <div className="card">
        <div className="card__title">{t("sectionHotkeyInput")}</div>
        <SettingRow icon="keyboard" title={t("hotkeyLabel")} desc={t("hotkeyDesc")}>
          <div className="hotkey-control">
            <button
              ref={recorderRef}
              type="button"
              className={`hotkey-button${recording ? " is-recording" : ""}`}
              onClick={() => {
                setRecording(true);
                setMessage(null);
              }}
              onKeyDown={onRecorderKeyDown}
              onBlur={() => setRecording(false)}
            >
              <Icon name="keyboard" size={16} />
              <span className="hotkey-button__value">
                {recording ? t("recordingHint") : draft.hotkey}
              </span>
            </button>
            <button
              type="button"
              className="btn btn--small"
              onClick={() => setDraft((d) => ({ ...d, hotkey: "Alt+Space" }))}
            >
              <Icon name="refresh" size={14} />
              <span>{t("hotkeyReset")}</span>
            </button>
          </div>
        </SettingRow>
        <SettingRow icon="circle-x" title={t("clearQueryLabel")} desc={t("clearQueryDesc")}>
          <ToggleSwitch
            checked={draft.clear_query_on_show}
            label={t("clearQueryLabel")}
            onChange={(checked) => setDraft((d) => ({ ...d, clear_query_on_show: checked }))}
          />
        </SettingRow>
        <SettingRow icon="list" title={t("maxResultsLabel")}>
          <input
            className="input input--number"
            type="number"
            min={1}
            max={500}
            value={draft.max_results}
            onChange={(e) => setDraft((d) => ({ ...d, max_results: Number(e.target.value) }))}
          />
        </SettingRow>
      </div>

      <div className="card">
        <div className="card__title">{t("sectionSystem")}</div>
        <SettingRow icon="power" title={t("autostartLabel")} desc={t("autostartDesc")}>
          <ToggleSwitch
            checked={draft.autostart}
            label={t("autostartLabel")}
            onChange={(checked) => setDraft((d) => ({ ...d, autostart: checked }))}
          />
        </SettingRow>
        <SettingRow icon="eye-off" title={t("hideTrayLabel")} desc={t("hideTrayDesc")}>
          <ToggleSwitch
            checked={draft.hide_tray_icon}
            label={t("hideTrayLabel")}
            onChange={(checked) => setDraft((d) => ({ ...d, hide_tray_icon: checked }))}
          />
        </SettingRow>
        <SettingRow icon="globe" title={t("languageLabel")}>
          <Select
            ariaLabel={t("languageLabel")}
            value={draft.language}
            options={languageOptions}
            onChange={(value) => setDraft((d) => ({ ...d, language: value }))}
          />
        </SettingRow>
      </div>

      <div className="card">
        <div className="card__title">{t("sectionFont")}</div>
        <SettingRow icon="font" title={t("fontLabel")} desc={t("fontEmptyHint")}>
          <div className="font-control">
            <Select
              ariaLabel={t("fontLabel")}
              value={draft.font_id ?? ""}
              options={fontOptions}
              onChange={(value) => setDraft((d) => ({ ...d, font_id: value || null }))}
            />
            <button type="button" className="btn btn--small" onClick={() => void importFont()}>
              <Icon name="plus" size={14} />
              <span>{t("fontImport")}</span>
            </button>
            <button
              type="button"
              className="btn btn--small btn--icon btn--danger"
              title={t("fontDelete")}
              aria-label={t("fontDelete")}
              disabled={!draft.font_id}
              onClick={() => void deleteFont()}
            >
              <Icon name="trash" size={15} />
            </button>
          </div>
        </SettingRow>
      </div>

      <div className="card">
        <div className="card__title">{t("presetSection")}</div>
        <SettingRow icon="layers" title={t("presetSection")} desc={t("presetDesc")}>
          <div className="font-control">
            <button type="button" className="btn btn--small" onClick={() => void importPreset()}>
              <Icon name="file" size={14} />
              <span>{t("presetImport")}</span>
            </button>
            <button type="button" className="btn btn--small" onClick={() => void exportPreset()}>
              <Icon name="refresh" size={14} />
              <span>{t("presetExport")}</span>
            </button>
          </div>
        </SettingRow>
      </div>

      <div className="tab__footer">
        <button type="button" className="btn btn--primary" disabled={saving} onClick={() => void save()}>
          <Icon name="check" size={15} />
          <span>{saving ? t("saving") : t("generalSave")}</span>
        </button>
      </div>
    </section>
  );
}
