import { invoke } from "@tauri-apps/api/core";

// 图标内存缓存：整个前端进程内每个条目只请求一次图标
const pending = new Map<string, Promise<string | null>>();
const resolved = new Map<string, string | null>();

/** 已解析的图标 data URL；`undefined` 表示尚未加载完成。 */
export function peekIcon(id: string): string | null | undefined {
  return resolved.get(id);
}

export function loadIcon(id: string): Promise<string | null> {
  let task = pending.get(id);
  if (!task) {
    task = invoke<string | null>("get_icon", { id })
      .then((url) => {
        resolved.set(id, url);
        return url;
      })
      .catch(() => {
        resolved.set(id, null);
        return null;
      });
    pending.set(id, task);
  }
  return task;
}
