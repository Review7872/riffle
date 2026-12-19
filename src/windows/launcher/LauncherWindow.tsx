import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  nameText,
  secondaryText,
  type Item,
  type MatchRange,
  type SearchHit,
  type SearchResponse,
  type Settings,
} from "../../types";
import { t, type MessageKey } from "../../i18n";
import { translateError } from "../../errors";
import { loadIcon, peekIcon } from "../../icons";
import { Icon } from "../../components/ui";
import { resolveDark } from "../../theme";
import { computeAutoHeight, computeLauncherMetrics } from "../../windowPrefs";
import "./launcher.css";

/** 副标题兜底：应用类显示类型标签，文件显示末尾两级路径。 */
function fallbackSubtitle(item: Item): string {
  if (item.kind !== "file") {
    return t(`type_${item.kind}` as MessageKey);
  }
  const parts = (item.location || item.target).split(/[\\/]+/).filter(Boolean);
  if (parts.length <= 2) return item.location || item.target;
  return `…\\${parts.slice(-2).join("\\")}`;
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
    return <span className="row-icon row-icon--placeholder" aria-hidden="true" />;
  }
  return (
    <img
      className="row-icon"
      src={src}
      alt=""
      draggable={false}
      onError={() => setFailed(true)}
    />
  );
}

/** 按命中区间高亮文本；区间单位是 Unicode 码点（与 Rust 侧 char 下标一致）。 */
function Highlighted({ text, ranges }: { text: string; ranges: MatchRange[] }) {
  if (ranges.length === 0) {
    return <>{text}</>;
  }
  const chars = Array.from(text);
  const sorted = [...ranges].sort((a, b) => a.start - b.start);
  const parts: ReactNode[] = [];
  let cursor = 0;
  for (const range of sorted) {
    const start = Math.max(cursor, Math.min(range.start, chars.length));
    const end = Math.max(start, Math.min(range.end, chars.length));
    if (start > cursor) {
      parts.push(<span key={`t${cursor}`}>{chars.slice(cursor, start).join("")}</span>);
    }
    if (end > start) {
      parts.push(
        <mark key={`m${start}`} className="hl">
          {chars.slice(start, end).join("")}
        </mark>,
      );
    }
    cursor = end;
  }
  if (cursor < chars.length) {
    parts.push(<span key={`t${cursor}`}>{chars.slice(cursor).join("")}</span>);
  }
  return <>{parts}</>;
}

export default function LauncherWindow({ settings }: { settings: Settings | null }) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchHit[]>([]);
  const [selected, setSelected] = useState(0);
  const [toast, setToast] = useState<string | null>(null);
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number } | null>(null);

  const skin = settings?.skin ?? "win11";
  const dark = resolveDark(settings?.color_mode ?? "system");
  const metrics = useMemo(
    () => computeLauncherMetrics(settings?.window, skin, dark),
    [settings?.window, skin, dark],
  );
  const ws = metrics.ws;

  const rootRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const seqRef = useRef(0);
  const composingRef = useRef(false);
  const busyRef = useRef(false);
  const toastTimerRef = useRef<number | null>(null);
  const queryRef = useRef("");
  const animationRef = useRef(ws.animation);
  animationRef.current = ws.animation;
  const lastSizeRef = useRef<{ w: number; h: number } | null>(null);

  // 按「窗口」设置调整浮窗尺寸：固定高度，或随结果数量自适应（最多 max_rows 行）
  useEffect(() => {
    const width = ws.width;
    const height = ws.height_mode === "fixed" ? ws.fixed_height : computeAutoHeight(metrics, results.length);
    const last = lastSizeRef.current;
    if (last && last.w === width && last.h === height) return;
    lastSizeRef.current = { w: width, h: height };
    void invoke("resize_launcher", { width, height }).catch(() => undefined);
  }, [metrics, ws, results.length]);

  const showToast = useCallback((message: string) => {
    setToast(message);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2600);
  }, []);

  const runSearch = useCallback(async (text: string) => {
    const seq = ++seqRef.current;
    try {
      const response = await invoke<SearchResponse>("search", { query: text, seq });
      if (seq !== seqRef.current) return; // 丢弃过期响应
      setResults(response.results);
      setSelected((prev) => (prev < response.results.length ? prev : 0));
    } catch (error) {
      console.error("[launcher] 搜索失败", error);
    }
  }, []);

  const resetForShow = useCallback(() => {
    queryRef.current = "";
    setQuery("");
    setSelected(0);
    setToast(null);
    setContextMenu(null);
    void runSearch("");
    requestAnimationFrame(() => {
      // 每次唤起重新播放淡入/轻微缩放动效（可在「窗口」设置中关闭 / 调整速度）
      const el = rootRef.current;
      if (el) {
        el.classList.remove("is-entering");
        if (animationRef.current !== "off") {
          void el.offsetWidth;
          el.classList.add("is-entering");
        }
      }
      inputRef.current?.focus();
      inputRef.current?.select();
    });
  }, [runSearch]);

  // 初次挂载：拉取空查询列表（常用应用）并监听后端唤起事件
  useEffect(() => {
    void runSearch("");
    inputRef.current?.focus();

    let disposed = false;
    let unlistenShown: (() => void) | undefined;
    let unlistenItems: (() => void) | undefined;
    listen("launcher://shown", () => resetForShow()).then((fn) => {
      if (disposed) fn();
      else unlistenShown = fn;
    });
    listen("items://updated", () => {
      void runSearch(queryRef.current);
    }).then((fn) => {
      if (disposed) fn();
      else unlistenItems = fn;
    });

    return () => {
      disposed = true;
      unlistenShown?.();
      unlistenItems?.();
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, [resetForShow, runSearch]);

  // 选中项始终滚动到可视区域
  useEffect(() => {
    const el = listRef.current?.querySelector<HTMLElement>(`[data-index="${selected}"]`);
    el?.scrollIntoView({ block: "nearest" });
  }, [selected, results]);

  const updateQuery = useCallback(
    (value: string) => {
      queryRef.current = value;
      setQuery(value);
      setSelected(0);
      if (!composingRef.current) {
        void runSearch(value);
      }
    },
    [runSearch],
  );

  const launch = useCallback(
    async (hit: SearchHit) => {
      if (busyRef.current) return;
      busyRef.current = true;
      try {
        await invoke("launch_item", { id: hit.item.id });
        await invoke("hide_launcher");
      } catch (error) {
        showToast(`${t("launchFailed")}: ${translateError(error)}`);
      } finally {
        busyRef.current = false;
      }
    },
    [showToast],
  );

  const openFolder = useCallback(
    async (hit: SearchHit) => {
      if (busyRef.current) return;
      busyRef.current = true;
      try {
        await invoke("open_containing_folder", { id: hit.item.id });
        await invoke("hide_launcher");
      } catch (error) {
        showToast(`${t("openFolderFailed")}: ${translateError(error)}`);
      } finally {
        busyRef.current = false;
      }
    },
    [showToast],
  );

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    // 输入法组字期间（拼音候选未上屏）不响应导航与启动键
    if (composingRef.current || event.nativeEvent.isComposing || event.keyCode === 229) {
      return;
    }
    // 右键菜单打开时，Esc 先关闭菜单而不是隐藏浮窗
    if (contextMenu && event.key === "Escape") {
      event.preventDefault();
      setContextMenu(null);
      return;
    }
    // Alt+1~5：直接启动前五个结果（与 Flow Launcher 一致）
    // 优先用 KeyboardEvent.code（不受键盘布局/Alt 组合字符影响），
    // 对没有 code 的合成/注入按键回退到 event.key。
    if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey) {
      const byCode = /^(?:Digit|Numpad)([1-5])$/.exec(event.code);
      const digitIndex = byCode
        ? Number(byCode[1])
        : /^[1-5]$/.test(event.key)
          ? Number(event.key)
          : 0;
      if (digitIndex > 0) {
        const hit = results[digitIndex - 1];
        if (hit) {
          event.preventDefault();
          void launch(hit);
        }
        return;
      }
    }
    // Ctrl+I：打开设置窗口（与托盘菜单"设置"等效）
    if (event.ctrlKey && !event.altKey && !event.shiftKey && event.key.toLowerCase() === "i") {
      event.preventDefault();
      void invoke("open_settings").catch((error) => showToast(translateError(error)));
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (results.length > 0) setSelected((i) => (i + 1) % results.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (results.length > 0) setSelected((i) => (i - 1 + results.length) % results.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const hit = results[selected];
      if (!hit) return;
      if (event.ctrlKey) {
        void openFolder(hit);
      } else {
        void launch(hit);
      }
    } else if (event.key === "Escape") {
      event.preventDefault();
      void invoke("hide_launcher");
    }
  };

  const clearQuery = () => {
    updateQuery("");
    inputRef.current?.focus();
  };

  const typingSolid = ws.solid_on_focus && query.length > 0;
  const launcherStyle: Record<string, string> = {
    "--riffle-header-height": `${metrics.headerHeight}px`,
    "--riffle-input-size": `${metrics.inputSize}px`,
    "--riffle-search-icon-size": `${metrics.searchIconSize}px`,
    "--riffle-row-height": `${metrics.rowHeight}px`,
    "--riffle-row-icon-size": `${metrics.iconSize}px`,
    "--riffle-row-title-size": `${metrics.titleSize}px`,
    "--riffle-row-sub-size": `${metrics.subSize}px`,
    "--riffle-anim-duration": `${metrics.animMs}ms`,
  };
  if (ws.opacity !== null) {
    launcherStyle["--riffle-window-alpha"] = (metrics.opacityPercent / 100).toFixed(3);
  }

  return (
    <div
      className={`launcher${typingSolid ? " is-typing" : ""}`}
      ref={rootRef}
      style={launcherStyle as CSSProperties}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        const menuWidth = 200;
        const menuHeight = 132;
        const x = Math.max(6, Math.min(event.clientX, window.innerWidth - menuWidth - 6));
        const y = Math.max(6, Math.min(event.clientY, window.innerHeight - menuHeight - 6));
        setContextMenu({ x, y });
      }}
      onMouseDown={(event) => {
        if (contextMenu && !(event.target as HTMLElement).closest(".ctx-menu")) {
          setContextMenu(null);
        }
      }}
    >
      <div className="launcher__search">
        <button
          type="button"
          className="launcher__grip"
          title={t("dragHandleTitle")}
          aria-label={t("dragHandleTitle")}
          tabIndex={-1}
          onMouseDown={(event) => {
            event.preventDefault();
            void invoke("start_launcher_drag").catch((error) =>
              showToast(translateError(error)),
            );
          }}
        >
          <svg viewBox="0 0 10 16" width="10" height="16" aria-hidden="true">
            <circle cx="2.5" cy="3" r="1.3" fill="currentColor" />
            <circle cx="7.5" cy="3" r="1.3" fill="currentColor" />
            <circle cx="2.5" cy="8" r="1.3" fill="currentColor" />
            <circle cx="7.5" cy="8" r="1.3" fill="currentColor" />
            <circle cx="2.5" cy="13" r="1.3" fill="currentColor" />
            <circle cx="7.5" cy="13" r="1.3" fill="currentColor" />
          </svg>
        </button>
        <svg className="launcher__search-icon" viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="11" cy="11" r="6.5" fill="none" stroke="currentColor" strokeWidth="2" />
          <line x1="16" y1="16" x2="21" y2="21" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
        </svg>
        <input
          ref={inputRef}
          className="launcher__input"
          value={query}
          onChange={(event) => updateQuery(event.target.value)}
          onCompositionStart={() => {
            composingRef.current = true;
          }}
          onCompositionEnd={(event) => {
            composingRef.current = false;
            updateQuery(event.currentTarget.value);
          }}
          onKeyDown={onKeyDown}
          placeholder={t("searchPlaceholder")}
          spellCheck={false}
          autoComplete="off"
          autoCorrect="off"
          autoCapitalize="off"
          aria-label={t("searchPlaceholder")}
        />
        {query && (
          <button
            type="button"
            className="launcher__clear"
            aria-label={t("clear")}
            tabIndex={-1}
            onMouseDown={(event) => {
              event.preventDefault();
              clearQuery();
            }}
          >
            ×
          </button>
        )}
      </div>

      <div className="launcher__list" ref={listRef} role="listbox" aria-label={t("resultsLabel")}>
        {results.map((hit, index) => {
          const name = nameText(hit.item, hit.matched_field);
          const secondary = secondaryText(hit.item, hit.matched_field) ?? fallbackSubtitle(hit.item);
          const isSelected = index === selected;
          return (
            <div
              key={hit.item.id}
              data-index={index}
              role="option"
              aria-selected={isSelected}
              className={`row${isSelected ? " row--selected" : ""}`}
              onMouseEnter={() => {
                if (!contextMenu) setSelected(index);
              }}
              onClick={() => {
                if (!contextMenu) void launch(hit);
              }}
            >
              <span className="row-rail" aria-hidden="true" />
              <ItemIcon id={hit.item.id} />
              <div className="row-text">
                <div className="row-name" title={name}>
                  <Highlighted text={name} ranges={hit.ranges} />
                </div>
                {ws.show_subtitle && secondary && secondary !== name && (
                  <div className="row-sub" title={secondary}>
                    {secondary}
                  </div>
                )}
              </div>
              {ws.show_hints &&
                (index < 5 ? (
                  <span className="row-hint" aria-hidden="true">
                    Alt+{index + 1}
                  </span>
                ) : (
                  isSelected && (
                    <span className="row-hint row-hint--enter" aria-hidden="true">
                      ↵
                    </span>
                  )
                ))}
            </div>
          );
        })}
        {results.length === 0 && (
          <div className="launcher__empty">
            <svg className="launcher__empty-icon" viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="10.5" cy="10.5" r="6.5" fill="none" stroke="currentColor" strokeWidth="1.6" />
              <line x1="15.5" y1="15.5" x2="21" y2="21" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
            </svg>
            <div className="launcher__empty-title">
              {query.trim() ? t("noResults") : t("emptyHint")}
            </div>
            {!query.trim() && <div className="launcher__empty-hint">{t("footerHint")}</div>}
          </div>
        )}
      </div>

      {toast && (
        <div className="launcher__toast" role="status">
          {toast}
        </div>
      )}

      {contextMenu && (
        <div
          className="ctx-menu"
          role="menu"
          style={{ left: contextMenu.x, top: contextMenu.y }}
          onContextMenu={(event) => {
            event.preventDefault();
            event.stopPropagation();
          }}
        >
          <button
            type="button"
            role="menuitem"
            className="ctx-menu__item"
            onClick={() => {
              setContextMenu(null);
              void invoke("open_settings").catch((error) => showToast(translateError(error)));
            }}
          >
            <Icon name="sliders" size={15} />
            <span className="ctx-menu__label">{t("menuOpenSettings")}</span>
            <span className="ctx-menu__hint">Ctrl+I</span>
          </button>
          <button
            type="button"
            role="menuitem"
            className="ctx-menu__item"
            onClick={() => {
              setContextMenu(null);
              void invoke("hide_launcher");
            }}
          >
            <Icon name="circle-x" size={15} />
            <span className="ctx-menu__label">{t("menuHideLauncher")}</span>
            <span className="ctx-menu__hint">Esc</span>
          </button>
          <div className="ctx-menu__sep" role="separator" />
          <button
            type="button"
            role="menuitem"
            className="ctx-menu__item ctx-menu__item--danger"
            onClick={() => {
              setContextMenu(null);
              void invoke("quit_app");
            }}
          >
            <Icon name="power" size={15} />
            <span className="ctx-menu__label">{t("menuQuit")}</span>
          </button>
        </div>
      )}
    </div>
  );
}
