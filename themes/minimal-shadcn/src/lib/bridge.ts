export interface BridgeModSummary {
  id: string
  name: string
  author: string
  version: string
  category: string
  enabled: boolean
  has_conflict: boolean
  has_update: boolean
  description: string
}

export interface ThemeManifest {
  schema_version: number
  id: string
  name: string
  version: string
  author: string
  description: string
  engine: "native-egui" | "web-bridge"
  entry?: string | null
  tags: string[]
}

export interface InstalledTheme {
  manifest: ThemeManifest
  builtin: boolean
  root_dir?: string | null
}

export interface BridgeStateSnapshot {
  app_version: string
  active_theme_id: string
  god_mode_enabled: boolean
  wiki_language_switch_visible: boolean
  wiki_lang: "zh" | "en"
  active_profile_name: string
  game_running: boolean
  smapi_installed: boolean
  game_dir: string
  portable_mode: boolean
  auto_switch_english_ime: boolean
  show_mod_profiler: boolean
  enable_debug_mode: boolean
  total_mods: number
  enabled_mods: number
  issue_mods: number
  updatable_mods: number
  mods: BridgeModSummary[]
  themes: InstalledTheme[]
}

export interface WikiSearchHit {
  title: string
  snippet: string
}

export type WikiInline =
  | { kind: "text"; text: string }
  | { kind: "bold"; text: string }
  | { kind: "italic"; text: string }
  | { kind: "code"; text: string }
  | { kind: "link"; text: string; target: string; external: boolean }
  | { kind: "inline_image"; url: string; alt: string }

export type WikiBlock =
  | { type: "heading"; level: number; text: string }
  | { type: "paragraph"; inlines: WikiInline[] }
  | { type: "list"; ordered: boolean; items: WikiInline[][] }
  | { type: "table"; headers: string[]; rows: string[][] }
  | { type: "quote"; text: string }
  | { type: "image"; url: string; alt: string; caption: string }

export interface WikiPage {
  lang: "zh" | "en"
  title: string
  display_title: string
  source_url: string
  fetched_at: number
  from_cache: boolean
  infobox?: {
    title: string
    image_url?: string | null
    rows: { label: string; value: string }[]
  } | null
  sections: { level: number; number: string; title: string; anchor: string }[]
  blocks: WikiBlock[]
  image_urls: string[]
  langlinks: Record<string, string>
}

export const FALLBACK_STATE: BridgeStateSnapshot = {
  app_version: "3.3.0",
  active_theme_id: "minimal-shadcn",
  god_mode_enabled: false,
  wiki_language_switch_visible: false,
  wiki_lang: "zh",
  active_profile_name: "默认配置方案",
  game_running: false,
  smapi_installed: true,
  game_dir: "~/Library/Application Support/Steam/steamapps/common/Stardew Valley",
  portable_mode: false,
  auto_switch_english_ime: true,
  show_mod_profiler: true,
  enable_debug_mode: false,
  total_mods: 4,
  enabled_mods: 3,
  issue_mods: 0,
  updatable_mods: 1,
  mods: [
    {
      id: "ContentPatcher",
      name: "Content Patcher",
      author: "Pathoschild",
      version: "2.5.1",
      category: "Framework",
      enabled: true,
      has_conflict: false,
      has_update: false,
      description: "Core asset patching framework.",
    },
    {
      id: "StardewValleyExpanded",
      name: "Stardew Valley Expanded",
      author: "FlashShifter",
      version: "1.15.6",
      category: "Expansion",
      enabled: true,
      has_conflict: false,
      has_update: true,
      description: "Large content expansion with new locations, NPCs, and events.",
    },
    {
      id: "LookupAnything",
      name: "Lookup Anything",
      author: "Pathoschild",
      version: "1.47.0",
      category: "Utility",
      enabled: true,
      has_conflict: false,
      has_update: false,
      description: "Inspect live metadata for items, NPCs, and crops.",
    },
    {
      id: "UIInfoSuite2",
      name: "UI Info Suite 2",
      author: "Annosz",
      version: "2.3.4",
      category: "Utility",
      enabled: false,
      has_conflict: false,
      has_update: false,
      description: "HUD indicators for luck, birthdays, and weather.",
    },
  ],
  themes: [
    {
      builtin: true,
      manifest: {
        schema_version: 1,
        id: "stardew-native",
        name: "星露谷主题（默认）",
        version: "3.3.0",
        author: "JunimoBox",
        description: "经典星露谷木纹与羊皮纸像素风，Rust + egui 原生极速渲染。",
        engine: "native-egui",
        tags: ["默认", "Rust 原生"],
      },
    },
    {
      builtin: true,
      manifest: {
        schema_version: 1,
        id: "minimal-shadcn",
        name: "简约主题",
        version: "3.3.0",
        author: "JunimoBox",
        description: "去除全部星露谷元素，保持相同布局，基于 React + shadcn/ui 组件构建。",
        engine: "web-bridge",
        entry: "dist/index.html",
        tags: ["简约", "React", "shadcn/ui"],
      },
    },
  ],
}

export async function fetchBridgeState(signal?: AbortSignal): Promise<{ state: BridgeStateSnapshot; live: boolean }> {
  try {
    const res = await fetch("/api/v1/state", { signal })
    if (!res.ok) throw new Error("bridge offline")
    const data = (await res.json()) as BridgeStateSnapshot
    return { state: data, live: true }
  } catch {
    return { state: FALLBACK_STATE, live: false }
  }
}

export async function postBridgeAction(payload: Record<string, unknown>, signal?: AbortSignal): Promise<boolean> {
  try {
    const res = await fetch("/api/v1/action", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
      signal,
    })
    return res.ok
  } catch {
    return false
  }
}

export async function searchWikiApi(lang: "zh" | "en", query: string): Promise<WikiSearchHit[]> {
  const res = await fetch(
    `/api/v1/wiki/search?lang=${encodeURIComponent(lang)}&q=${encodeURIComponent(query)}`
  )
  if (!res.ok) throw new Error("Wiki 搜索请求失败")
  return (await res.json()) as WikiSearchHit[]
}

export async function fetchWikiPageApi(
  lang: "zh" | "en",
  title: string,
  refresh = false
): Promise<WikiPage> {
  const res = await fetch(
    `/api/v1/wiki/page?lang=${encodeURIComponent(lang)}&title=${encodeURIComponent(title)}&refresh=${refresh ? 1 : 0}`
  )
  if (!res.ok) throw new Error("Wiki 词条加载失败")
  return (await res.json()) as WikiPage
}

export function wikiImageProxyUrl(url: string): string {
  return `/api/v1/wiki/image?url=${encodeURIComponent(url)}`
}
