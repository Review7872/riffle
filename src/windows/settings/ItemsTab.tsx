import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  ItemDetail,
  ItemList,
  ItemView,
  SourceInfo,
} from "../../types";
import { t, type MessageKey } from "../../i18n";
import { errorCode, translateError } from "../../errors";
import { loadIcon, peekIcon } from "../../icons";
import { sourceLabel } from "./sourceLabels";
import { Icon, Select, ToggleSwitch, type SelectOption } from "../../components/ui";

const ROW_HEIGHT = 58;
const OVERSCAN = 6;
const KIND_ORDER = ["shortcut", "uwp", "executable", "file"] as const;

interface EditingState {
  id: string;
  zh: string;
  en: string;
  aliases: string;
  detail: ItemDetail | null;
  error: string;
  saving: boolean;
}

interface Notice {
  kind: "ok" | "error";
  text: string;
}

function ItemIcon({ id }: { id: string }) {
  const [src, setSrc] = useState<string | null>(peekIcon(id) ?? null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (peekIcon(id) !== undefined) {
      setSrc(peekIcon(id) ?? null);
      return;
    }
    let alive = true;
    loadIcon(id).then((url) => {
      if (alive) setSrc(url);
    });
    return () => {
      alive = false;
    };
  }, [id]);

  if (!src || failed) {
    return <span className="item-row__icon item-row__icon--placeholder" aria-hidden="true" />;
  }
  return (
    <img
      className="item-row__icon"
      src={src}
      alt=""
      draggable={false}
      onError={() => setFailed(true)}
    />
  );
}

function displayNames(item: ItemView): { primary: string; secondary: string } {
  const zh = item.names.zh?.trim() ?? "";
  const en = item.names.en?.trim() ?? "";
  const primary = zh || en || item.names.original;
  const parts: string[] = [];
  if (zh && en) {
    parts.push(zh === primary ? en : zh);
  } else if (!zh && !en) {
    parts.push(item.names.original);
  }
  if (item.names.aliases.length > 0) {
    parts.push(item.names.aliases.join(", "));
  }
  return { primary, secondary: parts.join(" · ") };
}

function itemMatchesText(item: ItemView, needle: string): boolean {
  const fields: (string | null | undefined)[] = [
    item.names.zh,
    item.names.en,
    item.names.original,
    ...item.names.aliases,
    item.location,
    item.target,
  ];
  return fields.some((field) => field && field.toLowerCase().includes(needle));
}

export default function ItemsTab() {
  const [items, setItems] = useState<ItemView[]>([]);
  const [totalAll, setTotalAll] = useState(0);
  const [filter, setFilter] = useState("");
  const [kindFilter, setKindFilter] = useState("all");
  const [sourceFilter, setSourceFilter] = useState("all");
  const [extFilter, setExtFilter] = useState("all");
  const [loading, setLoading] = useState(false);
  const [sources, setSources] = useState<SourceInfo[]>([]);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [editing, setEditing] = useState<EditingState | null>(null);
  const [busyBulk, setBusyBulk] = useState<"enable" | "disable" | null>(null);

  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(460);
  const listRef = useRef<HTMLDivElement>(null);

  const loadAll = useCallback(async () => {
    setLoading(true);
    try {
      const result = await invoke<ItemList>("list_items", {
        filter: null,
        offset: 0,
        limit: 100_000,
      });
      setItems(result.items);
      setTotalAll(result.total);
    } catch (error) {
      setNotice({ kind: "error", text: `${t("itemsLoadFailed")}: ${translateError(error)}` });
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  useEffect(() => {
    invoke<SourceInfo[]>("list_sources")
      .then(setSources)
      .catch(() => undefined);
  }, []);

  // 筛选条件变化时回到顶部
  useEffect(() => {
    setScrollTop(0);
    if (listRef.current) listRef.current.scrollTop = 0;
  }, [filter, kindFilter, sourceFilter, extFilter]);

  // 跟踪列表可视高度（虚拟滚动窗口）
  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    const update = () => setViewportHeight(el.clientHeight || 460);
    update();
    if (typeof ResizeObserver !== "undefined") {
      const observer = new ResizeObserver(update);
      observer.observe(el);
      return () => observer.disconnect();
    }
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);

  // 类型 / 扩展名分布（用于筛选下拉与计数）
  const kindCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const item of items) {
      map.set(item.kind, (map.get(item.kind) ?? 0) + 1);
    }
    return map;
  }, [items]);

  const extCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const item of items) {
      if (item.extension) {
        map.set(item.extension, (map.get(item.extension) ?? 0) + 1);
      }
    }
    return Array.from(map.entries()).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  }, [items]);

  const kindOptions: SelectOption<string>[] = useMemo(
    () => [
      { value: "all", label: t("filterAllKinds") },
      ...KIND_ORDER.map((kind) => ({
        value: kind,
        label: `${t(`type_${kind}` as MessageKey)} (${kindCounts.get(kind) ?? 0})`,
      })),
    ],
    [kindCounts],
  );

  // 来源分布：开始菜单（用户/系统）、桌面、UWP 与各手动来源
  const sourceCounts = useMemo(() => {
    const map = new Map<string, number>();
    for (const item of items) {
      map.set(item.source_id, (map.get(item.source_id) ?? 0) + 1);
    }
    return map;
  }, [items]);

  const sourceOptions: SelectOption<string>[] = useMemo(() => {
    const options: SelectOption<string>[] = [{ value: "all", label: t("filterAllSources") }];
    const seen = new Set<string>();
    for (const source of sources) {
      const count = sourceCounts.get(source.id) ?? 0;
      seen.add(source.id);
      options.push({
        value: source.id,
        label: `${sourceLabel(source.id, sources)} (${count})`,
      });
    }
    // 兜底：出现了 sources 列表里没有的 source_id（理论上不会发生）
    for (const [sourceId, count] of sourceCounts) {
      if (!seen.has(sourceId)) {
        options.push({ value: sourceId, label: `${sourceId} (${count})` });
      }
    }
    return options;
  }, [sources, sourceCounts]);

  const extOptions: SelectOption<string>[] = useMemo(
    () => [
      { value: "all", label: t("filterAllExtensions") },
      ...extCounts.map(([ext, count]) => ({
        value: ext,
        label: `${ext.toUpperCase()} (${count})`,
      })),
    ],
    [extCounts],
  );

  const filtered = useMemo(() => {
    const needle = filter.trim().toLowerCase();
    return items.filter((item) => {
      if (kindFilter !== "all" && item.kind !== kindFilter) return false;
      if (sourceFilter !== "all" && item.source_id !== sourceFilter) return false;
      if (extFilter !== "all" && item.extension !== extFilter) return false;
      if (needle && !itemMatchesText(item, needle)) return false;
      return true;
    });
  }, [items, filter, kindFilter, sourceFilter, extFilter]);

  const enabledCount = useMemo(() => filtered.filter((it) => it.enabled).length, [filtered]);
  const disabledCount = filtered.length - enabledCount;

  const toggleEnabled = async (item: ItemView, enabled: boolean) => {
    setNotice(null);
    try {
      await invoke<ItemDetail>("set_item_enabled", { id: item.id, enabled });
      setItems((prev) => prev.map((it) => (it.id === item.id ? { ...it, enabled } : it)));
    } catch (error) {
      setNotice({ kind: "error", text: `${t("toggleFailed")}: ${translateError(error)}` });
    }
  };

  /** 对当前筛选出的全部条目一键启用 / 禁用。 */
  const bulkSetEnabled = async (enabled: boolean) => {
    if (filtered.length === 0 || busyBulk) return;
    const ids = filtered.map((it) => it.id);
    const idSet = new Set(ids);
    setBusyBulk(enabled ? "enable" : "disable");
    setNotice(null);
    try {
      const changed = await invoke<number>("set_items_enabled", { ids, enabled });
      setItems((prev) => prev.map((it) => (idSet.has(it.id) ? { ...it, enabled } : it)));
      setNotice({
        kind: "ok",
        text: enabled ? t("bulkEnabled", { count: changed }) : t("bulkDisabled", { count: changed }),
      });
    } catch (error) {
      setNotice({ kind: "error", text: `${t("toggleFailed")}: ${translateError(error)}` });
    } finally {
      setBusyBulk(null);
    }
  };

  const openEditor = async (item: ItemView) => {
    const current: EditingState = {
      id: item.id,
      zh: item.names.zh ?? "",
      en: item.names.en ?? "",
      aliases: item.names.aliases.join(", "),
      detail: null,
      error: "",
      saving: false,
    };
    setEditing(current);
    try {
      const detail = await invoke<ItemDetail>("get_item_detail", { id: item.id });
      setEditing((prev) => (prev && prev.id === item.id ? { ...prev, detail } : prev));
    } catch {
      // 拼音只是辅助展示，读取失败不阻塞编辑
    }
  };

  const saveEditor = async () => {
    if (!editing || editing.saving) return;
    const zh = editing.zh.trim();
    const en = editing.en.trim();
    if (!zh && !en) {
      setEditing({ ...editing, error: t("nameRequired") });
      return;
    }
    const aliases = editing.aliases
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean);
    setEditing({ ...editing, saving: true, error: "" });
    try {
      await invoke<ItemDetail>("update_item_names", {
        id: editing.id,
        zh: editing.zh,
        en: editing.en,
        aliases,
      });
      setEditing(null);
      await loadAll();
      setNotice({ kind: "ok", text: t("editSaved") });
    } catch (error) {
      const message =
        errorCode(error) === "ERR_NAME_EMPTY" ? t("nameRequired") : translateError(error);
      setEditing((prev) => (prev ? { ...prev, saving: false, error: message } : prev));
    }
  };

  const start = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const end = Math.min(
    filtered.length,
    Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN,
  );
  const visible = filtered.slice(start, end);
  const isFiltered =
    filter.trim() !== "" || kindFilter !== "all" || sourceFilter !== "all" || extFilter !== "all";

  return (
    <section className="tab">
      <header className="tab__header">
        <h2 className="tab__title">{t("itemsTitle")}</h2>
        <p className="tab__subtitle">{t("itemsDesc")}</p>
      </header>

      {notice && (
        <div className={`notice notice--${notice.kind}`}>
          <Icon name={notice.kind === "ok" ? "check" : "alert"} size={15} />
          <span>{notice.text}</span>
        </div>
      )}

      <div className="items-toolbar">
        <div className="search-field">
          <Icon name="search" size={16} className="search-field__icon" />
          <input
            className="search-field__input"
            value={filter}
            placeholder={t("itemsSearchPlaceholder")}
            onChange={(e) => setFilter(e.target.value)}
            spellCheck={false}
          />
          {filter && (
            <button
              type="button"
              className="search-field__clear"
              aria-label={t("clear")}
              onClick={() => setFilter("")}
            >
              <Icon name="x" size={13} />
            </button>
          )}
        </div>
        <Select
          ariaLabel={t("colType")}
          value={kindFilter}
          options={kindOptions}
          onChange={(value) => setKindFilter(value)}
        />
        <Select
          ariaLabel={t("colSource")}
          value={sourceFilter}
          options={sourceOptions}
          onChange={(value) => setSourceFilter(value)}
        />
        <Select
          ariaLabel={t("colExt")}
          value={extFilter}
          options={extOptions}
          onChange={(value) => setExtFilter(value)}
        />
        <span className="items-toolbar__count">
          {loading
            ? t("loading")
            : isFiltered
              ? t("itemsFilteredTotal", { count: filtered.length, total: totalAll })
              : t("itemsTotal", { count: totalAll })}
        </span>
      </div>

      <div className="items-actions">
        <span className="items-actions__scope">{t("bulkScope")}</span>
        <div className="items-actions__buttons">
          <button
            type="button"
            className="btn btn--small"
            disabled={disabledCount === 0 || busyBulk !== null}
            onClick={() => void bulkSetEnabled(true)}
          >
            <Icon name="check" size={14} />
            <span>{t("enableFiltered")}</span>
          </button>
          <button
            type="button"
            className="btn btn--small btn--danger"
            disabled={enabledCount === 0 || busyBulk !== null}
            onClick={() => void bulkSetEnabled(false)}
          >
            <Icon name="circle-x" size={14} />
            <span>{t("disableFiltered")}</span>
          </button>
        </div>
      </div>

      <div className="items-head">
        <span className="items-head__enabled">{t("colEnabled")}</span>
        <span className="items-head__name">{t("colName")}</span>
        <span className="items-head__location">{t("colLocation")}</span>
        <span className="items-head__source">{t("colSource")}</span>
        <span className="items-head__type">{t("colType")}</span>
        <span className="items-head__action" />
      </div>

      <div
        className="items-list"
        ref={listRef}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      >
        {filtered.length === 0 && !loading && (
          <div className="empty empty--rich">
            <span className="empty__tile">
              <Icon name="search" size={22} />
            </span>
            <span>{t("itemsEmpty")}</span>
          </div>
        )}
        <div className="items-list__spacer" style={{ height: filtered.length * ROW_HEIGHT }}>
          {visible.map((item, offset) => {
            const index = start + offset;
            const { primary, secondary } = displayNames(item);
            const typeKey = `type_${item.kind}` as MessageKey;
            return (
              <div
                className="item-row"
                key={item.id}
                style={{ transform: `translateY(${index * ROW_HEIGHT}px)`, height: ROW_HEIGHT }}
              >
                <span className="item-row__enabled">
                  <ToggleSwitch
                    small
                    checked={item.enabled}
                    label={`${t("colEnabled")}: ${primary}`}
                    onChange={(checked) => void toggleEnabled(item, checked)}
                  />
                </span>
                <ItemIcon id={item.id} />
                <div className="item-row__name">
                  <div className="item-row__primary" title={primary}>
                    {primary}
                  </div>
                  {secondary && (
                    <div className="item-row__secondary" title={secondary}>
                      {secondary}
                    </div>
                  )}
                </div>
                <div className="item-row__location" title={item.location}>
                  {item.location}
                </div>
                <div className="item-row__source" title={sourceLabel(item.source_id, sources)}>
                  {sourceLabel(item.source_id, sources)}
                </div>
                <div className="item-row__type">{t(typeKey)}</div>
                <div className="item-row__action">
                  <button
                    type="button"
                    className="btn btn--small"
                    onClick={() => void openEditor(item)}
                  >
                    <Icon name="edit" size={14} />
                    <span>{t("edit")}</span>
                  </button>
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {editing && (
        <div className="modal-backdrop" role="dialog" aria-modal="true">
          <div className="modal modal--wide">
            <div className="modal__header">
              <span className="modal__tile">
                <Icon name="edit" size={19} />
              </span>
              <div className="modal__header-text">
                <h3>{t("editTitle")}</h3>
                <div className="modal__sub" title={editing.detail?.location}>
                  {editing.detail?.location ?? ""}
                </div>
              </div>
            </div>

            <div className="form-field">
              <label className="form-field__label">{t("zhName")}</label>
              <input
                className="input"
                value={editing.zh}
                autoFocus
                onChange={(e) => setEditing({ ...editing, zh: e.target.value, error: "" })}
              />
            </div>
            <div className="form-field">
              <label className="form-field__label">{t("enName")}</label>
              <input
                className="input"
                value={editing.en}
                onChange={(e) => setEditing({ ...editing, en: e.target.value, error: "" })}
              />
            </div>
            <div className="form-field">
              <label className="form-field__label">{t("aliases")}</label>
              <input
                className="input"
                value={editing.aliases}
                placeholder="wx, weixin"
                onChange={(e) => setEditing({ ...editing, aliases: e.target.value, error: "" })}
              />
            </div>

            <div className="edit-pinyin">
              <div className="pinyin-chip">
                <span className="pinyin-chip__label">{t("pinyinLabel")}</span>
                <code>{editing.detail?.pinyin_full ?? "—"}</code>
              </div>
              <div className="pinyin-chip">
                <span className="pinyin-chip__label">{t("initialsLabel")}</span>
                <code>{editing.detail?.pinyin_initials ?? "—"}</code>
              </div>
            </div>

            {editing.error && (
              <div className="modal__error">
                <Icon name="alert" size={15} />
                <span>{editing.error}</span>
              </div>
            )}
            <div className="modal__actions">
              <button type="button" className="btn" onClick={() => setEditing(null)}>
                {t("cancel")}
              </button>
              <button
                type="button"
                className="btn btn--primary"
                disabled={editing.saving}
                onClick={() => void saveEditor()}
              >
                <Icon name="check" size={15} />
                <span>{editing.saving ? t("saving") : t("save")}</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
