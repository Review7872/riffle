import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from "react";

// ---------------------------------------------------------------------------
// 图标：统一 24 视口、1.8 描边的线性图标集（内联 SVG，无需外部资源）
// ---------------------------------------------------------------------------

export type IconName =
  | "sliders"
  | "layers"
  | "grid"
  | "info"
  | "keyboard"
  | "power"
  | "circle-x"
  | "list"
  | "globe"
  | "palette"
  | "moon"
  | "sun"
  | "monitor"
  | "font"
  | "folder"
  | "refresh"
  | "plus"
  | "file"
  | "trash"
  | "edit"
  | "check"
  | "x"
  | "chevron-down"
  | "search"
  | "alert"
  | "sparkles"
  | "move"
  | "droplet"
  | "zap"
  | "eye-off";

const ICON_PATHS: Record<IconName, ReactNode> = {
  sliders: (
    <>
      <line x1="4" y1="7" x2="20" y2="7" />
      <circle cx="9" cy="7" r="2.2" />
      <line x1="4" y1="12" x2="20" y2="12" />
      <circle cx="15" cy="12" r="2.2" />
      <line x1="4" y1="17" x2="20" y2="17" />
      <circle cx="7.5" cy="17" r="2.2" />
    </>
  ),
  layers: (
    <>
      <polygon points="12 3 21 8 12 13 3 8 12 3" />
      <polyline points="3 12 12 17 21 12" />
      <polyline points="3 16 12 21 21 16" />
    </>
  ),
  grid: (
    <>
      <rect x="3.5" y="3.5" width="7" height="7" rx="1.5" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="1.5" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="1.5" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="1.5" />
    </>
  ),
  info: (
    <>
      <circle cx="12" cy="12" r="9" />
      <line x1="12" y1="11" x2="12" y2="16.5" />
      <circle cx="12" cy="7.8" r="1" fill="currentColor" stroke="none" />
    </>
  ),
  keyboard: (
    <>
      <rect x="2.5" y="5.5" width="19" height="13" rx="2.5" />
      <line x1="6.5" y1="9.5" x2="6.5" y2="9.5" />
      <line x1="10" y1="9.5" x2="10" y2="9.5" />
      <line x1="13.5" y1="9.5" x2="13.5" y2="9.5" />
      <line x1="17" y1="9.5" x2="17" y2="9.5" />
      <line x1="7" y1="14.5" x2="17" y2="14.5" />
    </>
  ),
  power: (
    <>
      <path d="M12 3v9" />
      <path d="M6.3 6.5a8 8 0 1 0 11.4 0" />
    </>
  ),
  "circle-x": (
    <>
      <circle cx="12" cy="12" r="9" />
      <line x1="9" y1="9" x2="15" y2="15" />
      <line x1="15" y1="9" x2="9" y2="15" />
    </>
  ),
  list: (
    <>
      <line x1="8.5" y1="6" x2="20" y2="6" />
      <line x1="8.5" y1="12" x2="20" y2="12" />
      <line x1="8.5" y1="18" x2="20" y2="18" />
      <circle cx="4.5" cy="6" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="4.5" cy="12" r="1.1" fill="currentColor" stroke="none" />
      <circle cx="4.5" cy="18" r="1.1" fill="currentColor" stroke="none" />
    </>
  ),
  globe: (
    <>
      <circle cx="12" cy="12" r="9" />
      <ellipse cx="12" cy="12" rx="4" ry="9" />
      <line x1="3" y1="12" x2="21" y2="12" />
    </>
  ),
  palette: (
    <>
      <path d="M12 3a9 9 0 1 0 0 18c1.1 0 2-.9 2-2 0-.6-.2-1-.5-1.4-.3-.4-.5-.8-.5-1.3 0-1.1.9-2 2-2H17a4 4 0 0 0 4-4c0-4.1-4-7.3-9-7.3z" />
      <circle cx="7.5" cy="11.5" r="1" fill="currentColor" stroke="none" />
      <circle cx="10" cy="7.5" r="1" fill="currentColor" stroke="none" />
      <circle cx="14.5" cy="7.5" r="1" fill="currentColor" stroke="none" />
      <circle cx="17.5" cy="11" r="1" fill="currentColor" stroke="none" />
    </>
  ),
  moon: <path d="M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z" />,
  sun: (
    <>
      <circle cx="12" cy="12" r="4" />
      <line x1="12" y1="2.5" x2="12" y2="5" />
      <line x1="12" y1="19" x2="12" y2="21.5" />
      <line x1="2.5" y1="12" x2="5" y2="12" />
      <line x1="19" y1="12" x2="21.5" y2="12" />
      <line x1="5.3" y1="5.3" x2="7.1" y2="7.1" />
      <line x1="16.9" y1="16.9" x2="18.7" y2="18.7" />
      <line x1="5.3" y1="18.7" x2="7.1" y2="16.9" />
      <line x1="16.9" y1="7.1" x2="18.7" y2="5.3" />
    </>
  ),
  monitor: (
    <>
      <rect x="2.5" y="4" width="19" height="13" rx="2" />
      <line x1="8.5" y1="20.5" x2="15.5" y2="20.5" />
      <line x1="12" y1="17" x2="12" y2="20.5" />
    </>
  ),
  font: (
    <>
      <polyline points="4.5 20 12 4 19.5 20" />
      <line x1="7.5" y1="14" x2="16.5" y2="14" />
    </>
  ),
  folder: (
    <path d="M3 7.5A2 2 0 0 1 5 5.5h4l2 2.2h8a2 2 0 0 1 2 2v8.3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  ),
  refresh: (
    <>
      <path d="M20 11.5A8 8 0 0 0 5.7 6.7L4 8.5" />
      <polyline points="4 4 4 8.5 8.5 8.5" />
      <path d="M4 12.5a8 8 0 0 0 14.3 4.8L20 15.5" />
      <polyline points="20 20 20 15.5 15.5 15.5" />
    </>
  ),
  plus: (
    <>
      <line x1="12" y1="5" x2="12" y2="19" />
      <line x1="5" y1="12" x2="19" y2="12" />
    </>
  ),
  file: (
    <>
      <path d="M6.5 3h7.5l4.5 4.5V19a2 2 0 0 1-2 2h-10a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" />
      <polyline points="14 3 14 7.5 18.5 7.5" />
    </>
  ),
  trash: (
    <>
      <polyline points="4 7 20 7" />
      <path d="M9 7V4.5h6V7" />
      <path d="M6.5 7l0.9 12.5h9.2L17.5 7" />
      <line x1="10" y1="11" x2="10" y2="16" />
      <line x1="14" y1="11" x2="14" y2="16" />
    </>
  ),
  edit: (
    <>
      <path d="M12.5 20H20" />
      <path d="M16.5 3.8a2.1 2.1 0 0 1 3 3L7.2 19.1 3.5 20l.9-3.7z" />
    </>
  ),
  check: <polyline points="5 12.5 10 17.5 19 7" />,
  x: (
    <>
      <line x1="6" y1="6" x2="18" y2="18" />
      <line x1="18" y1="6" x2="6" y2="18" />
    </>
  ),
  "chevron-down": <polyline points="6 9.5 12 15.5 18 9.5" />,
  search: (
    <>
      <circle cx="11" cy="11" r="6.8" />
      <line x1="16" y1="16" x2="21" y2="21" />
    </>
  ),
  alert: (
    <>
      <path d="M12 3.5 21.5 19.5h-19z" />
      <line x1="12" y1="10" x2="12" y2="14" />
      <circle cx="12" cy="17" r="0.9" fill="currentColor" stroke="none" />
    </>
  ),
  sparkles: (
    <>
      <path d="M12 3l1.7 4.6L18 9.3l-4.3 1.7L12 15.6l-1.7-4.6L6 9.3l4.3-1.7z" />
      <path d="M18.5 14.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z" />
    </>
  ),
  move: (
    <>
      <polyline points="12 3 15 6 12 9" />
      <polyline points="12 15 15 18 12 21" />
      <polyline points="3 12 6 9 9 12" />
      <polyline points="15 12 18 9 21 12" />
      <line x1="12" y1="3" x2="12" y2="21" />
      <line x1="3" y1="12" x2="21" y2="12" />
    </>
  ),
  droplet: <path d="M12 3.5c3.2 3.7 6 7 6 10.5a6 6 0 0 1-12 0c0-3.5 2.8-6.8 6-10.5z" />,
  zap: <polygon points="13 2.5 4.5 13.5 11 13.5 10 21.5 19.5 10.5 13 10.5 13 2.5" />,
  "eye-off": (
    <>
      <path d="M3 3l18 18" />
      <path d="M10.6 10.6a2 2 0 0 0 2.8 2.8" />
      <path d="M9.9 5.2A9.6 9.6 0 0 1 12 5c5 0 9 4.5 10 7-.4 1-1.2 2.3-2.3 3.5" />
      <path d="M6.2 6.7C4.3 8 3 10 2 12c1 2.5 5 7 10 7 1.6 0 3-.4 4.3-1" />
    </>
  ),
};

export function Icon({
  name,
  size = 18,
  className,
  strokeWidth = 1.8,
}: {
  name: IconName;
  size?: number;
  className?: string;
  strokeWidth?: number;
}) {
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {ICON_PATHS[name]}
    </svg>
  );
}

// ---------------------------------------------------------------------------
// 开关（Fluent ToggleSwitch 风格）
// ---------------------------------------------------------------------------

export function ToggleSwitch({
  checked,
  onChange,
  disabled = false,
  label,
  small = false,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  label?: string;
  small?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`switch${checked ? " is-on" : ""}${small ? " switch--small" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span className="switch__knob" />
    </button>
  );
}

// ---------------------------------------------------------------------------
// 下拉选择（自定义弹出列表，替代原生 select）
// ---------------------------------------------------------------------------

export interface SelectOption<T extends string> {
  value: T;
  label: string;
  icon?: IconName;
}

export function Select<T extends string>({
  value,
  options,
  onChange,
  disabled = false,
  ariaLabel,
}: {
  value: T;
  options: SelectOption<T>[];
  onChange: (value: T) => void;
  disabled?: boolean;
  ariaLabel?: string;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const listId = useId();
  const selectedIndex = Math.max(
    0,
    options.findIndex((o) => o.value === value),
  );
  const selected = options[selectedIndex];

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (!rootRef.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);

  const openList = () => {
    if (disabled) return;
    setActive(selectedIndex);
    setOpen(true);
  };

  const onKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (disabled) return;
    if (!open) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp" || event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        openList();
      }
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      setOpen(false);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((i) => (i + 1) % options.length);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((i) => (i - 1 + options.length) % options.length);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const option = options[active];
      if (option) onChange(option.value);
      setOpen(false);
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  };

  return (
    <div
      className={`select${open ? " is-open" : ""}${disabled ? " is-disabled" : ""}`}
      ref={rootRef}
      onKeyDown={onKeyDown}
    >
      <button
        type="button"
        className="select__trigger"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-label={ariaLabel}
        disabled={disabled}
        onClick={() => (open ? setOpen(false) : openList())}
      >
        {selected?.icon && <Icon name={selected.icon} size={15} />}
        <span className="select__value">{selected?.label ?? ""}</span>
        <Icon name="chevron-down" size={14} className="select__chevron" />
      </button>
      {open && (
        <ul className="select__popover" role="listbox" id={listId}>
          {options.map((option, index) => {
            const isSelected = option.value === value;
            return (
              <li key={option.value}>
                <button
                  type="button"
                  role="option"
                  aria-selected={isSelected}
                  className={`select__option${isSelected ? " is-selected" : ""}${
                    index === active ? " is-active" : ""
                  }`}
                  onMouseEnter={() => setActive(index)}
                  onClick={() => {
                    onChange(option.value);
                    setOpen(false);
                  }}
                >
                  {option.icon && <Icon name={option.icon} size={15} />}
                  <span className="select__option-label">{option.label}</span>
                  {isSelected && <Icon name="check" size={14} className="select__check" />}
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// 分段控件（用于深浅色等少量互斥选项）
// ---------------------------------------------------------------------------

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: IconName;
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
}: {
  value: T;
  options: SegmentedOption<T>[];
  onChange: (value: T) => void;
  ariaLabel?: string;
}) {
  return (
    <div className="segmented" role="radiogroup" aria-label={ariaLabel}>
      {options.map((option) => {
        const isActive = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={isActive}
            className={`segmented__item${isActive ? " is-active" : ""}`}
            onClick={() => onChange(option.value)}
          >
            {option.icon && <Icon name={option.icon} size={15} />}
            <span>{option.label}</span>
          </button>
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// 设置行（图标磁贴 + 标题/说明 + 右侧控件）
// ---------------------------------------------------------------------------

export function SettingRow({
  icon,
  title,
  desc,
  children,
  stacked = false,
}: {
  icon: IconName;
  title: string;
  desc?: string;
  children?: ReactNode;
  stacked?: boolean;
}) {
  return (
    <div className={`setting-row${stacked ? " setting-row--stacked" : ""}`}>
      <span className="setting-row__tile">
        <Icon name={icon} size={18} />
      </span>
      <div className="setting-row__text">
        <div className="setting-row__title">{title}</div>
        {desc && <div className="setting-row__desc">{desc}</div>}
      </div>
      {children && <div className="setting-row__control">{children}</div>}
    </div>
  );
}

// ---------------------------------------------------------------------------
// 皮肤预览卡（直观展示三套皮肤的差异）
// ---------------------------------------------------------------------------

export function SkinPreview({ skin }: { skin: "win11" | "win10" | "macos" }) {
  return (
    <div className={`skin-preview skin-preview--${skin}`} aria-hidden="true">
      <div className="skin-preview__window">
        <div className="skin-preview__search">
          <span className="skin-preview__bar" />
          <span className="skin-preview__icon" />
        </div>
        <div className="skin-preview__row skin-preview__row--selected">
          <span className="skin-preview__rail" />
          <span className="skin-preview__tile" />
          <span className="skin-preview__lines">
            <i />
            <i />
          </span>
        </div>
        <div className="skin-preview__row">
          <span className="skin-preview__tile" />
          <span className="skin-preview__lines">
            <i />
            <i />
          </span>
        </div>
      </div>
    </div>
  );
}
