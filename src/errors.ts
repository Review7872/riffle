import { t, type MessageKey } from "./i18n";

// IPC 错误统一为 `ERR_<CODE>: <detail>`。界面展示时按错误码映射到双语字典，
// 避免英文界面下出现后端返回的中文细节文案。

/** 取错误码（如 `ERR_FOLDER_TOO_MANY`）。 */
export function errorCode(error: unknown): string {
  const raw = error instanceof Error ? error.message : String(error ?? "");
  const match = /^(ERR_[A-Z_]+):/.exec(raw);
  return match ? match[1] : "";
}

/** 把 IPC 错误转成当前语言的用户可读文本。 */
export function translateError(error: unknown): string {
  const raw = error instanceof Error ? error.message : String(error ?? "");
  const code = errorCode(error);
  const key = CODE_TO_MESSAGE[code];
  if (key) return t(key);
  // 未知错误码：去掉前缀后原样展示
  return raw.replace(/^ERR_[A-Z_]+:\s*/, "") || t("errorGeneric");
}

const CODE_TO_MESSAGE: Record<string, MessageKey> = {
  ERR_FOLDER_TOO_MANY: "errFolderTooMany",
  ERR_PATH_NOT_FOUND: "errPathNotFound",
  ERR_NOT_A_FILE: "errNotAFile",
  ERR_NOT_A_FOLDER: "errNotAFolder",
  ERR_NOT_LAUNCHABLE: "errNotLaunchable",
  ERR_SOURCE_NOT_FOUND: "errSourceNotFound",
  ERR_BUILTIN_SOURCE: "errBuiltinSource",
  ERR_NAME_EMPTY: "errNameEmpty",
  ERR_ITEM_NOT_FOUND: "errItemNotFound",
  ERR_HOTKEY_REGISTER: "errHotkeyRegister",
  ERR_HOTKEY_INVALID: "errHotkeyInvalid",
  ERR_FONT_NOT_FOUND: "errFontNotFound",
  ERR_FONT_FORMAT: "errFontFormat",
  ERR_FONT_INVALID: "errFontInvalid",
  ERR_FONT_READ: "errFontRead",
  ERR_FONT_WRITE: "errFontWrite",
  ERR_LAUNCH_FAILED: "errLaunchFailed",
  ERR_UNSUPPORTED: "errUnsupported",
  ERR_SETTINGS_HOTKEY: "errSettingsHotkey",
  ERR_SETTINGS_SOURCE: "errSettingsSource",
  ERR_SETTINGS_IMPORT: "errSettingsImport",
  ERR_SETTINGS_EXPORT: "errSettingsExport",
  ERR_WINDOW: "errWindow",
  ERR_ICON: "errUnavailable",
  ERR_OPEN_DIR: "errUnavailable",
};
