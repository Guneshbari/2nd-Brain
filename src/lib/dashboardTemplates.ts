export type DashboardTemplateCategory =
  | "All styles"
  | "Minimal"
  | "Agentic OS"
  | "Colorful"
  | "Dark";

export interface DashboardTemplateDef {
  id: string;
  name: string;
  file: string;
  category: Exclude<DashboardTemplateCategory, "All styles">;
  vendor: string;
  surface: string;
  accent: string;
  secondary: string;
  isDark: boolean;
}

export const DASHBOARD_TEMPLATE_CATEGORIES: DashboardTemplateCategory[] = [
  "All styles",
  "Minimal",
  "Agentic OS",
  "Colorful",
  "Dark",
];

/**
 * Full catalog of the 26 bundled standalone HTML dashboard templates in `public/dashboard-templates/`.
 */
export const DASHBOARD_TEMPLATES: DashboardTemplateDef[] = [
  // Minimal
  {
    id: "tabler",
    name: "Tabler",
    file: "tabler.html",
    category: "Minimal",
    vendor: "Tabler",
    surface: "#f6f8fb",
    accent: "#206bc4",
    secondary: "#2fb344",
    isDark: false,
  },
  {
    id: "material-dashboard",
    name: "Material Dashboard",
    file: "material-dashboard-v3.html",
    category: "Minimal",
    vendor: "Creative Tim",
    surface: "#f5f5f5",
    accent: "#43a047",
    secondary: "#262626",
    isDark: false,
  },
  {
    id: "paper-dashboard",
    name: "Paper Dashboard",
    file: "paper-dashboard.html",
    category: "Minimal",
    vendor: "Creative Tim",
    surface: "#f4f3ef",
    accent: "#ef8157",
    secondary: "#51cbce",
    isDark: false,
  },
  {
    id: "light-bootstrap",
    name: "Light Bootstrap",
    file: "light-bootstrap-dashboard.html",
    category: "Minimal",
    vendor: "Creative Tim",
    surface: "#f7f7f8",
    accent: "#1dc7ea",
    secondary: "#ff9500",
    isDark: false,
  },
  {
    id: "sb-admin-2",
    name: "SB Admin 2",
    file: "startbootstrap-sb-admin-2.html",
    category: "Minimal",
    vendor: "Start Bootstrap",
    surface: "#f8f9fc",
    accent: "#4e73df",
    secondary: "#1cc88a",
    isDark: false,
  },
  {
    id: "sb-admin",
    name: "SB Admin",
    file: "startbootstrap-sb-admin.html",
    category: "Minimal",
    vendor: "Start Bootstrap",
    surface: "#ffffff",
    accent: "#0d6efd",
    secondary: "#dc3545",
    isDark: false,
  },
  {
    id: "adminkit",
    name: "AdminKit",
    file: "adminkit.html",
    category: "Minimal",
    vendor: "AdminKit",
    surface: "#f5f7fb",
    accent: "#3b7ddd",
    secondary: "#1cbb8c",
    isDark: false,
  },
  {
    id: "majestic",
    name: "Majestic",
    file: "MajesticAdmin-Free-Bootstrap-Admin-Template.html",
    category: "Minimal",
    vendor: "BootstrapDash",
    surface: "#f3f3f3",
    accent: "#4d83ff",
    secondary: "#ff4747",
    isDark: false,
  },
  {
    id: "plainadmin",
    name: "PlainAdmin",
    file: "plainadmin.html",
    category: "Minimal",
    vendor: "PlainAdmin",
    surface: "#f1f5f9",
    accent: "#365cf5",
    secondary: "#219653",
    isDark: false,
  },
  {
    id: "soft-ui",
    name: "Soft UI",
    file: "soft-ui-dashboard.html",
    category: "Minimal",
    vendor: "Creative Tim",
    surface: "#f8f9fa",
    accent: "#cb0c9f",
    secondary: "#3a416f",
    isDark: false,
  },
  {
    id: "sneat",
    name: "Sneat",
    file: "sneat-html-admin-template-free.html",
    category: "Minimal",
    vendor: "ThemeSelection",
    surface: "#f5f5f9",
    accent: "#696cff",
    secondary: "#71dd37",
    isDark: false,
  },

  // Agentic OS
  {
    id: "orbit-agentic-os",
    name: "Orbit Agentic OS",
    file: "orbit-agentic-os.html",
    category: "Agentic OS",
    vendor: "2nd Brain",
    surface: "#090d14",
    accent: "#38bdf8",
    secondary: "#34d399",
    isDark: true,
  },
  {
    id: "waystation-agentic-os",
    name: "Waystation Agentic OS",
    file: "waystation-agentic-os.html",
    category: "Agentic OS",
    vendor: "2nd Brain",
    surface: "#0c1218",
    accent: "#2dd4bf",
    secondary: "#f59e0b",
    isDark: true,
  },
  {
    id: "meridian-agentic-os",
    name: "Meridian Agentic OS",
    file: "meridian-agentic-os.html",
    category: "Agentic OS",
    vendor: "2nd Brain",
    surface: "#0a0e16",
    accent: "#818cf8",
    secondary: "#22d3ee",
    isDark: true,
  },
  {
    id: "cosmos-agentic-os",
    name: "Cosmos Agentic OS",
    file: "cosmos-agentic-os.html",
    category: "Agentic OS",
    vendor: "2nd Brain",
    surface: "#080b12",
    accent: "#60a5fa",
    secondary: "#a78bfa",
    isDark: true,
  },
  {
    id: "sales-os",
    name: "Sales OS",
    file: "sales-os.html",
    category: "Agentic OS",
    vendor: "2nd Brain",
    surface: "#0f1115",
    accent: "#eab308",
    secondary: "#38bdf8",
    isDark: true,
  },
  {
    id: "marketing-os",
    name: "Marketing OS",
    file: "marketing-os.html",
    category: "Agentic OS",
    vendor: "2nd Brain",
    surface: "#0b0f17",
    accent: "#f43f5e",
    secondary: "#fb923c",
    isDark: true,
  },

  // Colorful
  {
    id: "now-ui",
    name: "Now UI",
    file: "now-ui-dashboard.html",
    category: "Colorful",
    vendor: "Creative Tim",
    surface: "#ebecf1",
    accent: "#f96332",
    secondary: "#2ca8ff",
    isDark: false,
  },
  {
    id: "materio",
    name: "Materio",
    file: "materio-bootstrap-html-admin-template-free.html",
    category: "Colorful",
    vendor: "ThemeSelection",
    surface: "#f4f5fa",
    accent: "#9155fd",
    secondary: "#56ca00",
    isDark: false,
  },
  {
    id: "argon",
    name: "Argon",
    file: "argon-dashboard.html",
    category: "Colorful",
    vendor: "Creative Tim",
    surface: "#f8f9fe",
    accent: "#5e72e4",
    secondary: "#11cdef",
    isDark: false,
  },
  {
    id: "purple-admin",
    name: "Purple Admin",
    file: "PurpleAdmin-Free-Admin-Template.html",
    category: "Colorful",
    vendor: "BootstrapDash",
    surface: "#f2edf3",
    accent: "#b66dff",
    secondary: "#07cdae",
    isDark: false,
  },
  {
    id: "star-admin",
    name: "Star Admin",
    file: "StarAdmin-Free-Bootstrap-Admin-Template.html",
    category: "Colorful",
    vendor: "BootstrapDash",
    surface: "#f4f5f7",
    accent: "#1f3bb3",
    secondary: "#52cdff",
    isDark: false,
  },
  {
    id: "adminlte",
    name: "AdminLTE",
    file: "AdminLTE.html",
    category: "Colorful",
    vendor: "Colorlib",
    surface: "#f4f6f9",
    accent: "#007bff",
    secondary: "#28a745",
    isDark: false,
  },
  {
    id: "mazer",
    name: "Mazer",
    file: "mazer.html",
    category: "Colorful",
    vendor: "Zuramai",
    surface: "#f2f7ff",
    accent: "#435ebe",
    secondary: "#57caeb",
    isDark: false,
  },

  // Dark
  {
    id: "black-dashboard",
    name: "Black Dashboard",
    file: "black-dashboard.html",
    category: "Dark",
    vendor: "Creative Tim",
    surface: "#1e1e2f",
    accent: "#e14eca",
    secondary: "#1d8cf8",
    isDark: true,
  },
  {
    id: "corona",
    name: "Corona",
    file: "corona-free-dark-bootstrap-admin-template.html",
    category: "Dark",
    vendor: "BootstrapDash",
    surface: "#000000",
    accent: "#0090e7",
    secondary: "#00d25b",
    isDark: true,
  },
];

export const HOME_DASHBOARD_EVENT = "sb-home-dashboard-changed";

function homeStorageKey(vaultPath?: string | null): string {
  return `sb.homeDashboardPath.${vaultPath || "default"}`;
}

export function getHomeDashboardPath(vaultPath?: string | null): string | null {
  try {
    return localStorage.getItem(homeStorageKey(vaultPath));
  } catch {
    return null;
  }
}

export function setHomeDashboardPath(vaultPath: string | null | undefined, relPath: string | null): void {
  try {
    if (relPath) localStorage.setItem(homeStorageKey(vaultPath), relPath);
    else localStorage.removeItem(homeStorageKey(vaultPath));
  } catch {
    // ignore storage errors
  }
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent(HOME_DASHBOARD_EVENT, { detail: relPath }));
  }
}

export function templateUrl(template: DashboardTemplateDef): string {
  return `/dashboard-templates/${template.file}`;
}

export function templateThumbnailUrl(template: DashboardTemplateDef): string {
  return `/dashboard-thumbnails/${template.file.replace(/\.html?$/i, ".webp")}`;
}

export function sanitizeDashboardFileName(name: string): string {
  const cleaned = name
    .replace(/\.html?$/i, "")
    .replace(/[\\/:*?"<>|]+/g, " ")
    .replace(/\s+/g, " ")
    .trim();
  return cleaned || "Dashboard";
}
