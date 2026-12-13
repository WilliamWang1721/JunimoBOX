"""Browser regression for the built theme, without a game or external requests.

In the theme directory run npm ci, npm run build, then install Playwright
(python -m pip install playwright; python -m playwright install chromium).
Run python tests/browser_layout.py. Set CHROMIUM_EXECUTABLE for a preinstalled
Chromium binary, or pass --dist to check another copy of the built theme.
"""
import argparse
import json
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[1]
ORIGIN = "http://junimobox.test"
WIDTHS = (320, 390, 480, 640, 860, 1024, 1280)
VIEWS = ("首页", "MOD 库", "MOD 预设", "联机", "存档备份", "上帝编辑", "百科", "系统设置")
TABLE_ROWS = 60
WIKI = {
    "lang": "zh", "title": "铱锭", "display_title": "铱锭", "source_url": "",
    "fetched_at": 0, "from_cache": False, "infobox": None, "sections": [],
    "blocks": [{"type": "table", "headers": ["编号"],
                "rows": [[f"数据 {n}"] for n in range(1, TABLE_ROWS + 1)]}],
    "image_urls": [], "langlinks": {},
}
MEASURE = """(root) => {
  const viewport = root.querySelector('[data-radix-scroll-area-viewport]');
  const bounds = viewport.getBoundingClientRect();
  const clipped = [...viewport.querySelectorAll('button,input,a')].filter(el => {
    const rect = el.getBoundingClientRect();
    return rect.width && (rect.right > bounds.right + 1 || rect.left < bounds.left - 1);
  });
  return {width: viewport.clientWidth, scrollWidth: viewport.scrollWidth,
          buttons: clipped.map(el => (el.textContent || el.getAttribute('aria-label') || '').slice(0, 80))};
}"""


def game_state(long_text=False):
    token = "StardewNoWrap" * 16
    mod_name = token if long_text else "Testing Tools"
    return {
        "god_mode_enabled": True, "app_version": "4.3.2", "active_theme_id": "minimal-shadcn", "wiki_lang": "zh",
        "active_profile_name": token if long_text else "日常方案", "game_running": False,
        "smapi_installed": True, "game_dir": f"/game/steamapps/common/{token}/Stardew Valley",
        "portable_mode": False, "auto_switch_english_ime": False, "show_mod_profiler": False,
        "enable_debug_mode": False, "total_mods": 1, "enabled_mods": 1,
        "issue_mods": 0, "updatable_mods": 0, "mods": [{
            "id": "fixture", "name": mod_name, "author": token if long_text else "Fixture",
            "version": "1.0.0", "category": "Utility", "enabled": True,
            "has_conflict": False, "has_update": False, "description": token if long_text else "",
        }],
        "themes": [{"manifest": {
            "schema_version": 1, "id": "fixture", "name": token if long_text else "测试主题",
            "version": "1.0.0", "author": "Test", "description": token if long_text else "",
            "engine": "web-bridge", "tags": [],
        }, "builtin": False}],
    }


class Fixture:
    def __init__(self, dist, *, long_text=False):
        self.dist = dist
        self.state = game_state(long_text)
        self.actions = []
        self.action_status = 200
        self.online = True

    def route(self, request):
        path = request.request.url.removeprefix(ORIGIN).split("?", 1)[0]
        if path == "/api/v1/state":
            return request.fulfill(json=self.state) if self.online else request.fulfill(status=503)
        if path == "/api/v1/action":
            self.actions.append(json.loads(request.request.post_data))
            return request.fulfill(status=self.action_status, json={"ok": self.action_status == 200})
        if path == "/api/v1/wiki/page":
            return request.fulfill(json=WIKI)
        if path == "/api/v1/wiki/search":
            return request.fulfill(json=[])
        file = self.dist / ("index.html" if path == "/" else path.lstrip("/"))
        return request.fulfill(path=file) if file.is_file() else request.fulfill(status=404)


def open_page(browser, fixture):
    page = browser.new_page(viewport={"width": 860, "height": 550})
    page.route(f"{ORIGIN}/**", fixture.route)
    page.goto(ORIGIN)
    expect(page.get_by_text("已连接核心" if fixture.online else "预览模式", exact=True)).to_be_visible()
    return page


def check_layout(browser, dist):
    cases = 0
    for long_text in (False, True):
        page = open_page(browser, Fixture(dist, long_text=long_text))
        nav = page.get_by_role("navigation", name="主导航")
        for view in VIEWS:
            nav.get_by_role("button", name=view, exact=False).click()
            current = nav.get_by_role("button", name=view, exact=False)
            expect(current).to_have_attribute("aria-current", "page")
            if view == "百科":
                expect(page.get_by_role("table").get_by_role("row")).to_have_count(TABLE_ROWS + 1)
                expect(page.get_by_role("button", name="上一篇百科词条")).to_be_visible()
                expect(page.get_by_role("button", name="下一篇百科词条")).to_be_visible()
            for width in WIDTHS:
                page.set_viewport_size({"width": width, "height": 480})
                status = page.get_by_role("main").evaluate(MEASURE)
                assert status["width"] > 0 and status["scrollWidth"] <= status["width"] + 1, (
                    long_text, view, width, status
                )
                assert not status["buttons"], (long_text, view, width, status)
                cases += 1
            if view == "百科":
                viewport = page.get_by_role("main").locator("[data-radix-scroll-area-viewport]").first
                for width in (320, 860):
                    page.set_viewport_size({"width": width, "height": 480})
                    bounds = viewport.bounding_box()
                    assert bounds and bounds["height"] > 0
                    page.mouse.move(bounds["x"] + bounds["width"] / 2,
                                    bounds["y"] + bounds["height"] / 2)
                    start = viewport.evaluate("el => el.scrollTop")
                    page.mouse.wheel(0, 320)
                    page.wait_for_function("([el, start]) => el.scrollTop > start + 60",
                                           arg=[viewport.element_handle(), start], timeout=3000)
                nav.get_by_role("button", name="MOD 库", exact=False).click()
                expect(nav.get_by_role("button", name="MOD 库", exact=False)).to_have_attribute(
                    "aria-current", "page")
                assert viewport.evaluate("el => el.scrollTop") == 0
        page.close()
    return cases


def check_toggle(browser, dist):
    fixture = Fixture(dist)
    page = open_page(browser, fixture)
    page.get_by_role("button", name="MOD 库").click()
    switch = page.get_by_role("switch", name="启用模组：Testing Tools")
    expect(switch).to_have_attribute("aria-checked", "true")
    switch.focus()
    switch.press("Space")
    expect(switch).to_have_attribute("aria-busy", "true")
    expect(switch).to_have_attribute("aria-checked", "true")  # old snapshot is not a failure
    switch.press("Space")
    page.wait_for_timeout(550)
    assert fixture.actions == [{"action": "toggle_mod", "mod_id": "fixture"}]
    fixture.state["mods"][0]["enabled"] = False
    expect(switch).to_have_attribute("aria-checked", "false")
    expect(switch).to_have_attribute("aria-busy", "false")

    fixture.action_status = 503
    switch.press("Space")
    expect(page.get_by_text("未能提交模组状态更改，请检查桌面端连接。")).to_be_visible()
    expect(switch).to_have_attribute("aria-checked", "false")

    fixture.action_status = 200
    switch.press("Space")
    expect(page.get_by_text("未能确认模组状态，请检查桌面端后再重试。")).to_be_visible(timeout=8500)
    expect(switch).to_have_attribute("aria-checked", "false")
    assert len(fixture.actions) == 3
    page.close()

    fixture = Fixture(dist)
    fixture.online = False
    page = open_page(browser, fixture)
    page.get_by_role("button", name="MOD 库").click()
    switch = page.get_by_role("switch", name="启用模组：Content Patcher")
    expect(switch).to_have_attribute("aria-disabled", "true")
    switch.focus()
    switch.press("Space")
    expect(switch).to_have_attribute("aria-checked", "true")
    assert not fixture.actions
    page.close()


def check_wiki_language_switch(browser, dist):
    for visible in (True, False, None):
        fixture = Fixture(dist)
        if visible is not None:
            fixture.state["wiki_language_switch_visible"] = visible
        page = open_page(browser, fixture)
        page.get_by_role("navigation", name="主导航").get_by_role("button", name="百科").click()
        expect(page.get_by_role("table")).to_be_visible()
        page.set_viewport_size({"width": 320, "height": 480})
        en = page.get_by_role("button", name="切至 English")
        zh = page.get_by_role("button", name="切至 中文")
        if visible:
            en.click()
            expect(zh).to_be_visible()
            zh.click()
            expect(en).to_be_visible()
        else:
            expect(en).to_have_count(0)
            expect(zh).to_have_count(0)
        page.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", default=ROOT / "dist", type=Path)
    args = parser.parse_args()
    assert (args.dist / "index.html").is_file(), "Build the production theme before running."
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(executable_path=os.getenv("CHROMIUM_EXECUTABLE"))
        fixture = Fixture(args.dist)
        fixture.state["god_mode_enabled"] = False
        page = open_page(browser, fixture)
        nav = page.get_by_role("navigation", name="主导航")
        editor = nav.get_by_role("button", name="上帝编辑")
        expect(editor).to_have_count(0)
        fixture.state["god_mode_enabled"] = True
        editor.click(timeout=10000)
        expect(editor).to_have_attribute("aria-current", "page")
        fixture.state["god_mode_enabled"] = False
        expect(editor).to_have_count(0, timeout=10000)
        expect(nav.get_by_role("button", name="首页")).to_have_attribute("aria-current", "page")
        page.close()
        check_wiki_language_switch(browser, args.dist)
        count = check_layout(browser, args.dist)
        check_toggle(browser, args.dist)
        print(f"PASS: {count} layout cases, full Wiki table, wheel scroll, and confirmed Mod toggles.")


if __name__ == "__main__":
    main()
