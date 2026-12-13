import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import {
  Archive,
  ArrowLeft,
  ArrowRight,
  BookOpen,
  ExternalLink,
  FolderOpen,
  Home,
  Languages,
  Layers,
  LayoutGrid,
  List,
  Package,
  Palette,
  Play,
  RefreshCw,
  Search,
  Settings,
  Sliders,
  Users,
} from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card"
import { Input } from "@/components/ui/input"
import { Progress } from "@/components/ui/progress"
import { ScrollArea } from "@/components/ui/scroll-area"
import { Separator } from "@/components/ui/separator"
import { Switch } from "@/components/ui/switch"
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  BridgeStateSnapshot,
  FALLBACK_STATE,
  WikiInline,
  WikiPage,
  WikiSearchHit,
  fetchBridgeState,
  fetchWikiPageApi,
  postBridgeAction,
  searchWikiApi,
  wikiImageProxyUrl,
} from "@/lib/bridge"

type NavView = "home" | "mods" | "presets" | "coop" | "backup" | "editor" | "wiki" | "settings"

const QUICK_TOPICS: Record<"zh" | "en", { label: string; target: string }[]> = {
  zh: [
    { label: "农作物", target: "农作物" },
    { label: "村民", target: "村民" },
    { label: "鱼类", target: "鱼类" },
    { label: "收集包", target: "收集包" },
    { label: "姜岛", target: "姜岛" },
    { label: "铱锭", target: "铱锭" },
    { label: "模组指南", target: "模组:玩家指南/入门" },
  ],
  en: [
    { label: "Crops", target: "Crops" },
    { label: "Villagers", target: "Villagers" },
    { label: "Fish", target: "Fish" },
    { label: "Bundles", target: "Bundles" },
    { label: "Ginger Island", target: "Ginger Island" },
    { label: "Iridium Bar", target: "Iridium Bar" },
    { label: "Modding", target: "Modding:Player Guide/Getting Started" },
  ],
}

export default function App() {
  const [view, setView] = useState<NavView>("home")
  const mainViewport = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    if (mainViewport.current) mainViewport.current.scrollTop = 0
  }, [view])
  const [state, setState] = useState<BridgeStateSnapshot>(FALLBACK_STATE)
  const [live, setLive] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)

  // MOD library state
  const [modSearch, setModSearch] = useState("")
  const [modCategory, setModCategory] = useState("all")
  const [gridMode, setGridMode] = useState(true)
  const [pendingMod, setPendingMod] = useState<string | null>(null)
  const modAction = useRef({ pending: false, revision: 0 })

  // Wiki reader state (default zh, 1-click switch to en)
  const [wikiLang, setWikiLang] = useState<"zh" | "en">("zh")
  const [wikiQuery, setWikiQuery] = useState("")
  const [wikiHits, setWikiHits] = useState<WikiSearchHit[]>([])
  const [wikiPage, setWikiPage] = useState<WikiPage | null>(null)
  const [wikiLoading, setWikiLoading] = useState(false)
  const [wikiError, setWikiError] = useState<string | null>(null)
  const [wikiHistory, setWikiHistory] = useState<{ lang: "zh" | "en"; title: string }[]>([])
  const [wikiHistIdx, setWikiHistIdx] = useState(-1)
  const wikiReqIdRef = useRef(0)

  const safeExternalUrl = (url?: string) => (url && /^https?:\/\//i.test(url) ? url : undefined)

  const syncState = async () => {
    const { pending, revision } = modAction.current
    if (pending) return
    const res = await fetchBridgeState()
    if (modAction.current.pending || revision !== modAction.current.revision) return
    setState(res.state)
    setLive(res.live)
  }

  useEffect(() => {
    syncState()
    const timer = setInterval(syncState, 4000)
    return () => clearInterval(timer)
  }, [])

  const openWikiPage = async (
    lang: "zh" | "en",
    title: string,
    refresh = false,
    pushHistory = true
  ) => {
    const reqId = ++wikiReqIdRef.current
    setWikiLang(lang)
    setWikiLoading(true)
    setWikiError(null)
    try {
      const page = await fetchWikiPageApi(lang, title, refresh)
      if (reqId !== wikiReqIdRef.current) return
      setWikiPage(page)
      if (pushHistory) {
        const nextHist = [...wikiHistory.slice(0, wikiHistIdx + 1), { lang, title: page.title }]
        setWikiHistory(nextHist)
        setWikiHistIdx(nextHist.length - 1)
      }
    } catch (e) {
      if (reqId !== wikiReqIdRef.current) return
      setWikiError(e instanceof Error ? e.message : "Wiki 加载失败（请确认 Rust 核心正在运行）")
    } finally {
      if (reqId === wikiReqIdRef.current) {
        setWikiLoading(false)
      }
    }
  }

  useEffect(() => {
    if (view === "wiki" && !wikiPage && !wikiLoading && !wikiError) {
      openWikiPage(wikiLang, wikiLang === "zh" ? "铱锭" : "Iridium Bar")
    }
  }, [view])

  const handleWikiSearch = async (e?: React.FormEvent) => {
    e?.preventDefault()
    if (!wikiQuery.trim()) return
    setWikiError(null)
    try {
      const hits = await searchWikiApi(wikiLang, wikiQuery.trim())
      setWikiHits(hits)
    } catch {
      setWikiError("Wiki 搜索失败（请确认本地桥接已连接）")
    }
  }

  const handleSwitchWikiLang = () => {
    const targetLang: "zh" | "en" = wikiLang === "zh" ? "en" : "zh"
    const targetTitle =
      wikiPage?.langlinks?.[targetLang] ||
      (targetLang === "zh" ? "铱锭" : "Iridium Bar")
    postBridgeAction({ action: "set_wiki_lang", lang: targetLang })
    setWikiHits([])
    openWikiPage(targetLang, targetTitle)
  }

  const handleToggleMod = async (modId: string, enabled: boolean) => {
    if (!live || modAction.current.pending) return

    modAction.current = { pending: true, revision: modAction.current.revision + 1 }
    setPendingMod(modId)
    setNotice(null)
    const controller = new AbortController()
    const deadline = window.setTimeout(() => controller.abort(), 7000)
    try {
      const queued = await postBridgeAction({ action: "toggle_mod", mod_id: modId }, controller.signal)
      if (!queued) {
        setNotice(controller.signal.aborted
          ? "未能确认模组状态，请检查桌面端后再重试。"
          : "未能提交模组状态更改，请检查桌面端连接。")
        return
      }
      // HTTP success means the desktop queued the request, not that the profile
      // changed. Keep showing the last confirmed switch value until the next
      // authoritative snapshot matches, and never re-send a non-idempotent toggle.
      while (!controller.signal.aborted) {
        await new Promise<void>((resolve) => window.setTimeout(resolve, 400))
        const res = await fetchBridgeState(controller.signal)
        if (!res.live) continue
        setState(res.state)
        if (res.state.active_profile_name !== state.active_profile_name) {
          setNotice("当前配置方案已切换，无法确认原方案的模组状态。")
          return
        }
        if (res.state.mods.find((m) => m.id === modId)?.enabled === enabled) return
      }
      setNotice("未能确认模组状态，请检查桌面端后再重试。")
    } finally {
      window.clearTimeout(deadline)
      modAction.current.pending = false
      setPendingMod(null)
    }
  }

  const handleSelectTheme = async (themeId: string, name: string) => {
    const ok = await postBridgeAction({ action: "select_theme", theme_id: themeId })
    setNotice(
      ok
        ? `已将主题切换为「${name}」。如切换回星露谷原生主题，请直接返回 JunimoBox 原生窗口查看。`
        : `当前为独立预览模式，已在本地记录选择「${name}」。`
    )
    setTimeout(syncState, 300)
  }

  const filteredMods = useMemo(() => {
    return state.mods.filter((m) => {
      const matchCat =
        modCategory === "all" || m.category.toLowerCase() === modCategory.toLowerCase()
      const q = modSearch.trim().toLowerCase()
      const matchQ =
        !q ||
        m.name.toLowerCase().includes(q) ||
        m.author.toLowerCase().includes(q) ||
        m.description.toLowerCase().includes(q)
      return matchCat && matchQ
    })
  }, [state.mods, modCategory, modSearch])

  const navItems: { id: NavView; label: string; icon: React.ReactNode; badge?: number }[] = [
    { id: "home", label: "首页", icon: <Home className="h-4 w-4" /> },
    { id: "mods", label: "MOD 库", icon: <Package className="h-4 w-4" />, badge: state.total_mods },
    { id: "presets", label: "MOD 预设", icon: <Layers className="h-4 w-4" /> },
    { id: "coop", label: "联机", icon: <Users className="h-4 w-4" /> },
    { id: "backup", label: "存档备份", icon: <Archive className="h-4 w-4" /> },
    { id: "editor", label: "上帝编辑", icon: <Sliders className="h-4 w-4" /> },
    { id: "wiki", label: "百科", icon: <BookOpen className="h-4 w-4" /> },
    { id: "settings", label: "系统设置", icon: <Settings className="h-4 w-4" /> },
  ]

  const renderInlines = (inlines: WikiInline[]) =>
    inlines.map((inl, idx) => {
      switch (inl.kind) {
        case "text":
          return <span key={idx}>{inl.text}</span>
        case "bold":
          return (
            <strong key={idx} className="font-semibold text-foreground">
              {inl.text}
            </strong>
          )
        case "italic":
          return (
            <em key={idx} className="italic text-muted-foreground">
              {inl.text}
            </em>
          )
        case "code":
          return (
            <code key={idx} className="rounded bg-muted px-1.5 py-0.5 font-mono text-xs">
              {inl.text}
            </code>
          )
        case "link":
          return inl.external ? (
            safeExternalUrl(inl.target) ? (
              <a
                key={idx}
                href={safeExternalUrl(inl.target)}
                target="_blank"
                rel="noopener noreferrer"
                className="font-medium text-primary underline underline-offset-4"
              >
                {inl.text}
              </a>
            ) : (
              <span key={idx}>{inl.text}</span>
            )
          ) : (
            <button
              key={idx}
              type="button"
              onClick={() => openWikiPage(wikiLang, inl.target)}
              className="font-medium text-primary underline underline-offset-4 hover:opacity-80"
            >
              {inl.text}
            </button>
          )
        case "inline_image":
          return (
            <img
              key={idx}
              src={wikiImageProxyUrl(inl.url)}
              alt={inl.alt}
              className="mx-0.5 inline-block h-5 w-5 object-contain align-text-bottom"
            />
          )
      }
    })

  return (
    <div className="flex h-dvh w-full flex-col overflow-hidden bg-background text-foreground sm:flex-row">
      {/* Left Sidebar — 1:1 layout parity, pure shadcn/ui minimal chrome */}
      <aside className="flex min-h-0 w-full shrink-0 flex-col border-b bg-muted/20 sm:w-56 sm:border-b-0 sm:border-r">
        <div className="flex h-10 shrink-0 items-center justify-between px-3 sm:h-14 sm:px-4">
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            <div className="flex h-7 w-7 items-center justify-center rounded-md bg-primary text-xs font-semibold text-primary-foreground">
              JB
            </div>
            <div>
              <div className="text-sm font-semibold leading-none">JunimoBox</div>
              <div className="mt-0.5 text-[11px] text-muted-foreground">
                v{state.app_version} · 简约主题
              </div>
            </div>
          </div>
        </div>
        <Separator />

        <ScrollArea className="min-h-0 px-2 py-1 sm:flex-1 sm:px-3 sm:py-3">
          <nav aria-label="主导航" className="grid grid-cols-4 gap-1 sm:flex sm:flex-col">
            {navItems.map((item) => {
              const active = view === item.id
              return (
                <Button
                  key={item.id}
                  variant={active ? "secondary" : "ghost"}
                  aria-current={active ? "page" : undefined}
                  className="h-auto min-h-8 min-w-0 justify-center whitespace-normal px-1 py-1 text-xs font-normal sm:h-9 sm:justify-between sm:px-3 sm:text-sm"
                  onClick={() => setView(item.id)}
                >
                  <span className="flex min-w-0 items-center gap-2.5">
                    <span aria-hidden="true" className="hidden shrink-0 sm:inline-flex">{item.icon}</span>
                    <span>{item.label}</span>
                  </span>
                  {typeof item.badge === "number" && (
                    <Badge variant="outline" className="ml-auto hidden shrink-0 text-[11px] sm:inline-flex">
                      {item.badge}
                    </Badge>
                  )}
                </Button>
              )
            })}
          </nav>
        </ScrollArea>

        <Separator />
        <div className="flex shrink-0 items-center justify-between gap-2 px-3 py-1.5 sm:block sm:space-y-2 sm:p-3">
          <div className="flex items-center justify-between text-xs text-muted-foreground">
            <span className="hidden sm:inline">桥接状态</span>
            <Badge variant={live ? "default" : "secondary"}>
              {live ? "已连接核心" : "预览模式"}
            </Badge>
          </div>
          <Button
            className="sm:w-full"
            size="sm"
            onClick={() => postBridgeAction({ action: "launch_game" })}
          >
            <Play className="h-3.5 w-3.5" />
            {state.game_running ? "运行中" : "启动游戏"}
          </Button>
        </div>
      </aside>

      {/* Main Content Workspace */}
      <main className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {notice && (
          <div className="flex shrink-0 items-center justify-between gap-2 border-b bg-muted/40 px-3 py-2 text-xs text-foreground sm:px-6">
            <span role="status" className="min-w-0 [overflow-wrap:anywhere]">{notice}</span>
            <Button variant="ghost" size="sm" onClick={() => setNotice(null)}>
              关闭
            </Button>
          </div>
        )}

        <ScrollArea viewportRef={mainViewport} className="min-h-0 flex-1">
          <div className="mx-auto min-w-0 max-w-6xl space-y-5 p-3 [overflow-wrap:anywhere] sm:p-6">
            {/* VIEW 1: HOME (3:2 Bento + 4-stage pipeline + 2:3 bottom tiles) */}
            {view === "home" && (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h1 className="text-xl font-semibold tracking-tight">概览</h1>
                    <p className="text-sm text-muted-foreground">
                      当前方案：{state.active_profile_name}
                    </p>
                  </div>
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <Button variant="outline" size="sm" onClick={() => setView("wiki")}>
                      <BookOpen className="h-4 w-4" />
                      打开百科
                    </Button>
                    <Button size="sm" onClick={() => postBridgeAction({ action: "launch_game" })}>
                      <Play className="h-4 w-4" />
                      启动游戏
                    </Button>
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-4 lg:grid-cols-5">
                  <Card className="lg:col-span-3">
                    <CardHeader>
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <CardTitle className="text-base">运行状态</CardTitle>
                        <Badge variant={state.game_running ? "default" : "secondary"}>
                          {state.game_running ? "运行中" : "待机就绪"}
                        </Badge>
                      </div>
                      <CardDescription>{state.game_dir || "尚未配置游戏目录"}</CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-4">
                      <div className="flex flex-wrap gap-2">
                        <Button onClick={() => postBridgeAction({ action: "launch_game" })}>
                          <Play className="h-4 w-4" />
                          启动游戏
                        </Button>
                        <Button
                          variant="outline"
                          onClick={() => postBridgeAction({ action: "refresh_mods" })}
                        >
                          <RefreshCw className="h-4 w-4" />
                          刷新模组状态
                        </Button>
                      </div>
                    </CardContent>
                  </Card>

                  <Card className="lg:col-span-2">
                    <CardHeader>
                      <CardTitle className="text-base">已开启模组</CardTitle>
                      <CardDescription>
                        共 {state.enabled_mods} / {state.total_mods} 个处于激活状态
                      </CardDescription>
                    </CardHeader>
                    <CardContent className="space-y-2">
                      {state.mods
                        .filter((m) => m.enabled)
                        .slice(0, 4)
                        .map((m) => (
                          <div
                            key={m.id}
                            className="flex items-center justify-between rounded-md border px-3 py-1.5 text-sm"
                          >
                            <span className="min-w-0 font-medium">{m.name}</span>
                            <Badge variant="outline" className="max-w-[45%]">v{m.version}</Badge>
                          </div>
                        ))}
                    </CardContent>
                  </Card>
                </div>

                <Card>
                  <CardHeader className="pb-3">
                    <CardTitle className="text-sm font-medium">启动管线状态</CardTitle>
                  </CardHeader>
                  <CardContent className="space-y-3">
                    <Progress value={state.game_running ? 100 : state.smapi_installed ? 50 : 25} />
                    <div className="grid grid-cols-2 gap-2 text-xs text-muted-foreground lg:grid-cols-4">
                      <div>1. 环境与路径校验</div>
                      <div>2. 隔离目录映射</div>
                      <div>3. SMAPI 模组加载</div>
                      <div>4. 游戏进程就绪</div>
                    </div>
                  </CardContent>
                </Card>

                <div className="grid grid-cols-1 gap-4 lg:grid-cols-5">
                  <Card className="lg:col-span-2">
                    <CardHeader>
                      <CardTitle className="text-base">SMAPI 核心</CardTitle>
                      <CardDescription>
                        {state.smapi_installed ? "已检测到可用运行时" : "未安装 SMAPI"}
                      </CardDescription>
                    </CardHeader>
                    <CardContent>
                      <Badge variant={state.smapi_installed ? "default" : "destructive"}>
                        {state.smapi_installed ? "状态正常" : "需要安装"}
                      </Badge>
                    </CardContent>
                  </Card>
                  <Card className="lg:col-span-3">
                    <CardHeader>
                      <CardTitle className="text-base">存档与环境安全</CardTitle>
                      <CardDescription>
                        自动备份与多配置隔离已启用，所有操作与 Rust 原生核心实时同步。
                      </CardDescription>
                    </CardHeader>
                    <CardContent className="flex flex-wrap gap-2">
                      <Button variant="outline" size="sm" onClick={() => setView("backup")}>
                        查看备份策略
                      </Button>
                      <Button variant="outline" size="sm" onClick={() => setView("settings")}>
                        系统与主题设置
                      </Button>
                    </CardContent>
                  </Card>
                </div>
              </>
            )}

            {/* VIEW 2: MOD LIBRARY (3-row header + 4 KPI cards + Grid/List toggle) */}
            {view === "mods" && (
              <>
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <h1 className="text-xl font-semibold tracking-tight">MOD 库</h1>
                    <p className="text-sm text-muted-foreground">
                      当前配置方案：{state.active_profile_name}
                    </p>
                  </div>
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => postBridgeAction({ action: "refresh_mods" })}
                    >
                      <RefreshCw className="h-4 w-4" />
                      刷新列表
                    </Button>
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-4 md:grid-cols-4">
                  <Card>
                    <CardHeader className="pb-2">
                      <CardDescription>Mod 总数</CardDescription>
                      <CardTitle className="text-3xl font-bold">{state.total_mods}</CardTitle>
                    </CardHeader>
                  </Card>
                  <Card>
                    <CardHeader className="pb-2">
                      <CardDescription>已开启</CardDescription>
                      <CardTitle className="text-3xl font-bold">{state.enabled_mods}</CardTitle>
                    </CardHeader>
                  </Card>
                  <Card>
                    <CardHeader className="pb-2">
                      <CardDescription>异常 / 冲突</CardDescription>
                      <CardTitle className="text-3xl font-bold">{state.issue_mods}</CardTitle>
                    </CardHeader>
                  </Card>
                  <Card>
                    <CardHeader className="pb-2">
                      <CardDescription>可更新</CardDescription>
                      <CardTitle className="text-3xl font-bold">{state.updatable_mods}</CardTitle>
                    </CardHeader>
                  </Card>
                </div>

                <div className="flex flex-wrap items-center justify-between gap-3">
                  <Tabs value={modCategory} onValueChange={setModCategory} className="min-w-0 max-w-full">
                    <TabsList aria-label="模组类别" className="h-auto max-w-full flex-wrap justify-start">
                      <TabsTrigger value="all">全部</TabsTrigger>
                      <TabsTrigger value="expansion">大型扩展</TabsTrigger>
                      <TabsTrigger value="utility">功能便利</TabsTrigger>
                      <TabsTrigger value="framework">前置框架</TabsTrigger>
                    </TabsList>
                  </Tabs>
                  <div className="flex w-full min-w-0 items-center gap-2 sm:w-auto sm:max-w-full">
                    <div className="relative min-w-0 flex-1 sm:w-64">
                      <Search className="pointer-events-none absolute left-2.5 top-2.5 h-4 w-4 text-muted-foreground" />
                      <Input
                        value={modSearch}
                        onChange={(e) => setModSearch(e.target.value)}
                        aria-label="搜索模组名称或作者"
                        placeholder="搜索模组名称或作者…"
                        className="pl-8"
                      />
                    </div>
                    <Button
                      variant="outline"
                      size="icon"
                      className="shrink-0"
                      aria-label={gridMode ? "切换到列表视图" : "切换到网格视图"}
                      onClick={() => setGridMode((v) => !v)}
                      title="切换网格/列表视图"
                    >
                      {gridMode ? <List className="h-4 w-4" /> : <LayoutGrid className="h-4 w-4" />}
                    </Button>
                  </div>
                </div>

                <p role="status" className={pendingMod === null ? "sr-only" : "text-sm text-muted-foreground"}>
                  {pendingMod !== null && "正在等待桌面端确认模组状态…"}
                </p>
                <div
                  className={
                    gridMode ? "grid grid-cols-1 gap-3 md:grid-cols-2 lg:grid-cols-3" : "space-y-2"
                  }
                >
                  {filteredMods.map((m) => (
                    <Card key={m.id}>
                      <CardHeader className="pb-3">
                        <div className="flex items-start justify-between gap-2">
                          <div className="min-w-0">
                            <CardTitle className="text-sm">{m.name}</CardTitle>
                            <CardDescription className="mt-0.5 text-xs">
                              {m.author} · v{m.version}
                            </CardDescription>
                          </div>
                          <Switch
                            aria-label={`启用模组：${m.name}`}
                            checked={m.enabled}
                            aria-disabled={!live || pendingMod !== null}
                            aria-busy={m.id === pendingMod}
                            className="aria-disabled:cursor-not-allowed aria-disabled:opacity-60"
                            onCheckedChange={(enabled) => handleToggleMod(m.id, enabled)}
                          />
                        </div>
                      </CardHeader>
                      <CardContent className="space-y-2 pt-0">
                        <p className="line-clamp-2 text-xs text-muted-foreground">
                          {m.description || "暂无简介"}
                        </p>
                        <div className="flex flex-wrap gap-1.5">
                          <Badge variant="secondary">{m.category}</Badge>
                          {m.has_update && <Badge variant="outline">有更新</Badge>}
                          {m.has_conflict && <Badge variant="destructive">冲突/缺前置</Badge>}
                        </div>
                      </CardContent>
                    </Card>
                  ))}
                </div>
              </>
            )}

            {/* VIEW 7: BUILT-IN WIKI READER (MediaWiki API via local Rust Bridge) */}
            {view === "wiki" && (
              <>
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div>
                    <h1 className="text-xl font-semibold tracking-tight">百科</h1>
                    <p className="text-sm text-muted-foreground">
                      通过 MediaWiki API 直接抓取富文本、表格与多媒体到本地缓存（零浏览器内核）
                    </p>
                  </div>
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <Button
                      variant="outline"
                      size="sm"
                      aria-label="上一篇百科词条"
                      disabled={wikiHistIdx <= 0}
                      onClick={() => {
                        const prev = wikiHistory[wikiHistIdx - 1]
                        if (prev) {
                          setWikiHistIdx(wikiHistIdx - 1)
                          openWikiPage(prev.lang, prev.title, false, false)
                        }
                      }}
                    >
                      <ArrowLeft className="h-4 w-4" />
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      aria-label="下一篇百科词条"
                      disabled={wikiHistIdx + 1 >= wikiHistory.length}
                      onClick={() => {
                        const next = wikiHistory[wikiHistIdx + 1]
                        if (next) {
                          setWikiHistIdx(wikiHistIdx + 1)
                          openWikiPage(next.lang, next.title, false, false)
                        }
                      }}
                    >
                      <ArrowRight className="h-4 w-4" />
                    </Button>
                    <Button variant="outline" size="sm" onClick={handleSwitchWikiLang}>
                      <Languages className="h-4 w-4" />
                      {wikiLang === "zh" ? "切至 English" : "切至 中文"}
                    </Button>
                    {wikiPage && (
                      <>
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={() => openWikiPage(wikiPage.lang, wikiPage.title, true, false)}
                        >
                          <RefreshCw className="h-4 w-4" />
                          刷新
                        </Button>
                        {safeExternalUrl(wikiPage.source_url) && (
                          <Button variant="outline" size="sm" asChild>
                            <a
                              href={safeExternalUrl(wikiPage.source_url)}
                              target="_blank"
                              rel="noopener noreferrer"
                            >
                              <ExternalLink className="h-4 w-4" />
                              原文
                            </a>
                          </Button>
                        )}
                      </>
                    )}
                  </div>
                </div>

                <Card>
                  <CardContent className="space-y-3 pt-5">
                    <form onSubmit={handleWikiSearch} className="flex gap-2">
                      <div className="relative min-w-0 flex-1">
                        <Search className="pointer-events-none absolute left-2.5 top-2.5 h-4 w-4 text-muted-foreground" />
                        <Input
                          value={wikiQuery}
                          onChange={(e) => setWikiQuery(e.target.value)}
                          aria-label="搜索百科词条"
                          placeholder="搜索词条（如：铱锭、潘妮、姜岛、收集包…）"
                          className="pl-8"
                        />
                      </div>
                      <Button type="submit" className="shrink-0">搜索</Button>
                    </form>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="text-xs text-muted-foreground">常用词条：</span>
                      {QUICK_TOPICS[wikiLang].map((t) => (
                        <Button
                          key={t.target}
                          variant="secondary"
                          size="sm"
                          className="h-7 px-2.5 text-xs"
                          onClick={() => {
                            setWikiHits([])
                            openWikiPage(wikiLang, t.target)
                          }}
                        >
                          {t.label}
                        </Button>
                      ))}
                    </div>

                    {wikiHits.length > 0 && (
                      <div className="space-y-1.5 rounded-lg border p-3">
                        <div className="flex items-center justify-between text-xs text-muted-foreground">
                          <span>搜索结果（{wikiHits.length} 条）</span>
                          <Button variant="ghost" size="sm" onClick={() => setWikiHits([])}>
                            收起
                          </Button>
                        </div>
                        {wikiHits.slice(0, 8).map((h) => (
                          <div
                            key={h.title}
                            className="flex items-center justify-between gap-3 rounded-md px-2 py-1.5 hover:bg-muted"
                          >
                            <button
                              type="button"
                              className="text-left text-sm font-medium text-primary hover:underline"
                              onClick={() => {
                                setWikiHits([])
                                openWikiPage(wikiLang, h.title)
                              }}
                            >
                              {h.title}
                            </button>
                            <span className="min-w-0 truncate text-xs text-muted-foreground">
                              {h.snippet}
                            </span>
                          </div>
                        ))}
                      </div>
                    )}
                  </CardContent>
                </Card>

                {wikiError && (
                  <Card className="border-destructive/50">
                    <CardContent className="pt-5 text-sm text-destructive">{wikiError}</CardContent>
                  </Card>
                )}

                {wikiLoading && (
                  <Card>
                    <CardContent className="pt-5 text-sm text-muted-foreground">
                      正在通过 MediaWiki API 拉取词条与图片缓存…
                    </CardContent>
                  </Card>
                )}

                {wikiPage && !wikiLoading && (
                  <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
                    <Card className="lg:col-span-8">
                      <CardHeader>
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <CardTitle className="min-w-0 text-xl">{wikiPage.display_title}</CardTitle>
                          <Badge variant={wikiPage.from_cache ? "secondary" : "default"}>
                            {wikiPage.from_cache ? "本地缓存" : "实时 API"}
                          </Badge>
                        </div>
                      </CardHeader>
                      <CardContent className="space-y-4 text-sm leading-relaxed">
                        {wikiPage.blocks.map((block, idx) => {
                          switch (block.type) {
                            case "heading":
                              return (
                                <div key={idx} className="pt-2">
                                  <h2 className="text-base font-semibold tracking-tight">
                                    {block.text}
                                  </h2>
                                  <Separator className="mt-1.5" />
                                </div>
                              )
                            case "paragraph":
                              return (
                                <p key={idx} className="text-sm text-foreground/90">
                                  {renderInlines(block.inlines)}
                                </p>
                              )
                            case "list":
                              return block.ordered ? (
                                <ol key={idx} className="list-decimal space-y-1 pl-5">
                                  {block.items.map((item, j) => (
                                    <li key={j}>{renderInlines(item)}</li>
                                  ))}
                                </ol>
                              ) : (
                                <ul key={idx} className="list-disc space-y-1 pl-5">
                                  {block.items.map((item, j) => (
                                    <li key={j}>{renderInlines(item)}</li>
                                  ))}
                                </ul>
                              )
                            case "quote":
                              return (
                                <blockquote
                                  key={idx}
                                  className="border-l-2 pl-4 italic text-muted-foreground"
                                >
                                  {block.text}
                                </blockquote>
                              )
                            case "image":
                              return (
                                <figure key={idx} className="space-y-1.5">
                                  <img
                                    src={wikiImageProxyUrl(block.url)}
                                    alt={block.alt}
                                    className="max-h-72 rounded-md border object-contain"
                                  />
                                  {(block.caption || block.alt) && (
                                    <figcaption className="text-xs text-muted-foreground">
                                      {block.caption || block.alt}
                                    </figcaption>
                                  )}
                                </figure>
                              )
                            case "table":
                              return (
                                <Table key={idx}>
                                  {block.headers.length > 0 && (
                                    <TableHeader>
                                      <TableRow>
                                        {block.headers.map((h, hi) => (
                                          <TableHead key={hi}>{h}</TableHead>
                                        ))}
                                      </TableRow>
                                    </TableHeader>
                                  )}
                                  <TableBody>
                                    {block.rows.map((row, ri) => (
                                      <TableRow key={ri}>
                                        {row.map((cell, ci) => (
                                          <TableCell key={ci}>{cell}</TableCell>
                                        ))}
                                      </TableRow>
                                    ))}
                                  </TableBody>
                                </Table>
                              )
                          }
                        })}
                      </CardContent>
                    </Card>

                    <div className="space-y-4 lg:col-span-4">
                      {wikiPage.infobox && (
                        <Card>
                          <CardHeader className="pb-3">
                            <CardTitle className="text-base">
                              {wikiPage.infobox.title || wikiPage.display_title}
                            </CardTitle>
                          </CardHeader>
                          <CardContent className="space-y-3">
                            {wikiPage.infobox.image_url && (
                              <div className="flex justify-center rounded-lg border bg-muted/30 p-4">
                                <img
                                  src={wikiImageProxyUrl(wikiPage.infobox.image_url)}
                                  alt={wikiPage.display_title}
                                  className="max-h-24 object-contain"
                                />
                              </div>
                            )}
                            <div className="divide-y rounded-md border">
                              {wikiPage.infobox.rows.map((r, idx) => (
                                <div key={idx} className="grid grid-cols-3 gap-2 px-3 py-2 text-xs">
                                  <span className="font-medium text-muted-foreground">
                                    {r.label}
                                  </span>
                                  <span className="col-span-2 text-foreground">{r.value}</span>
                                </div>
                              ))}
                            </div>
                          </CardContent>
                        </Card>
                      )}

                      {wikiPage.sections.length > 0 && (
                        <Card>
                          <CardHeader className="pb-2">
                            <CardTitle className="text-sm">目录</CardTitle>
                          </CardHeader>
                          <CardContent className="space-y-1 text-xs text-muted-foreground">
                            {wikiPage.sections.map((s, idx) => (
                              <div
                                key={idx}
                                style={{ paddingLeft: `${Math.max(0, s.level - 2) * 12}px` }}
                              >
                                {s.number} {s.title}
                              </div>
                            ))}
                          </CardContent>
                        </Card>
                      )}
                    </div>
                  </div>
                )}
              </>
            )}

            {/* VIEW 8: SYSTEM SETTINGS + THEME MANAGER */}
            {view === "settings" && (
              <>
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h1 className="text-xl font-semibold tracking-tight">系统设置</h1>
                    <p className="text-sm text-muted-foreground">
                      外观主题管理 · 开放主题接入标准 · 系统行为配置
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => postBridgeAction({ action: "open_themes_dir" })}
                  >
                    <FolderOpen className="h-4 w-4" />
                    打开主题目录
                  </Button>
                </div>

                <Card>
                  <CardHeader>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex min-w-0 flex-wrap items-center gap-2">
                        <Palette className="h-4 w-4" />
                        <CardTitle className="text-base">外观与主题</CardTitle>
                      </div>
                      <Badge variant="secondary">Theme Standard v1.0</Badge>
                    </div>
                    <CardDescription>
                      软件默认使用「星露谷主题（Rust 原生）」。当前视图为系统自带「简约主题（React
                      + shadcn/ui）」，可随时在两种引擎与第三方主题包之间切换。
                    </CardDescription>
                  </CardHeader>
                  <CardContent className="space-y-3">
                    {state.themes.map((t) => {
                      const isActive = t.manifest.id === state.active_theme_id
                      return (
                        <div
                          key={t.manifest.id}
                          className="flex flex-wrap items-center justify-between gap-3 rounded-lg border p-4"
                        >
                          <div className="min-w-0 space-y-1">
                            <div className="flex min-w-0 flex-wrap items-center gap-2">
                              <span className="text-sm font-semibold">{t.manifest.name}</span>
                              <Badge variant="outline">
                                {t.manifest.engine === "native-egui"
                                  ? "Rust · egui 原生"
                                  : "React · shadcn/ui / Web"}
                              </Badge>
                              {t.builtin && <Badge variant="secondary">系统自带</Badge>}
                              {isActive && <Badge>当前主题</Badge>}
                            </div>
                            <p className="text-xs text-muted-foreground">
                              {t.manifest.description} · v{t.manifest.version} · {t.manifest.author}
                            </p>
                          </div>
                          <Button
                            size="sm"
                            variant={isActive ? "secondary" : "default"}
                            onClick={() => handleSelectTheme(t.manifest.id, t.manifest.name)}
                          >
                            {isActive ? "使用中" : "切换主题"}
                          </Button>
                        </div>
                      )
                    })}
                  </CardContent>
                </Card>

                <Card>
                  <CardHeader>
                    <CardTitle className="text-base">运行时选项</CardTitle>
                  </CardHeader>
                  <CardContent className="divide-y">
                    <div className="flex items-center justify-between py-3 text-sm">
                      <div>
                        <div className="font-medium">便携模式</div>
                        <div className="text-xs text-muted-foreground">
                          将数据目录保存在程序同级 JunimoBoxData/ 下
                        </div>
                      </div>
                      <Badge variant={state.portable_mode ? "default" : "secondary"}>
                        {state.portable_mode ? "已开启" : "本机模式"}
                      </Badge>
                    </div>
                    <div className="flex items-center justify-between py-3 text-sm">
                      <div>
                        <div className="font-medium">启动游戏自动切换英文输入法</div>
                        <div className="text-xs text-muted-foreground">
                          防止中文输入法导致快捷键失效
                        </div>
                      </div>
                      <Switch aria-label="启动游戏自动切换英文输入法" checked={state.auto_switch_english_ime} disabled />
                    </div>
                    <div className="flex items-center justify-between py-3 text-sm">
                      <div>
                        <div className="font-medium">模组性能分析（Profiler）</div>
                        <div className="text-xs text-muted-foreground">
                          实时统计模组加载与运行耗时
                        </div>
                      </div>
                      <Switch aria-label="模组性能分析" checked={state.show_mod_profiler} disabled />
                    </div>
                  </CardContent>
                </Card>
              </>
            )}

            {/* Views 3–6: Layout parity placeholders linked to Rust core */}
            {(view === "presets" ||
              view === "coop" ||
              view === "backup" ||
              view === "editor") && (
              <Card>
                <CardHeader>
                  <CardTitle className="text-base">
                    {navItems.find((n) => n.id === view)?.label}
                  </CardTitle>
                  <CardDescription>
                    该模块已由 Rust 原生核心托管，并通过本地桥接共享配置与数据目录。
                  </CardDescription>
                </CardHeader>
                <CardContent className="flex flex-wrap items-center gap-2">
                  <Button variant="outline" size="sm" onClick={() => setView("mods")}>
                    前往 MOD 库
                  </Button>
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => handleSelectTheme("stardew-native", "星露谷主题（默认）")}
                  >
                    切回 Rust 原生窗口操作
                  </Button>
                </CardContent>
              </Card>
            )}
          </div>
        </ScrollArea>
      </main>
    </div>
  )
}
