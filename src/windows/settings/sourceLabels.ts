import { t } from "../../i18n";
import type { SourceInfo } from "../../types";

export function builtinSourceLabel(type: SourceInfo["source_type"]): string {
  switch (type) {
    case "start_menu_user":
      return t("source_start_menu_user");
    case "start_menu_system":
      return t("source_start_menu_system");
    case "desktop":
      return t("source_desktop");
    case "uwp":
      return t("source_uwp");
    default:
      return type;
  }
}

/** 把条目上的 source_id 映射为可展示的来源名称。 */
export function sourceLabel(sourceId: string, sources: SourceInfo[]): string {
  const source = sources.find((s) => s.id === sourceId);
  if (!source) return t("sourceUnknown");
  if (source.builtin) return builtinSourceLabel(source.source_type);
  return source.label || sourceId;
}
