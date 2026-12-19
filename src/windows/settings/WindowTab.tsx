import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { MonitorInfo, Settings, WindowSettings } from "../../types";
import { t } from "../../i18n";
import { translateError } from "../../errors";
import { resolveDark } from "../../theme";
import {
  DEFAULT_WINDOW_SETTINGS,
  mergeWindowSettings,
  skinDefaultOpacity,
} from "../../windowPrefs";
import {
  Icon,
  Segmented,
  Select,
  SettingRow,
  ToggleSwitch,
  type SegmentedOption,
  type SelectOption,
} from "../../components/ui";

function Slider({
  value,
  min,
  max,
  step = 1,
  suffix = "",
  ariaLabel,
  onChange,
}: {
  value: number;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  ariaLabel?: string;
  onChange: (value: number) => void;
}) {
  return (
    <div className="slider-control">
      <input
        type="range"
        className="slider"
        min={min}
        max={max}
        step={step}
        value={value}
        aria-label={ariaLabel}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <span className="slider-value">
        {value}
        {suffix}
      </span>
    </div>
  );
}

export default function WindowTab({ settings }: { settings: Settings }) {
  const [draft, setDraft] = useState<WindowSettings>(() => mergeWindowSettings(settings.window));
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [notice, setNotice] = useState<{ kind: "ok" | "error"; text: string } | null>(null);

  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const timerRef = useRef<number | null>(null);
  const pendingRef = useRef<WindowSettings | null>(null);

  useEffect(() => {
    setDraft(mergeWindowSettings(settings.window));
  }, [settings.window]);

  useEffect(() => {
    invoke<MonitorInfo[]>("list_monitors")
      .then(setMonitors)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    return () => {
      if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    };
  }, []);

  const saveNow = useCallback(async (next: WindowSettings) => {
    try {
      await invoke<Settings>("update_settings", {
        settings: { ...settingsRef.current, window: next },
      });
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    }
  }, []);

  /** 更新草稿并即时应用：滑块做 140ms 防抖，其余控件立即保存。 */
  const update = (patch: Partial<WindowSettings>, immediate = false) => {
    const next = { ...draft, ...patch };
    setDraft(next);
    setNotice(null);
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (immediate) {
      pendingRef.current = null;
      void saveNow(next);
    } else {
      pendingRef.current = next;
      timerRef.current = window.setTimeout(() => {
        timerRef.current = null;
        const pending = pendingRef.current;
        pendingRef.current = null;
        if (pending) void saveNow(pending);
      }, 140);
    }
  };

  /** 手动修改对齐 / 偏移 / 显示器时清除拖动保存的位置，使滑块设置立即生效。 */
  const updatePosition = (patch: Partial<WindowSettings>, immediate = false) => {
    update({ ...patch, saved_positions: {} }, immediate);
  };

  const resetDefaults = () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    pendingRef.current = null;
    const next = { ...DEFAULT_WINDOW_SETTINGS };
    setDraft(next);
    void saveNow(next);
  };

  const preview = async () => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    const next = pendingRef.current ?? draft;
    pendingRef.current = null;
    await saveNow(next);
    try {
      await invoke("show_launcher");
    } catch (error) {
      setNotice({ kind: "error", text: translateError(error) });
    }
  };

  const dark = resolveDark(settings.color_mode);
  const effectiveOpacity = draft.opacity ?? skinDefaultOpacity(settings.skin, dark);
  const savedPositionCount = Object.keys(draft.saved_positions ?? {}).length;

  const heightModeOptions: SegmentedOption<WindowSettings["height_mode"]>[] = [
    { value: "auto", label: t("wHeightAuto"), icon: "list" },
    { value: "fixed", label: t("wHeightFixed"), icon: "monitor" },
  ];
  const densityOptions: SegmentedOption<WindowSettings["row_density"]>[] = [
    { value: "compact", label: t("wDensityCompact") },
    { value: "standard", label: t("wDensityStandard") },
    { value: "cozy", label: t("wDensityCozy") },
  ];
  const alignOptions: SegmentedOption<WindowSettings["align_x"]>[] = [
    { value: "center", label: t("alignCenter") },
    { value: "left", label: t("alignLeft") },
    { value: "right", label: t("alignRight") },
  ];
  const animationOptions: SegmentedOption<WindowSettings["animation"]>[] = [
    { value: "off", label: t("animOff") },
    { value: "fast", label: t("animFast") },
    { value: "normal", label: t("animNormal") },
  ];

  const monitorOptions: SelectOption<string>[] = [
    { value: "cursor", label: t("monitorCursor"), icon: "monitor" },
    { value: "primary", label: t("monitorPrimary"), icon: "monitor" },
    ...monitors.map((m) => ({
      value: m.id,
      label: `${m.id.replace("\\\\.\\", "")} · ${m.width}×${m.height}${m.primary ? " ★" : ""}`,
      icon: "monitor" as const,
    })),
  ];
  if (
    draft.monitor !== "cursor" &&
    draft.monitor !== "primary" &&
    !monitors.some((m) => m.id === draft.monitor)
  ) {
    monitorOptions.push({ value: draft.monitor, label: draft.monitor, icon: "monitor" });
  }

  return (
    <section className="tab">
      <header className="tab__header">
        <h2 className="tab__title">{t("windowTitle")}</h2>
        <p className="tab__subtitle">{t("windowDesc")}</p>
      </header>

      {notice && (
        <div className={`notice notice--${notice.kind}`}>
          <Icon name={notice.kind === "ok" ? "check" : "alert"} size={15} />
          <span>{notice.text}</span>
        </div>
      )}

      <div className="card">
        <div className="card__title">{t("windowSizeSection")}</div>
        <SettingRow icon="monitor" title={t("wWidth")}>
          <Slider
            ariaLabel={t("wWidth")}
            value={draft.width}
            min={480}
            max={1200}
            step={10}
            suffix=" px"
            onChange={(value) => update({ width: value })}
          />
        </SettingRow>
        <SettingRow icon="list" title={t("wHeightMode")}>
          <Segmented
            ariaLabel={t("wHeightMode")}
            value={draft.height_mode}
            options={heightModeOptions}
            onChange={(value) => update({ height_mode: value }, true)}
          />
        </SettingRow>
        {draft.height_mode === "auto" ? (
          <SettingRow icon="list" title={t("wMaxRows")}>
            <Slider
              ariaLabel={t("wMaxRows")}
              value={draft.max_rows}
              min={3}
              max={12}
              onChange={(value) => update({ max_rows: value })}
            />
          </SettingRow>
        ) : (
          <SettingRow icon="list" title={t("wFixedHeight")}>
            <Slider
              ariaLabel={t("wFixedHeight")}
              value={draft.fixed_height}
              min={320}
              max={900}
              step={10}
              suffix=" px"
              onChange={(value) => update({ fixed_height: value })}
            />
          </SettingRow>
        )}
        <SettingRow icon="font" title={t("wFontScale")}>
          <Slider
            ariaLabel={t("wFontScale")}
            value={draft.font_scale}
            min={90}
            max={130}
            step={5}
            suffix="%"
            onChange={(value) => update({ font_scale: value })}
          />
        </SettingRow>
        <SettingRow icon="sliders" title={t("wRowDensity")}>
          <Segmented
            ariaLabel={t("wRowDensity")}
            value={draft.row_density}
            options={densityOptions}
            onChange={(value) => update({ row_density: value }, true)}
          />
        </SettingRow>
        <SettingRow icon="grid" title={t("wIconSize")}>
          <Slider
            ariaLabel={t("wIconSize")}
            value={draft.icon_size}
            min={24}
            max={48}
            suffix=" px"
            onChange={(value) => update({ icon_size: value })}
          />
        </SettingRow>
      </div>

      <div className="card">
        <div className="card__title">{t("windowPositionSection")}</div>
        <SettingRow icon="monitor" title={t("wMonitor")} desc={t("wMonitorDesc")}>
          <Select
            ariaLabel={t("wMonitor")}
            value={draft.monitor}
            options={monitorOptions}
            onChange={(value) => updatePosition({ monitor: value }, true)}
          />
        </SettingRow>
        <SettingRow icon="move" title={t("wAlignX")}>
          <Segmented
            ariaLabel={t("wAlignX")}
            value={draft.align_x}
            options={alignOptions}
            onChange={(value) => updatePosition({ align_x: value }, true)}
          />
        </SettingRow>
        <SettingRow icon="move" title={t("wOffsetX")}>
          <Slider
            ariaLabel={t("wOffsetX")}
            value={draft.offset_x}
            min={-300}
            max={300}
            step={5}
            suffix=" px"
            onChange={(value) => updatePosition({ offset_x: value })}
          />
        </SettingRow>
        <SettingRow icon="move" title={t("wYPercent")} desc={t("wYPercentDesc")}>
          <Slider
            ariaLabel={t("wYPercent")}
            value={draft.y_percent}
            min={0}
            max={100}
            suffix="%"
            onChange={(value) => updatePosition({ y_percent: value })}
          />
        </SettingRow>
        <SettingRow icon="move" title={t("wOffsetY")}>
          <Slider
            ariaLabel={t("wOffsetY")}
            value={draft.offset_y}
            min={-300}
            max={300}
            step={5}
            suffix=" px"
            onChange={(value) => updatePosition({ offset_y: value })}
          />
        </SettingRow>
        <SettingRow icon="move" title={t("wRememberPosition")} desc={t("wRememberPositionDesc")}>
          <ToggleSwitch
            checked={draft.remember_position}
            label={t("wRememberPosition")}
            onChange={(checked) => update({ remember_position: checked }, true)}
          />
        </SettingRow>
        {savedPositionCount > 0 && (
          <div className="window-saved-row">
            <span>{t("wSavedPositions", { count: savedPositionCount })}</span>
            <button
              type="button"
              className="btn btn--small"
              onClick={() => update({ saved_positions: {} }, true)}
            >
              <Icon name="trash" size={14} />
              <span>{t("wClearSavedPositions")}</span>
            </button>
          </div>
        )}
        <p className="hint window-note">{t("wPositionNote")}</p>
      </div>

      <div className="card">
        <div className="card__title">{t("windowBackdropSection")}</div>
        <SettingRow icon="droplet" title={t("wOpacity")} desc={t("wOpacityDesc")}>
          <div className="opacity-control">
            <Slider
              ariaLabel={t("wOpacity")}
              value={effectiveOpacity}
              min={40}
              max={100}
              suffix="%"
              onChange={(value) => update({ opacity: value })}
            />
            {draft.opacity !== null && (
              <button
                type="button"
                className="btn btn--small"
                onClick={() => update({ opacity: null }, true)}
              >
                {t("wOpacityAuto")}
              </button>
            )}
          </div>
        </SettingRow>
        <SettingRow icon="sparkles" title={t("wBlur")} desc={t("wBlurDesc")}>
          <ToggleSwitch
            checked={draft.blur}
            label={t("wBlur")}
            onChange={(checked) => update({ blur: checked }, true)}
          />
        </SettingRow>
        <SettingRow icon="sun" title={t("wSolidOnFocus")} desc={t("wSolidOnFocusDesc")}>
          <ToggleSwitch
            checked={draft.solid_on_focus}
            label={t("wSolidOnFocus")}
            onChange={(checked) => update({ solid_on_focus: checked }, true)}
          />
        </SettingRow>
        <SettingRow icon="zap" title={t("wAnimation")}>
          <Segmented
            ariaLabel={t("wAnimation")}
            value={draft.animation}
            options={animationOptions}
            onChange={(value) => update({ animation: value }, true)}
          />
        </SettingRow>
        <SettingRow icon="keyboard" title={t("wShowHints")} desc={t("wShowHintsDesc")}>
          <ToggleSwitch
            checked={draft.show_hints}
            label={t("wShowHints")}
            onChange={(checked) => update({ show_hints: checked }, true)}
          />
        </SettingRow>
        <SettingRow icon="list" title={t("wShowSubtitle")} desc={t("wShowSubtitleDesc")}>
          <ToggleSwitch
            checked={draft.show_subtitle}
            label={t("wShowSubtitle")}
            onChange={(checked) => update({ show_subtitle: checked }, true)}
          />
        </SettingRow>
      </div>

      <div className="tab__footer window-footer">
        <span className="window-footer__hint">{t("windowPreviewHint")}</span>
        <div className="window-footer__actions">
          <button type="button" className="btn" onClick={resetDefaults}>
            <Icon name="refresh" size={15} />
            <span>{t("windowReset")}</span>
          </button>
          <button type="button" className="btn btn--primary" onClick={() => void preview()}>
            <Icon name="search" size={15} />
            <span>{t("windowPreview")}</span>
          </button>
        </div>
      </div>
    </section>
  );
}
