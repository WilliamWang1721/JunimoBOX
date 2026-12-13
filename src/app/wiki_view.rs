//! Extracted view/controller submodule `wiki_view` from `src/app.rs`.

use super::*;

const WIKI_HEADER_TITLE: &str = "百科";
const WIKI_HEADER_DESCRIPTION: &str = "查阅物品、村民和地点。";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WikiHeaderAction {
    Back,
    Forward,
    SwitchLanguage,
    Refresh,
    OpenBrowser,
    Settings,
}

type WikiActionSpec = (WikiHeaderAction, &'static str, PixelBtnStyle);

fn wiki_header_actions(lang: WikiLang, back: bool, forward: bool, has_page: bool) -> Vec<WikiActionSpec> {
    use WikiHeaderAction::*;
    let mut actions = Vec::with_capacity(6);
    if back {
        actions.push((Back, "← 返回", PixelBtnStyle::Wood));
    }
    if forward {
        actions.push((Forward, "前进 →", PixelBtnStyle::Wood));
    }
    actions.push((SwitchLanguage, match lang {
        WikiLang::Zh => "切至 English",
        WikiLang::En => "切至 中文",
    }, PixelBtnStyle::Gold));
    actions.push((Refresh, "刷新", PixelBtnStyle::Parchment));
    if has_page {
        actions.push((OpenBrowser, "浏览器打开", PixelBtnStyle::Parchment));
    }
    actions.push((Settings, "百科设置 ⚙", PixelBtnStyle::Parchment));
    actions
}

fn render_wiki_header(
    ui: &mut egui::Ui,
    actions: &[WikiActionSpec],
    mut observe: impl FnMut(WikiHeaderAction, egui::Rect),
) -> Option<WikiHeaderAction> {
    let mut clicked = None;
    stardew_panel(ui, |ui| {
        const GAP: f32 = 8.0;
        const ICON: f32 = 26.0;
        const TITLE_SIZE: f32 = 19.0;
        const DESC_SIZE: f32 = 12.5;
        let width = ui.available_width().max(1.0);
        ui.set_min_width(width);
        ui.spacing_mut().item_spacing.x = GAP;
        let measure = |key: &str, size| {
            ui.painter().layout_no_wrap(
                i18n::localize_str(key).into_owned(),
                egui::FontId::proportional(size),
                INK_PRIMARY,
            ).size().x.ceil()
        };
        let title_width = measure(WIKI_HEADER_TITLE, TITLE_SIZE)
            .max(measure(WIKI_HEADER_DESCRIPTION, DESC_SIZE)) + ICON + GAP + 4.0;
        let action_widths: Vec<f32> = actions.iter().map(|(_, text, _)| {
            (measure(text, 14.0) + 18.0).min(width)
        }).collect();
        let toolbar_width = action_widths.iter().sum::<f32>()
            + GAP * actions.len().saturating_sub(1) as f32;
        // Measure the translated labels, not the English widths. When the
        // two groups no longer fit together, wrap only the action row.
        let inline = title_width + GAP * 2.0 + toolbar_width <= width;
        let render_title = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                if width >= ICON * 2.0 {
                    draw_pixel_icon(ui, PixelIcon::Scroll, ICON / 10.0);
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(RichText::new(i18n::localize_str(WIKI_HEADER_TITLE).as_ref())
                        .size(TITLE_SIZE).color(INK_PRIMARY)).truncate());
                    ui.add(egui::Label::new(RichText::new(i18n::localize_str(WIKI_HEADER_DESCRIPTION).as_ref())
                        .size(DESC_SIZE).color(INK_MUTED)).truncate());
                });
            });
        };
        let mut render_button = |ui: &mut egui::Ui, index: usize| {
            let (action, text, style) = actions[index];
            let button = pixel_button_sized(ui, text, style, Vec2::new(action_widths[index], 28.0))
                .on_hover_text(i18n::localize_str(text).as_ref());
            observe(action, button.rect);
            if button.clicked() {
                clicked = Some(action);
            }
        };
        if inline {
            ui.horizontal(|ui| {
                render_title(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for index in (0..actions.len()).rev() {
                        render_button(ui, index);
                    }
                });
            });
        } else {
            render_title(ui);
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                for index in 0..actions.len() {
                    render_button(ui, index);
                }
            });
        }
    });
    ui.add_space(6.0);
    clicked
}

impl JunimoApp {
    /// Built-in lightweight Stardew Valley Wiki reader powered purely by MediaWiki API + local cache.
    pub(super) fn render_wiki_view(&mut self, ui: &mut egui::Ui) {
        // Lazy-load default landing page on first visit to Wiki tab
        if self.wiki.current_page.is_none()
            && !self.wiki.loading_page
            && !self.wiki.webview_verifying
            && self.wiki.last_error.is_none()
        {
            let lang = self.wiki.lang;
            let initial_title = if lang == WikiLang::Zh {
                "铱锭".to_string()
            } else {
                "Iridium Bar".to_string()
            };
            self.wiki.open_page(lang, initial_title, false, true);
        }

        let actions = wiki_header_actions(
            self.wiki.lang,
            self.wiki.can_go_back(),
            self.wiki.can_go_forward(),
            self.wiki.current_page.is_some(),
        );
        match render_wiki_header(ui, &actions, |_, _| {}) {
            Some(WikiHeaderAction::Settings) => {
                self.view = ActiveView::Guide;
                self.settings_category = 4;
                self.view_switched_at = Instant::now();
            }
            Some(WikiHeaderAction::OpenBrowser) => {
                if let Some(page) = &self.wiki.current_page {
                    open_url_in_browser(&page.source_url);
                }
            }
            Some(WikiHeaderAction::SwitchLanguage) => {
                self.wiki.switch_language();
                self.config.wiki_lang = self.wiki.lang.code().to_string();
                self.config.save();
            }
            Some(WikiHeaderAction::Back) => self.wiki.go_back(),
            Some(WikiHeaderAction::Forward) => self.wiki.go_forward(),
            Some(WikiHeaderAction::Refresh) => {
                if let Some(page) = self.wiki.current_page.clone() {
                    self.wiki.open_page_in_source(&page.source_id, page.title, true, false, None);
                }
            }
            None => {}
        }

        self.render_view_first_time_guide(ui, "wiki", self.wiki.current_page.is_some());
        {
            let family = if self.config.wiki_font_preset == "mono" {
                egui::FontFamily::Monospace
            } else {
                egui::FontFamily::Proportional
            };
            let sz = self.config.wiki_font_size.clamp(11.0, 22.0);
            ui.style_mut().text_styles.insert(egui::TextStyle::Body, egui::FontId::new(sz, family));
        }

        // Row 1: Search bar + Source strip + Typography + Recent searches
        stardew_panel(ui, |ui| {
            let mut run_search = false;
            ui.horizontal(|ui| {
                let search_w = (ui.available_width() - 110.0).max(240.0);
                let search_resp = pixel_search_box(
                    ui,
                    &mut self.wiki.query,
                    "搜索百科词条",
                    search_w,
                );
                if search_resp.enabled() && search_resp.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                    && !self.wiki.query.trim().is_empty()
                {
                    run_search = true;
                }
                if pixel_button(ui, "搜索", PixelBtnStyle::Green).clicked() {
                    run_search = true;
                }
                if self.wiki.searching || self.wiki.webview_verifying {
                    junimo_spinner(ui, 22.0);
                }
            });
            if run_search {
                let q = self.wiki.query.trim().to_string();
                if !q.is_empty() {
                    self.config.wiki_recent_searches.retain(|x| x != &q);
                    self.config.wiki_recent_searches.insert(0, q.clone());
                    self.config.wiki_recent_searches.truncate(10);
                    self.config.save();
                    if self.config.wiki_display_mode == WikiDisplayMode::Selected {
                        let lang = self.wiki.lang;
                        if self.wiki.has_cached_page(lang, &q) {
                            self.wiki.search_groups.clear();
                            self.wiki.open_page(lang, q, false, true);
                        } else {
                            self.wiki.trigger_search();
                        }
                    } else {
                        self.wiki.trigger_search();
                    }
                    ui.ctx().request_repaint();
                }
            }

            // Quick Wiki Source & Network Mode strip
            ui.add_space(4.0);
            let mut quick_switch_source: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("维基源：").as_ref()).size(11.5).color(INK_MUTED));
                let agg_active = self.config.wiki_display_mode == WikiDisplayMode::Aggregate;
                if pixel_chip_button(
                    ui,
                    "全部来源",
                    if agg_active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.config.wiki_display_mode = if agg_active {
                        WikiDisplayMode::Selected
                    } else {
                        WikiDisplayMode::Aggregate
                    };
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                }
                let active_srcs = self.wiki.active_sources().to_vec();
                for src in &active_srcs {
                    let is_cur = self.wiki.active_source_id == src.id;
                    if pixel_chip_button(
                        ui,
                        &src.short_tag,
                        if is_cur { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        quick_switch_source = Some(src.id.clone());
                    }
                }
                ui.add_space(6.0);
                let net_lbl = match self.config.wiki_network_mode {
                    WikiNetworkMode::Auto => "网络: 智能直连",
                    WikiNetworkMode::Direct => "网络: 强制直连",
                    WikiNetworkMode::Proxy => "网络: 代理通道",
                };
                if pixel_chip_button(ui, net_lbl, PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_network_mode = match self.config.wiki_network_mode {
                        WikiNetworkMode::Auto => WikiNetworkMode::Direct,
                        WikiNetworkMode::Direct => WikiNetworkMode::Proxy,
                        WikiNetworkMode::Proxy => WikiNetworkMode::Auto,
                    };
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                }
            });
            if let Some(src_id) = quick_switch_source {
                let target_title = self
                    .wiki
                    .current_page
                    .as_ref()
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| "铱锭".to_string());
                self.wiki.open_page_in_source(&src_id, target_title, false, true, None);
            }

            // Curated typography settings strip (preset font, font size, letter spacing)
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("阅读排版：").as_ref()).size(11.5).color(INK_MUTED));
                for (preset, lbl) in [("default", "像素默认"), ("sans", "清晰阅读"), ("mono", "等宽字体")] {
                    let active = self.config.wiki_font_preset == preset;
                    if pixel_chip_button(ui, lbl, if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment }).clicked() {
                        self.config.wiki_font_preset = preset.to_string();
                        self.config.save();
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new(format!("字号 {:.0}", self.config.wiki_font_size)).size(11.5).color(INK_MUTED));
                if pixel_chip_button(ui, "A-", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_font_size = (self.config.wiki_font_size - 1.0).clamp(11.0, 22.0);
                    self.config.save();
                }
                if pixel_chip_button(ui, "A+", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_font_size = (self.config.wiki_font_size + 1.0).clamp(11.0, 22.0);
                    self.config.save();
                }
                ui.add_space(6.0);
                ui.label(RichText::new(format!("字距 {:.1}", self.config.wiki_letter_spacing)).size(11.5).color(INK_MUTED));
                if pixel_chip_button(ui, "-", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_letter_spacing = (self.config.wiki_letter_spacing - 0.5).clamp(0.0, 3.0);
                    self.config.save();
                }
                if pixel_chip_button(ui, "+", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_letter_spacing = (self.config.wiki_letter_spacing + 0.5).clamp(0.0, 3.0);
                    self.config.save();
                }
            });

            ui.add_space(6.0);
            let mut quick_pick: Option<String> = None;
            let mut clear_recent = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("最近搜索：").as_ref()).size(12.5).color(INK_MUTED));
                if self.config.wiki_recent_searches.is_empty() {
                    ui.label(RichText::new(i18n::localize_str("暂无搜索记录，在上方输入词条按回车即可记录").as_ref()).size(12.0).color(INK_MUTED));
                } else {
                    for term in &self.config.wiki_recent_searches {
                        if pixel_chip_button(ui, term, PixelBtnStyle::Parchment).clicked() {
                            quick_pick = Some(term.clone());
                        }
                    }
                    if pixel_chip_button(ui, "清空", PixelBtnStyle::Red).clicked() {
                        clear_recent = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let toc_lbl = if self.wiki_toc_collapsed { "展开目录 ◂" } else { "收起目录 ▸" };
                    if pixel_chip_button(ui, toc_lbl, PixelBtnStyle::Gold).clicked() {
                        self.wiki_toc_collapsed = !self.wiki_toc_collapsed;
                    }
                });
            });
            if clear_recent {
                self.config.wiki_recent_searches.clear();
                self.config.save();
            }
            if let Some(t) = quick_pick {
                self.wiki.query = t;
                self.wiki.trigger_search();
            }

            // Aggregated Search Results (merged by title, with per-source version chips)
            if !self.wiki.search_groups.is_empty() || !self.wiki.search_cf_warnings.is_empty() {
                ui.add_space(6.0);
                let groups = self.wiki.search_groups.clone();
                let cf_warns = self.wiki.search_cf_warnings.clone();
                let mut picked_variant: Option<(String, String, Vec<WikiPageVariant>)> = None;
                let mut verify_cf_search: Option<crate::wiki::CfChallengeInfo> = None;
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("聚合搜索结果（{} 个词条）", groups.len()),
                            13.5,
                            INK_PRIMARY,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "收起", PixelBtnStyle::Parchment).clicked() {
                                self.wiki.search_groups.clear();
                                self.wiki.search_cf_warnings.clear();
                            }
                        });
                    });
                    if !cf_warns.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(crate::i18n::localize_str("以下维基源触发 CF 防护：").as_ref())
                                    .size(11.5)
                                    .color(BERRY_WARN),
                            );
                            for cf in &cf_warns {
                                if pixel_chip_button(
                                    ui,
                                    &format!("WebView 验证「{}」", cf.source_name),
                                    PixelBtnStyle::Gold,
                                )
                                .clicked()
                                {
                                    verify_cf_search = Some(cf.clone());
                                }
                            }
                        });
                    }
                    ui.add_space(4.0);
                    for grp in groups.iter().take(10) {
                        let variants: Vec<WikiPageVariant> = grp
                            .variants
                            .iter()
                            .map(|v| WikiPageVariant {
                                source_id: v.source_id.clone(),
                                source_tag: v.source_tag.clone(),
                                title: v.title.clone(),
                            })
                            .collect();
                        ui.horizontal_wrapped(|ui| {
                            if pixel_chip_button(ui, &grp.display_title, PixelBtnStyle::Gold).clicked() {
                                if let Some(first) = grp.variants.first() {
                                    picked_variant = Some((
                                        first.source_id.clone(),
                                        first.title.clone(),
                                        variants.clone(),
                                    ));
                                }
                            }
                            for v in &grp.variants {
                                if pixel_chip_button(ui, &v.source_tag, PixelBtnStyle::Parchment).clicked() {
                                    picked_variant = Some((
                                        v.source_id.clone(),
                                        v.title.clone(),
                                        variants.clone(),
                                    ));
                                }
                            }
                            if let Some(snip) = grp.variants.iter().find(|v| !v.snippet.is_empty()).map(|v| &v.snippet) {
                                ui.label(RichText::new(snip).size(12.0).color(INK_MUTED));
                            }
                        });
                    }
                });
                if let Some(cf) = verify_cf_search {
                    self.wiki.start_webview_verify(cf, None, true);
                }
                if let Some((src_id, title, variants)) = picked_variant {
                    self.wiki.open_page_in_source(&src_id, title, false, true, Some(variants));
                }
            }
        });

        ui.add_space(8.0);

        // Dedicated Cloudflare 403 Native WebView Closed-Loop Verification Banner
        if let Some(cf) = self.wiki.pending_cf.clone() {
            stardew_card(ui, HONEY_SOFT, WOOD_DARK, |ui| {
                ui.horizontal(|ui| {
                    draw_pixel_icon(ui, PixelIcon::Sparkle, 2.0);
                    pixel_bold_label(
                        ui,
                        &format!("「{}」触发了 Cloudflare 人机验证（403）", cf.source_name),
                        14.5,
                        INK_PRIMARY,
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} — 点击下方拉起系统原生 WebView 完成验证，通过后将自动在 WebView 内请求 API 并回传至此渲染，同时缓存会话凭证避免重复验证。",
                        cf.detail
                    ))
                    .size(12.0)
                    .color(INK_MUTED),
                );
                ui.add_space(6.0);
                let mut do_webview = false;
                let mut do_direct_retry = false;
                let mut do_bwiki = false;
                let mut do_browser = false;
                ui.horizontal_wrapped(|ui| {
                    if self.config.wiki_webview_fallback
                        && pixel_button(
                            ui,
                            if self.wiki.webview_verifying {
                                "等待原生 WebView 验证…"
                            } else {
                                "拉起原生 WebView 验证并渲染"
                            },
                            PixelBtnStyle::Green,
                        )
                        .clicked()
                    {
                        do_webview = true;
                    }
                    if pixel_chip_button(ui, "切换强制直连重试", PixelBtnStyle::Gold).clicked() {
                        do_direct_retry = true;
                    }
                    if cf.source_id != "bwiki_zh"
                        && pixel_chip_button(ui, "改用 BWIKI 中文百科", PixelBtnStyle::Parchment).clicked()
                    {
                        do_bwiki = true;
                    }
                    if pixel_chip_button(ui, "系统浏览器打开", PixelBtnStyle::Parchment).clicked() {
                        do_browser = true;
                    }
                });
                if do_webview {
                    let cur_title = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { None } else { Some(q.to_string()) }
                        });
                    self.wiki.start_webview_verify(cf.clone(), cur_title, false);
                }
                if do_direct_retry {
                    self.config.wiki_network_mode = WikiNetworkMode::Direct;
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                    let target = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { "铱锭".to_string() } else { q.to_string() }
                        });
                    self.wiki.open_page_in_source(&cf.source_id, target, true, false, None);
                }
                if do_bwiki {
                    let target = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { "铱锭".to_string() } else { q.to_string() }
                        });
                    self.wiki.open_page_in_source("bwiki_zh", target, false, true, None);
                }
                if do_browser {
                    open_url_in_browser(&cf.page_url);
                }
            });
            ui.add_space(6.0);
        } else if let Some(err) = self.wiki.last_error.clone() {
            if let Some(sol) = match_bug_solution(&err) {
                if let Some(act) = self.render_visual_bug_solution_card(ui, &sol) {
                    self.execute_bug_fix_action(act);
                }
            } else {
                stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                    ui.label(RichText::new(err).size(13.5).color(BERRY_WARN));
                });
            }
            ui.add_space(6.0);
        }

        if let Some(note) = self.wiki.notice.clone() {
            stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                ui.label(RichText::new(note).size(13.0).color(INK_PRIMARY));
            });
            ui.add_space(6.0);
        }

        if self.wiki.loading_page || self.wiki.webview_verifying {
            stardew_panel(ui, |ui| {
                junimo_loader(
                    ui,
                    Some(if self.wiki.webview_verifying {
                        "等待原生 WebView 完成人机验证并回传数据"
                    } else {
                        "祝尼魔正在翻百科"
                    }),
                );
            });
            return;
        }

        let Some(page) = self.wiki.current_page.clone() else {
            return;
        };

        let mut nav_target: Option<String> = None;
        let mut ext_target: Option<String> = None;

        egui::ScrollArea::vertical()
            .id_salt("wiki_article_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total_w = ui.available_width().max(540.0);
                let has_sidebar = !self.wiki_toc_collapsed && (page.infobox.is_some() || !page.sections.is_empty());
                let gap = 8.0;
                let right_w = if has_sidebar {
                    (total_w * 0.30).clamp(220.0, 290.0)
                } else {
                    0.0
                };
                let left_w = if has_sidebar { total_w - gap - right_w } else { total_w };

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // Left: Main rich-text article
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            stardew_panel(ui, |ui| {
                                let mut switch_variant: Option<(String, String)> = None;
                                ui.horizontal_wrapped(|ui| {
                                    pixel_bold_label(ui, &page.display_title, 20.0, INK_PRIMARY);
                                    pixel_badge(ui, &page.source_tag, CREAM_CARD, WOOD_DARK);
                                    if page.via_webview {
                                        pixel_badge(ui, "WebView 闭环拉取", JUNIMO_SOFT, JUNIMO_LO);
                                    } else if page.from_cache {
                                        pixel_badge(ui, "本地离线缓存", JUNIMO_SOFT, JUNIMO_LO);
                                    } else {
                                        pixel_badge(ui, "实时 API 拉取", HONEY_SOFT, WOOD_DARK);
                                    }
                                });
                                if self.wiki.current_variants.len() > 1 {
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(crate::i18n::localize_str("切换维基版本：").as_ref()).size(12.0).color(INK_MUTED));
                                        for v in &self.wiki.current_variants {
                                            let is_cur = v.source_id == page.source_id;
                                            if pixel_chip_button(
                                                ui,
                                                &v.source_tag,
                                                if is_cur { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                            )
                                            .clicked()
                                                && !is_cur
                                            {
                                                switch_variant = Some((v.source_id.clone(), v.title.clone()));
                                            }
                                        }
                                    });
                                }
                                if let Some((sid, stitle)) = switch_variant {
                                    self.wiki.open_page_in_source(&sid, stitle, false, true, None);
                                }
                                ui.add_space(8.0);

                                for block in &page.blocks {
                                    match block {
                                        WikiBlock::Heading { level, text } => {
                                            ui.add_space(8.0);
                                            let sz = match level {
                                                2 => 16.5,
                                                3 => 15.0,
                                                _ => 14.0,
                                            };
                                            let heading_resp = ui.label(RichText::new(text).size(sz).strong().color(WOOD_DARK));
                                            if self.wiki_scroll_target.as_deref() == Some(text.as_str()) {
                                                heading_resp.scroll_to_me(Some(Align::TOP));
                                                self.wiki_scroll_target = None;
                                            }
                                            ui.separator();
                                        }
                                        WikiBlock::Paragraph { inlines } => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                for inl in inlines {
                                                    match inl {
                                                        WikiInline::Text { text } => {
                                                            let mut rt = RichText::new(text)
                                                                .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                .color(INK_PRIMARY);
                                                            if self.config.wiki_font_preset == "mono" {
                                                                rt = rt.monospace();
                                                            }
                                                            ui.label(rt);
                                                        }
                                                        WikiInline::Bold { text } => {
                                                            let mut rt = RichText::new(text)
                                                                .strong()
                                                                .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                .color(INK_PRIMARY);
                                                            if self.config.wiki_font_preset == "mono" {
                                                                rt = rt.monospace();
                                                            }
                                                            ui.label(rt);
                                                        }
                                                        WikiInline::Italic { text } => {
                                                            ui.label(
                                                                RichText::new(text)
                                                                    .italics()
                                                                    .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                    .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                    .color(INK_MUTED),
                                                            );
                                                        }
                                                        WikiInline::Code { text } => {
                                                            ui.label(RichText::new(text).monospace().size(13.0).color(WOOD_DARK));
                                                        }
                                                        WikiInline::Link { text, target, external } => {
                                                            let resp = ui
                                                                .add(
                                                                    egui::Label::new(
                                                                        RichText::new(text)
                                                                            .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                            .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                            .color(JUNIMO_GREEN)
                                                                            .underline(),
                                                                    )
                                                                    .sense(egui::Sense::click()),
                                                                )
                                                                .on_hover_cursor(CursorIcon::PointingHand);
                                                            if resp.clicked() {
                                                                if *external {
                                                                    ext_target = Some(target.clone());
                                                                } else {
                                                                    nav_target = Some(target.clone());
                                                                }
                                                            }
                                                        }
                                                        WikiInline::InlineImage { url, alt } => {
                                                            let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, Vec2::splat(20.0)));
                                                            match self.wiki.image_state_if_visible(url, on_screen) {
                                                                WikiImageState::Ready(tex) => {
                                                                    let sz = tex.size_vec2();
                                                                    let scale = (20.0 / sz.y.max(1.0)).min(1.0);
                                                                    ui.image((tex.id(), sz * scale));
                                                                }
                                                                WikiImageState::Loading => junimo_spinner(ui, 18.0),
                                                                WikiImageState::Failed => {
                                                                    if !alt.is_empty() {
                                                                        ui.label(RichText::new(format!("[{alt}]")).size(11.5).color(INK_MUTED));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            });
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::List { ordered, items } => {
                                            for (idx, item) in items.iter().enumerate() {
                                                ui.horizontal_wrapped(|ui| {
                                                    let bullet = if *ordered {
                                                        format!("{}.", idx + 1)
                                                    } else {
                                                        "•".to_string()
                                                    };
                                                    ui.label(RichText::new(bullet).size(13.5).color(WOOD_DARK));
                                                    for inl in item {
                                                        match inl {
                                                            WikiInline::Link { text, target, external } => {
                                                                let resp = ui
                                                                    .add(
                                                                        egui::Label::new(
                                                                            RichText::new(text)
                                                                                .size(13.5)
                                                                                .color(JUNIMO_GREEN)
                                                                                .underline(),
                                                                        )
                                                                        .sense(egui::Sense::click()),
                                                                    )
                                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                                if resp.clicked() {
                                                                    if *external {
                                                                        ext_target = Some(target.clone());
                                                                    } else {
                                                                        nav_target = Some(target.clone());
                                                                    }
                                                                }
                                                            }
                                                            WikiInline::Bold { text } => {
                                                                ui.label(RichText::new(text).strong().size(13.5).color(INK_PRIMARY));
                                                            }
                                                            WikiInline::Text { text }
                                                            | WikiInline::Italic { text }
                                                            | WikiInline::Code { text } => {
                                                                ui.label(RichText::new(text).size(13.5).color(INK_PRIMARY));
                                                            }
                                                            WikiInline::InlineImage { url, .. } => {
                                                                let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, Vec2::splat(18.0)));
                                                                match self.wiki.image_state_if_visible(url, on_screen) {
                                                                    WikiImageState::Ready(tex) => {
                                                                        let sz = tex.size_vec2();
                                                                        let scale = (18.0 / sz.y.max(1.0)).min(1.0);
                                                                        ui.image((tex.id(), sz * scale));
                                                                    }
                                                                    WikiImageState::Loading => junimo_spinner(ui, 18.0),
                                                                    WikiImageState::Failed => {}
                                                                }
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::Quote { text } => {
                                            stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                                                ui.label(RichText::new(text).italics().size(13.0).color(INK_PRIMARY));
                                            });
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::Image { url, alt, caption } => {
                                            let ph = Vec2::new(120.0, 84.0);
                                            let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, ph));
                                            let shown = match self.wiki.image_state_if_visible(url, on_screen) {
                                                WikiImageState::Ready(tex) => {
                                                    let sz = tex.size_vec2();
                                                    let max_w = (left_w - 48.0).min(360.0);
                                                    let scale = (max_w / sz.x.max(1.0)).min(1.0);
                                                    ui.image((tex.id(), sz * scale));
                                                    true
                                                }
                                                WikiImageState::Loading => {
                                                    junimo_image_placeholder(ui, ph);
                                                    true
                                                }
                                                WikiImageState::Failed => false,
                                            };
                                            if shown {
                                                if !caption.is_empty() || !alt.is_empty() {
                                                    ui.label(
                                                        RichText::new(if !caption.is_empty() { caption } else { alt })
                                                            .size(11.5)
                                                            .color(INK_MUTED),
                                                    );
                                                }
                                                ui.add_space(4.0);
                                            }
                                        }
                                        WikiBlock::Table { headers, rows } => {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                egui::ScrollArea::horizontal()
                                                    .id_salt(format!("wiki_tbl_{}", rows.len()))
                                                    .show(ui, |ui| {
                                                        egui::Grid::new(format!("wiki_grid_{}_{}", headers.len(), rows.len()))
                                                            .striped(true)
                                                            .spacing([12.0, 5.0])
                                                            .show(ui, |ui| {
                                                                if !headers.is_empty() {
                                                                    for h in headers {
                                                                        ui.label(RichText::new(h).strong().size(12.5).color(WOOD_DARK));
                                                                    }
                                                                    ui.end_row();
                                                                }
                                                                for row in rows.iter().take(25) {
                                                                    for cell in row {
                                                                        ui.label(RichText::new(cell).size(12.5).color(INK_PRIMARY));
                                                                    }
                                                                    ui.end_row();
                                                                }
                                                            });
                                                    });
                                            });
                                            ui.add_space(6.0);
                                        }
                                    }
                                }
                            });
                        },
                    );

                    // Right: Infobox + Table of Contents
                    if has_sidebar {
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                if let Some(ib) = &page.infobox {
                                    stardew_panel(ui, |ui| {
                                        if !ib.title.is_empty() {
                                            pixel_bold_label(ui, &ib.title, 15.5, INK_PRIMARY);
                                            ui.add_space(4.0);
                                        }
                                        if let Some(img_url) = &ib.image_url {
                                            match self.wiki.image_state(img_url) {
                                                WikiImageState::Ready(tex) => {
                                                    let sz = tex.size_vec2();
                                                    let scale = (96.0 / sz.x.max(sz.y).max(1.0)).min(2.0);
                                                    ui.centered_and_justified(|ui| {
                                                        ui.image((tex.id(), sz * scale));
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                                WikiImageState::Loading => {
                                                    ui.vertical_centered(|ui| {
                                                        junimo_image_placeholder(ui, Vec2::splat(96.0));
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                                WikiImageState::Failed => {}
                                            }
                                        }
                                        for row in &ib.rows {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                ui.label(RichText::new(&row.label).strong().size(12.0).color(INK_MUTED));
                                                ui.label(RichText::new(&row.value).size(12.5).color(INK_PRIMARY));
                                            });
                                            ui.add_space(4.0);
                                        }
                                    });
                                    ui.add_space(8.0);
                                }
                                if !page.sections.is_empty() {
                                    stardew_panel(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, "页面目录", 14.5, INK_PRIMARY);
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "收起 ▸", PixelBtnStyle::Parchment).clicked() {
                                                    self.wiki_toc_collapsed = true;
                                                }
                                            });
                                        });
                                        ui.add_space(4.0);
                                        for sec in &page.sections {
                                            let indent = ((sec.level.saturating_sub(2)) as f32) * 10.0;
                                            ui.horizontal(|ui| {
                                                ui.add_space(indent);
                                                let lbl = format!("{} {}", sec.number, sec.title);
                                                if ui
                                                    .add(
                                                        egui::Label::new(
                                                            RichText::new(lbl)
                                                                .size(12.5)
                                                                .color(JUNIMO_GREEN),
                                                        )
                                                        .sense(egui::Sense::click()),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    self.wiki_scroll_target = Some(sec.title.clone());
                                                }
                                            });
                                        }
                                    });
                                }
                            },
                        );
                    }
                });
            });

        if let Some(target) = nav_target {
            let lang = self.wiki.lang;
            self.wiki.open_page(lang, target, false, true);
        }
        if let Some(u) = ext_target {
            open_url_in_browser(&u);
        }
    }
}

pub(super) fn strip_md_block_prefix(line: &str) -> (&'static str, &str) {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix("#### ") {
        return ("h4", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("### ") {
        return ("h3", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("## ") {
        return ("h2", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("# ") {
        return ("h1", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("> ") {
        return ("quote", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("• ")) {
        return ("bullet", rest.trim());
    }
    if let Some(dot_idx) = t.find(". ") {
        if dot_idx > 0 && dot_idx <= 3 && t[..dot_idx].chars().all(|c| c.is_ascii_digit()) {
            return ("num", t[dot_idx + 2..].trim());
        }
    }
    ("p", t)
}

pub(super) fn is_md_divider(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

pub(super) fn extract_markdown_translatable_lines(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_code = false;
    for raw in md.lines() {
        let t = raw.trim();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || t.is_empty() || is_md_divider(t) {
            continue;
        }
        let (_, clean) = strip_md_block_prefix(t);
        if !clean.is_empty() {
            out.push(clean.to_string());
        }
    }
    out
}

pub(super) fn build_inline_rich_job(text: &str, base_size: f32, base_color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut buf = String::new();

    let flush = |job: &mut egui::text::LayoutJob, buf: &mut String, fmt: egui::TextFormat| {
        if !buf.is_empty() {
            job.append(buf, 0.0, fmt);
            buf.clear();
        }
    };

    let base_fmt = || egui::TextFormat {
        font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
        color: base_color,
        ..Default::default()
    };

    while i < n {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '`') {
                flush(&mut job, &mut buf, base_fmt());
                let code: String = chars[i + 1..end].iter().collect();
                job.append(
                    &format!(" {code} "),
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new((base_size - 1.0).max(10.5), egui::FontFamily::Monospace),
                        color: WOOD_DARK,
                        background: PARCHMENT_DIM,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        // Bold: **...**
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..n.saturating_sub(1)).find(|&j| chars[j] == '*' && chars[j + 1] == '*') {
                flush(&mut job, &mut buf, base_fmt());
                let bold_txt: String = chars[i + 2..end].iter().collect();
                job.append(
                    &bold_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(base_size + 0.5, egui::FontFamily::Proportional),
                        color: WOOD_DARK,
                        ..Default::default()
                    },
                );
                i = end + 2;
                continue;
            }
        }
        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '*') {
                flush(&mut job, &mut buf, base_fmt());
                let it_txt: String = chars[i + 1..end].iter().collect();
                job.append(
                    &it_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
                        color: INK_MUTED,
                        italics: true,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        // Markdown link: [label](url) -> render clean underlined label
        if chars[i] == '[' {
            if let Some(close_br) = (i + 1..n).find(|&j| chars[j] == ']') {
                if close_br + 1 < n && chars[close_br + 1] == '(' {
                    if let Some(close_p) = (close_br + 2..n).find(|&j| chars[j] == ')') {
                        flush(&mut job, &mut buf, base_fmt());
                        let lbl: String = chars[i + 1..close_br].iter().collect();
                        job.append(
                            &lbl,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
                                color: JUNIMO_LO,
                                underline: egui::Stroke::new(1.0_f32, JUNIMO_LO),
                                ..Default::default()
                            },
                        );
                        i = close_p + 1;
                        continue;
                    }
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut job, &mut buf, base_fmt());
    job
}

pub(super) fn render_markdown_rich_text(
    ui: &mut egui::Ui,
    md: &str,
    translator: &mut TranslateManager,
    translate_enabled: bool,
) {
    let mut in_code = false;
    let mut code_buf: Vec<String> = Vec::new();
    let mut num_idx = 0usize;

    for raw in md.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            if in_code {
                if !code_buf.is_empty() {
                    let block = code_buf.join("\n");
                    egui::Frame::new()
                        .fill(PARCHMENT_DIM)
                        .stroke(egui::Stroke::new(1.0_f32, WOOD_BORDER))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(block)
                                    .font(egui::FontId::new(11.5, egui::FontFamily::Monospace))
                                    .color(WOOD_DARK),
                            );
                        });
                    ui.add_space(4.0);
                    code_buf.clear();
                }
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push(raw.to_string());
            continue;
        }
        if trimmed.is_empty() {
            num_idx = 0;
            ui.add_space(4.0);
            continue;
        }
        if is_md_divider(trimmed) {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, WOOD_BORDER.gamma_multiply(0.45));
            ui.add_space(4.0);
            continue;
        }

        let (kind, clean) = strip_md_block_prefix(trimmed);
        let display = translator.get_or_request(clean, translate_enabled).to_string();

        match kind {
            "h1" => {
                num_idx = 0;
                ui.add_space(6.0);
                pixel_bold_label(ui, &display, 16.5, INK_PRIMARY);
                ui.add_space(2.0);
            }
            "h2" => {
                num_idx = 0;
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(4.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 1.0, JUNIMO_GREEN);
                    pixel_bold_label(ui, &display, 14.5, WOOD_DARK);
                });
                ui.add_space(2.0);
            }
            "h3" | "h4" => {
                num_idx = 0;
                ui.add_space(5.0);
                pixel_bold_label(ui, &display, 13.5, JUNIMO_LO);
                ui.add_space(1.0);
            }
            "quote" => {
                num_idx = 0;
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 0.0, GOLD_COIN);
                    ui.label(build_inline_rich_job(&display, 12.0, INK_MUTED));
                });
            }
            "bullet" => {
                num_idx = 0;
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("▸").size(12.0).color(JUNIMO_GREEN));
                    ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
                });
            }
            "num" => {
                num_idx += 1;
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{num_idx}.")).size(12.0).strong().color(WOOD_DARK));
                    ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
                });
            }
            _ => {
                num_idx = 0;
                ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
            }
        }
    }
}

#[cfg(test)]
mod wiki_header_tests {
    use super::*;

    fn painted_text(rects: &mut Vec<egui::Rect>, shape: &egui::Shape, text: &str) {
        match shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                rects.push(shape.galley.rect.translate(shape.pos.to_vec2()));
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    painted_text(rects, shape, text);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn wiki_header_separates_description_from_every_action_and_keeps_controls_clickable() {
        for locale in i18n::AppLang::all() {
            i18n::set_active_lang(locale);
            for (width, language) in [(250.0, WikiLang::En), (560.0, WikiLang::Zh), (780.0, WikiLang::Zh), (1070.0, WikiLang::En)] {
                let ctx = egui::Context::default();
                crate::theme::apply_stardew_theme(&ctx);
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 320.0));
                let actions = wiki_header_actions(language, true, true, true);
                let frame = |events| {
                    let mut controls = Vec::new();
                    let mut clicked = None;
                    let output = ctx.run(egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() }, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            clicked = render_wiki_header(ui, &actions, |action, rect| controls.push((action, rect)));
                        });
                    });
                    (controls, clicked, output)
                };
                let (controls, clicked, out) = frame(Vec::new());
                assert!(clicked.is_none());
                assert_eq!(controls.len(), actions.len());
                let mut title = Vec::new();
                let mut description = Vec::new();
                for shape in out.shapes {
                    painted_text(&mut title, &shape.shape, i18n::localize_str(WIKI_HEADER_TITLE).as_ref());
                    painted_text(&mut description, &shape.shape, i18n::localize_str(WIKI_HEADER_DESCRIPTION).as_ref());
                }
                assert_eq!(title.len(), 1, "locale {locale:?}, width {width}");
                assert_eq!(description.len(), 1, "locale {locale:?}, width {width}");
                for (index, (action, rect)) in controls.iter().enumerate() {
                    assert!(bounds.contains_rect(*rect), "{action:?}: {rect:?}, locale {locale:?}, width {width}");
                    assert!(!description[0].intersects(*rect), "{action:?} overlapped subtitle at {locale:?}, width {width}");
                    assert!(!title[0].intersects(*rect), "{action:?} overlapped title at {locale:?}, width {width}");
                    for (_, other) in &controls[index + 1..] {
                        assert!(!rect.intersects(*other), "{action:?} overlapped another action at {locale:?}, width {width}");
                    }
                }

                for action in [WikiHeaderAction::Back, WikiHeaderAction::SwitchLanguage, WikiHeaderAction::Settings] {
                    let pos = controls.iter().find(|(candidate, _)| *candidate == action).unwrap().1.center();
                    let button = |pressed| egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                    };
                    let (_, clicked, _) = frame(vec![egui::Event::PointerMoved(pos), button(true), button(false)]);
                    assert_eq!(clicked, Some(action), "locale {locale:?}, width {width}");
                }
            }
        }
    }
}
