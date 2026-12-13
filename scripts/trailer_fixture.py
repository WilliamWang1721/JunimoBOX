"""One-off branch-only Linux capture harness. No game content or downloaded mods."""
from pathlib import Path
import json, os, sys, tomllib

if sys.argv[1] == 'build':
    app = Path('src/app.rs')
    text = app.read_text()
    start = text.index('        app.refresh_companion_status_and_cache();\n        if !show_onboarding')
    end = text.index('        app\n    }', start)
    # Select real views and load demo data. No custom rendering or simulated game connection.
    text = text[:start] + '''
        app.reload_mods();
        app.profiles.active_mut().name = "春日农场 · 演示".to_string();
        for m in app.mods.iter().take(6) {
            app.profiles.set_enabled_in_active(&m.dir_name, true);
        }
        app.reload_mods();
        assert!(app.config.god_mode_enabled && !app.show_onboarding && app.mods.len() >= 6);
        let page = std::env::var("TRAILER_VIEW").unwrap();
        app.view = match page.as_str() {
            "mods" => ActiveView::Mods,
            "install" => { app.show_add_mod_popup = true; ActiveView::Mods },
            "bisect" => {
                app.mods_sub_tab = 3;
                app.begin_bisect();
                assert!(app.bisect_session.is_some());
                ActiveView::Mods
            },
            "editor" => {
                app.god_fields = Some(load_save_god_fields(&stardew_saves_dir().unwrap(),"Spring_123").unwrap());
                ActiveView::Editor
            },
            "live" => ActiveView::LivePhoto,
            "coop" => ActiveView::P2p,
            "home" => ActiveView::Home,
            "backup" => ActiveView::Backup,
            _ => unreachable!(),
        };
''' + text[end:]
    app.write_text(text)
    main = Path('src/main.rs')
    text = main.read_text()
    assert '.with_inner_size([1120.0, 760.0])' in text
    main.write_text(text.replace('.with_inner_size([1120.0, 760.0])', '.with_inner_size([1600.0, 900.0])'))
elif sys.argv[1] == 'fixture':
    home = Path(os.environ['HOME'])
    profile = home / '.junimobox'
    profile.mkdir()
    version = tomllib.loads(Path('Cargo.toml').read_text())['package']['version']
    (profile / 'config.json').write_text(json.dumps(dict(
        onboarding_dismissed=True, active_theme_id='stardew-native', god_mode_enabled=True,
        last_seen_changelog_version=version, auto_check_updates=False, check_game_updates_on_start=False,
        enable_ui_sfx=False, seen_view_guides=['mods','backup','farm'], ui_lang='zh-CN')))
    for i, name in enumerate(['春日花园','农场小路','猫咪日记','温室时钟','果树物语','山谷集市','雨天小屋','海边牧场']):
        folder = profile / 'library' / f'Demo{i}'
        folder.mkdir(parents=True)
        (folder / 'manifest.json').write_text(json.dumps(dict(
            Name=name, Author='JunimoBOX 演示', Version=f'1.{i}.0', UniqueID=f'Demo.Spring{i}',
            Description='仅供界面演示的示例数据。', MinimumApiVersion='4.0.0'),ensure_ascii=False))
    save = home / '.config/StardewValley/Saves/Spring_123'
    save.mkdir(parents=True)
    player = '<name>小春</name><farmName>春日农场 · 演示</farmName><money>28540</money><totalMoneyEarned>64000</totalMoneyEarned><maxStamina>338</maxStamina><maxHealth>125</maxHealth><maxItems>24</maxItems><farmingLevel>8</farmingLevel><miningLevel>6</miningLevel><foragingLevel>5</foragingLevel><fishingLevel>4</fishingLevel><combatLevel>3</combatLevel>'
    (save / 'SaveGameInfo').write_text('<Farmer>'+player+'</Farmer>')
    (save / save.name).write_text('<SaveGame><player>'+player+'</player><dayOfMonth>12</dayOfMonth><currentSeason>spring</currentSeason><year>2</year></SaveGame>')
