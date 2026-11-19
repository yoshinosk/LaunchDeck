export function formatSize(bytes: number): string {
  if (!bytes || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value.toFixed(value >= 100 ? 0 : 1)} ${units[index]}`;
}

export function formatRelative(timestamp: number | null): string {
  if (!timestamp) return "从未使用";
  const diff = Date.now() - timestamp;
  if (diff < 60_000) return "刚刚";
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`;
  if (diff < 2_592_000_000) return `${Math.floor(diff / 86_400_000)} 天前`;
  return new Date(timestamp).toLocaleDateString("zh-CN", {
    month: "short",
    day: "numeric",
  });
}

export function splitPath(path: string): string[] {
  return path.split(/[\\/]/).filter(Boolean);
}

export function baseName(path: string): string {
  const parts = splitPath(path);
  return parts[parts.length - 1] || path;
}

export function parentName(path: string): string {
  const parts = splitPath(path);
  return parts.length > 1 ? parts[parts.length - 2] : "";
}

export function extLabel(ext: string): string {
  return ext ? ext.toUpperCase() : "FILE";
}

export function itemTypeLabel(itemType: number, ext: string): string {
  if (itemType === 1) return "文件夹";
  if (itemType === 2) return "网址";
  if (itemType === 3) return "系统";
  if (itemType === 4) return "应用";
  if (itemType === 5) return "多项目";
  return extLabel(ext);
}

export function initialOf(name: string): string {
  return name.trim().charAt(0).toUpperCase() || "?";
}
