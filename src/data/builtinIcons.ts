// 内置分类 SVG 线性图标集：与 src-tauri/src/icons.rs 的 category_icon_art 保持一致，
// 前端生成 data URL 后写入 CategoryData.icon，用 <img> 渲染，不依赖系统 Emoji 字体。

export interface BuiltinSvgIcon {
  id: string;
  name: string;
  keywords: string[];
  color: string;
  art: string;
}

export const builtinSvgIcons: BuiltinSvgIcon[] = [
  {
    id: "dev",
    name: "开发",
    color: "#79b8ff",
    keywords: ["开发", "编程", "代码", "dev", "code", "program"],
    art: `<path d="m9.5 7-4.2 5 4.2 5M14.5 7l4.2 5-4.2 5"/>`,
  },
  {
    id: "terminal",
    name: "终端",
    color: "#5eead4",
    keywords: ["终端", "命令行", "shell", "terminal", "powershell"],
    art: `<rect x="4" y="5.2" width="16" height="13.6" rx="2.2"/><path d="m7.2 10 2.8 2.3-2.8 2.3M12.3 15h4.2"/>`,
  },
  {
    id: "file",
    name: "文件",
    color: "#93c5fd",
    keywords: ["文件", "目录", "资源管理", "file", "folder"],
    art: `<path d="M6.8 3.8h6.4l4 4V20H6.8z"/><path d="M13.2 3.8v4h4M9.5 12h5M9.5 15.5h5"/>`,
  },
  {
    id: "office",
    name: "办公",
    color: "#fcd34d",
    keywords: ["办公", "文档", "office", "word", "excel", "ppt"],
    art: `<rect x="3.8" y="7.8" width="16.4" height="11.4" rx="2.2"/><path d="M8.8 7.8V6a1.8 1.8 0 0 1 1.8-1.8h2.8A1.8 1.8 0 0 1 15.2 6v1.8M3.8 12h16.4"/>`,
  },
  {
    id: "boost",
    name: "效率",
    color: "#facc15",
    keywords: ["效率", "快捷", "productivity", "launcher"],
    art: `<path d="M13.2 3.5 7 13h4l-1 7.5L17 10h-4z"/>`,
  },
  {
    id: "music",
    name: "音乐",
    color: "#c4b5fd",
    keywords: ["音乐", "音频", "audio", "music", "sound"],
    art: `<path d="M9.2 17V6.2l8-2v10.8"/><circle cx="6.7" cy="17" r="2.4"/><circle cx="14.7" cy="15" r="2.4"/>`,
  },
  {
    id: "video",
    name: "视频",
    color: "#a78bfa",
    keywords: ["视频", "影音", "播放", "媒体", "video", "media", "movie"],
    art: `<circle cx="12" cy="12" r="8"/><path d="m10 8.7 5.2 3.3-5.2 3.3z"/>`,
  },
  {
    id: "game",
    name: "游戏",
    color: "#f9a8d4",
    keywords: ["游戏", "game", "steam"],
    art: `<rect x="3.5" y="9" width="17" height="7.5" rx="3.7"/><path d="M7.5 12.8h3M9 11.3v3"/><circle cx="15.5" cy="11.8" r=".7"/><circle cx="17.2" cy="13.4" r=".7"/>`,
  },
  {
    id: "design",
    name: "设计",
    color: "#fdba74",
    keywords: ["设计", "绘图", "创作", "design", "draw"],
    art: `<path d="M4 20l1-4 11-11a2.8 2.8 0 0 1 4 4l-11 11z"/><path d="m13.5 7.5 3 3"/>`,
  },
  {
    id: "chat",
    name: "通讯",
    color: "#86efac",
    keywords: ["通讯", "社交", "聊天", "翻译", "语言", "chat", "social", "message", "translate", "language"],
    art: `<path d="M4 5.5h12a3 3 0 0 1 3 3v4a3 3 0 0 1-3 3H9l-5 3v-3.4A3 3 0 0 1 4 12.5z"/>`,
  },
  {
    id: "database",
    name: "数据库",
    color: "#2dd4bf",
    keywords: ["数据库", "database", "sql", "db"],
    art: `<ellipse cx="12" cy="6.2" rx="6.2" ry="2.6"/><path d="M5.8 6.2v5.2c0 1.4 2.8 2.6 6.2 2.6s6.2-1.2 6.2-2.6V6.2"/><path d="M5.8 11.4v5.2c0 1.4 2.8 2.6 6.2 2.6s6.2-1.2 6.2-2.6v-5.2"/>`,
  },
  {
    id: "network",
    name: "网络",
    color: "#67e8f9",
    keywords: ["网络", "浏览器", "代理", "network", "browser", "web", "internet"],
    art: `<circle cx="12" cy="12" r="8"/><path d="M4.2 12h15.6M12 4c2.2 2.4 3.2 5 3.2 8s-1 5.6-3.2 8M12 4c-2.2 2.4-3.2 5-3.2 8s1 5.6 3.2 8"/>`,
  },
  {
    id: "server",
    name: "服务器",
    color: "#94a3b8",
    keywords: ["服务器", "运维", "server", "nas", "host"],
    art: `<rect x="4" y="4.2" width="16" height="6" rx="1.8"/><rect x="4" y="13.8" width="16" height="6" rx="1.8"/><circle cx="7.5" cy="7.2" r=".7"/><circle cx="7.5" cy="16.8" r=".7"/>`,
  },
  {
    id: "system",
    name: "系统",
    color: "#94a3b8",
    keywords: ["系统", "桌面", "system", "desktop"],
    art: `<circle cx="12" cy="12" r="3.2"/><path d="M12 3.8v2M12 18.2v2M3.8 12h2M18.2 12h2M6.2 6.2l1.4 1.4M16.4 16.4l1.4 1.4M17.8 6.2l-1.4 1.4M7.6 16.4 6.2 17.8"/>`,
  },
  {
    id: "security",
    name: "安全",
    color: "#fca5a5",
    keywords: ["安全", "隐私", "防护", "security", "vpn", "password"],
    art: `<path d="M12 3.6 18.6 6v4.7c0 4.5-3 7.3-6.6 8.7-3.6-1.4-6.6-4.2-6.6-8.7V6z"/><path d="m9 11.8 2 2 4-4"/>`,
  },
  {
    id: "learn",
    name: "学习",
    color: "#a3e635",
    keywords: ["学习", "教育", "阅读", "book", "edu", "learn"],
    art: `<path d="M4.5 6.3c3-1.4 5.4-1.5 7.5-.7 2.1-.8 4.5-.7 7.5.7v11.8c-3-1.4-5.4-1.5-7.5-.7-2.1-.8-4.5-.7-7.5.7z"/><path d="M12 5.6v11.8"/>`,
  },
  {
    id: "download",
    name: "下载",
    color: "#5eead4",
    keywords: ["下载", "download"],
    art: `<path d="M12 3.8v9.7M8.3 10l3.7 3.7 3.7-3.7M5 18.8h14"/>`,
  },
  {
    id: "cloud",
    name: "云存储",
    color: "#67e8f9",
    keywords: ["云", "存储", "cloud", "storage", "drive"],
    art: `<path d="M7.2 18h9.6a4 4 0 0 0 .9-7.9A6 6 0 0 0 6.3 8.6 4.7 4.7 0 0 0 .9 9.4z"/>`,
  },
  {
    id: "image",
    name: "图像",
    color: "#f0abfc",
    keywords: ["图像", "图片", "image", "photo", "picture"],
    art: `<rect x="3.8" y="5" width="16.4" height="14" rx="2.4"/><circle cx="8.6" cy="9.6" r="1.3"/><path d="m5.4 16.8 4.2-4.2 3 3 2.2-2.2 3.8 3.8"/>`,
  },
  {
    id: "mail",
    name: "邮件",
    color: "#fcd34d",
    keywords: ["邮件", "邮箱", "mail", "email"],
    art: `<rect x="3.8" y="5.4" width="16.4" height="13.2" rx="2.2"/><path d="m4.5 7 7.5 5.5 7.5-5.5"/>`,
  },
  {
    id: "ai",
    name: "智能",
    color: "#5eead4",
    keywords: ["智能", "人工智能", "ai", "gpt", "llm"],
    art: `<path d="M12 3.6 13.4 8.6 18.4 10 13.4 11.4 12 16.4 10.6 11.4 5.6 10 10.6 8.6z"/><path d="M5 15.5v3M3.5 17h3"/>`,
  },
  {
    id: "virtual",
    name: "虚拟化",
    color: "#c4b5fd",
    keywords: ["虚拟", "容器", "虚拟机", "virtual", "vm", "docker"],
    art: `<path d="m12 3.8 7 4v8.4l-7 4-7-4V7.8z"/><path d="m5 7.8 7 4 7-4M12 11.8v8.4"/>`,
  },
  {
    id: "archive",
    name: "压缩",
    color: "#f0b67f",
    keywords: ["压缩", "解压", "归档", "archive", "zip"],
    art: `<path d="M4 7h16v13H4z"/><path d="M3 4.5h18V8H3zM9 11h6"/>`,
  },
  {
    id: "hardware",
    name: "硬件",
    color: "#7dd3fc",
    keywords: ["硬件", "驱动", "显卡", "hardware", "driver", "chip"],
    art: `<rect x="6.5" y="6.5" width="11" height="11" rx="2"/><path d="M9.5 3.5v3M14.5 3.5v3M9.5 17.5v3M14.5 17.5v3M3.5 9.5h3M3.5 14.5h3M17.5 9.5h3M17.5 14.5h3"/>`,
  },
  {
    id: "finance",
    name: "财务",
    color: "#86efac",
    keywords: ["财务", "记账", "钱包", "finance", "wallet", "money"],
    art: `<rect x="3.8" y="6.2" width="16.4" height="12.6" rx="2.4"/><path d="M3.8 9.8h16.4M15.8 14h2.5"/>`,
  },
  {
    id: "health",
    name: "医疗",
    color: "#fb7185",
    keywords: ["医疗", "健康", "health", "medical"],
    art: `<path d="M12 19.5S4.5 15 4.5 9.5a4 4 0 0 1 7.5-1.7 4 4 0 0 1 7.5 1.7C19.5 15 12 19.5 12 19.5z"/>`,
  },
  {
    id: "capture",
    name: "截图",
    color: "#fbbf24",
    keywords: ["截图", "录屏", "screenshot", "capture", "camera"],
    art: `<path d="M4 8h3l1.2-2h7.6L17 8h3v11H4z"/><circle cx="12" cy="13.2" r="3.2"/>`,
  },
  {
    id: "remote",
    name: "远程",
    color: "#93c5fd",
    keywords: ["远程", "控制", "remote", "rdp"],
    art: `<rect x="3.8" y="4.5" width="16.4" height="12" rx="2"/><path d="M9 20h6M12 16.5V20"/>`,
  },
  {
    id: "general",
    name: "通用",
    color: "#94a3b8",
    keywords: ["通用", "默认", "分类", "general", "default"],
    art: `<rect x="4" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.5"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.5"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.5"/>`,
  },
];

const SVG_PREFIX = "data:image/svg+xml;base64,";

export function builtinSvgMarkup(icon: BuiltinSvgIcon): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><rect x="1.2" y="1.2" width="21.6" height="21.6" rx="5.8" fill="#0f172a" stroke="${icon.color}" stroke-opacity=".28"/><g fill="none" stroke="${icon.color}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${icon.art}</g></svg>`;
}

export function builtinSvgDataUrl(icon: BuiltinSvgIcon): string {
  return SVG_PREFIX + btoa(builtinSvgMarkup(icon));
}

/** 把 SVG data URL 归一成可比较的图形信息，避免多来源图标因编码差异漏掉选中态。 */
export function svgDataUrlKey(value: string): string {
  if (!value.startsWith(SVG_PREFIX)) return value;
  try {
    return atob(value.slice(SVG_PREFIX.length)).replace(/\s+/g, "");
  } catch {
    return value;
  }
}

export interface BuiltinSvgOption {
  name: string;
  value: string;
  keywords: string[];
}

export const builtinSvgOptions: BuiltinSvgOption[] = builtinSvgIcons.map((icon) => ({
  name: icon.name,
  value: builtinSvgDataUrl(icon),
  keywords: icon.keywords,
}));
