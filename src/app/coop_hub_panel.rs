//! Co-op Hub 2.0 UI Panel (`src/app/coop_hub_panel.rs`):
//! - Sub-tab 1: 今日分工与献祭 (LWW CRDT shared farm tasks & bundle turn-ins)
//! - Sub-tab 2: 共享进度与面板 (multi-player save progress + shared JunimoBOX intelligence & shopping list)
//! - Sub-tab 3: 上帝模式与防作弊审计 (peer cheat/god-mode mod & JunimoBOX God Mode audit)
//! - Sub-tab 4: 固定联机档案与在线请求 (saved co-op presets, online peers, direct invite signaling)

use crate::coop_hub::{
    make_unique_id, now_ms, CoopHubMessage, CoopHubRuntime, CoopInviteRequest, FarmTaskBoard,
    InviteStatus, ModRiskLevel, PeerIntegrityReport, PeerSharedPanel, SavedCoopPeer,
    SavedCoopPreset, TaskCategory,
};
use crate::i18n;
use crate::theme::{
    format_gold_compact, pixel_badge, pixel_bold_label, pixel_button, pixel_checkbox,
    pixel_chip_button, pixel_progress_bar, stardew_card, stardew_panel, toggle_switch,
    PixelBtnStyle, BERRY_SOFT, BERRY_WARN, GOLD_COIN, HONEY_SOFT, INK_MUTED, INK_PRIMARY,
    JUNIMO_GREEN, JUNIMO_LO, JUNIMO_SOFT, PARCHMENT_CARD, PARCHMENT_DIM, PARCHMENT_INPUT,
    WOOD_MID, WOOD_OUTLINE,
};
use egui::{Color32, ComboBox, RichText, TextEdit, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoopHubTab {
    TasksAndBundles,
    SharedProgressAndPanel,
    AntiCheatAudit,
    PresetsAndInvites,
}

impl CoopHubTab {
    pub fn label(self) -> &'static str {
        match self {
            Self::TasksAndBundles => "今日分工与献祭",
            Self::SharedProgressAndPanel => "共享进度与面板",
            Self::AntiCheatAudit => "上帝模式与防作弊审计",
            Self::PresetsAndInvites => "固定联机档案与在线请求",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::TasksAndBundles,
            Self::SharedProgressAndPanel,
            Self::AntiCheatAudit,
            Self::PresetsAndInvites,
        ]
    }
}

/// UI-only state for the Co-op Hub 2.0 panel.
#[derive(Debug, Clone)]
pub struct CoopHubPanelState {
    pub active_tab: CoopHubTab,

    // Task board form & filters
    pub new_task_title: String,
    pub new_task_category: TaskCategory,
    pub new_task_assignee: String,
    pub new_task_note: String,
    pub task_category_filter: Option<TaskCategory>,
    pub hide_done_tasks: bool,

    // Shared progress & panel inspector
    pub selected_peer_id: Option<String>,
    pub shopping_quick_input: String,

    // Saved preset editor
    pub show_preset_editor: bool,
    pub preset_name: String,
    pub preset_room_name: String,
    pub preset_save_name: String,
    pub preset_transport: String,
    pub preset_session_mode: String,
    pub preset_target_addr: String,
    pub preset_mod_profile: String,
    pub preset_strict_anti_cheat: bool,
    pub preset_auto_share_panel: bool,

    // Online peers & direct invite form
    pub new_peer_nickname: String,
    pub new_peer_endpoint: String,
    pub new_peer_note: String,
    pub invite_message: String,
}

impl Default for CoopHubPanelState {
    fn default() -> Self {
        Self {
            active_tab: CoopHubTab::TasksAndBundles,
            new_task_title: String::new(),
            new_task_category: TaskCategory::DailyChore,
            new_task_assignee: String::new(),
            new_task_note: String::new(),
            task_category_filter: None,
            hide_done_tasks: false,
            selected_peer_id: None,
            shopping_quick_input: String::new(),
            show_preset_editor: false,
            preset_name: String::new(),
            preset_room_name: String::new(),
            preset_save_name: String::new(),
            preset_transport: "tailscale".into(),
            preset_session_mode: "multiplayer".into(),
            preset_target_addr: String::new(),
            preset_mod_profile: String::new(),
            preset_strict_anti_cheat: false,
            preset_auto_share_panel: true,
            new_peer_nickname: String::new(),
            new_peer_endpoint: String::new(),
            new_peer_note: String::new(),
            invite_message: "来联机星露谷啦！".into(),
        }
    }
}

/// Read-only snapshot of current JunimoApp co-op context passed into `render_coop_hub_panel`.
pub struct CoopHubRenderCtx<'a> {
    pub local_peer_id: &'a str,
    pub local_peer_name: &'a str,
    pub current_room_name: &'a str,
    pub current_save_name: &'a str,
    pub current_transport_mode: &'a str,
    pub current_join_token: &'a str,
    pub local_mod_pack_hash: &'a str,
    pub is_tunnel_connected: bool,
    pub connected_peer_names: &'a [String],
    pub local_panel: Option<&'a PeerSharedPanel>,
    pub local_integrity: Option<&'a PeerIntegrityReport>,
}

/// Side-effect actions emitted by `render_coop_hub_panel` for `JunimoApp` to execute.
#[derive(Debug, Clone)]
pub enum CoopHubUiAction {
    BroadcastMessage(CoopHubMessage),
    SendInvite {
        target_endpoint: String,
        request: CoopInviteRequest,
    },
    AcceptInvite(CoopInviteRequest),
    DeclineInvite(String),
    LaunchPreset(SavedCoopPreset),
    ToggleSharedShoppingKey(String, bool),
    PingLanPeers,
    PingPeerEndpoint(String),
    SaveStore,
    RefreshLocalAudit,
    BroadcastLocalPanelNow,
}

/// Renders the Co-op Hub 2.0 panel and returns any actions for `JunimoApp` to dispatch.
pub fn render_coop_hub_panel(
    ui: &mut Ui,
    state: &mut CoopHubPanelState,
    runtime: &mut CoopHubRuntime,
    ctx: &CoopHubRenderCtx<'_>,
) -> Vec<CoopHubUiAction> {
    let mut actions = Vec::new();

    // Always surface pending incoming online invites at the top so the player never misses a request.
    render_pending_invites_banner(ui, runtime, &mut actions);

    // Sub-tab navigation bar
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (done_cnt, total_cnt) = runtime.task_board.active_counts();
            let pending_inv = runtime.pending_incoming_count();

            for &tab in CoopHubTab::all() {
                let active = state.active_tab == tab;
                let style = if active {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                };
                let label = match tab {
                    CoopHubTab::TasksAndBundles if total_cnt > 0 => {
                        format!("{} ({done_cnt}/{total_cnt})", tab.label())
                    }
                    CoopHubTab::PresetsAndInvites if pending_inv > 0 => {
                        if crate::i18n::active_lang().is_chinese() { format!("{} ({pending_inv} 新请求)", tab.label()) } else { format!("{} ({pending_inv} new)", crate::i18n::localize_str(tab.label())) }
                    }
                    _ => tab.label().to_string(),
                };
                if pixel_chip_button(ui, &label, style).clicked() {
                    state.active_tab = tab;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ctx.is_tunnel_connected {
                    pixel_badge(ui, "✓ 加密同步通道已就绪", JUNIMO_SOFT, JUNIMO_LO);
                } else {
                    pixel_badge(ui, "离线本地编辑模式", HONEY_SOFT, INK_PRIMARY);
                }
            });
        });
    });

    ui.add_space(6.0);

    match state.active_tab {
        CoopHubTab::TasksAndBundles => {
            render_tasks_tab(ui, state, runtime, ctx, &mut actions);
        }
        CoopHubTab::SharedProgressAndPanel => {
            render_shared_panel_tab(ui, state, runtime, ctx, &mut actions);
        }
        CoopHubTab::AntiCheatAudit => {
            render_anti_cheat_tab(ui, runtime, ctx, &mut actions);
        }
        CoopHubTab::PresetsAndInvites => {
            render_presets_and_invites_tab(ui, state, runtime, ctx, &mut actions);
        }
    }

    actions
}

fn render_pending_invites_banner(
    ui: &mut Ui,
    runtime: &mut CoopHubRuntime,
    actions: &mut Vec<CoopHubUiAction>,
) {
    let pending_indices: Vec<usize> = runtime
        .incoming_invites
        .iter()
        .enumerate()
        .filter(|(_, r)| r.status == InviteStatus::Pending)
        .map(|(i, _)| i)
        .collect();

    if pending_indices.is_empty() {
        return;
    }

    for idx in pending_indices {
        let req = runtime.incoming_invites[idx].clone();
        stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_badge(ui, "收到在线联机请求", GOLD_COIN, INK_PRIMARY);
                pixel_bold_label(
                    ui,
                    &if crate::i18n::active_lang().is_chinese() { format!("{} 邀请你加入「{}」", req.from_peer_name, req.room_name) } else { format!("{} invited you to \"{}\"", req.from_peer_name, req.room_name) },
                    14.5,
                    INK_PRIMARY,
                );
                if !req.save_name.is_empty() {
                    ui.label(
                        RichText::new(format!("{}{}", crate::i18n::localize_str("存档："), req.save_name))
                            .size(12.5)
                            .color(INK_MUTED),
                    );
                }
                if !req.message.is_empty() {
                    ui.label(
                        RichText::new(format!("“{}”", req.message))
                            .size(12.5)
                            .color(INK_PRIMARY),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pixel_chip_button(ui, "婉拒", PixelBtnStyle::Red).clicked() {
                        runtime.incoming_invites[idx].status = InviteStatus::Declined;
                        actions.push(CoopHubUiAction::DeclineInvite(req.request_id.clone()));
                    }
                    if pixel_chip_button(ui, "接受并加入", PixelBtnStyle::Green).clicked() {
                        runtime.incoming_invites[idx].status = InviteStatus::Accepted;
                        actions.push(CoopHubUiAction::AcceptInvite(req.clone()));
                    }
                });
            });
        });
        ui.add_space(4.0);
    }
}

// ============================================================================
// Tab 1: 今日分工与献祭
// ============================================================================

fn render_tasks_tab(
    ui: &mut Ui,
    state: &mut CoopHubPanelState,
    runtime: &mut CoopHubRuntime,
    ctx: &CoopHubRenderCtx<'_>,
    actions: &mut Vec<CoopHubUiAction>,
) {
    // Toolbar: templates + filters + sync
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "今日分工 / 献祭分配板", 15.5, INK_PRIMARY);
            ui.add_space(6.0);
            if pixel_chip_button(ui, "+ 导入今日日常模板", PixelBtnStyle::Green).clicked() {
                let created = runtime.task_board.apply_template(
                    &FarmTaskBoard::template_daily_chores(),
                    ctx.local_peer_name,
                );
                for item in created {
                    actions.push(CoopHubUiAction::BroadcastMessage(
                        CoopHubMessage::TaskUpsert(item),
                    ));
                }
            }
            if pixel_chip_button(ui, "+ 导入社区中心冲刺模板", PixelBtnStyle::Gold).clicked() {
                let created = runtime.task_board.apply_template(
                    &FarmTaskBoard::template_community_center_rush(),
                    ctx.local_peer_name,
                );
                for item in created {
                    actions.push(CoopHubUiAction::BroadcastMessage(
                        CoopHubMessage::TaskUpsert(item),
                    ));
                }
            }
            if pixel_chip_button(ui, "全量同步给队友", PixelBtnStyle::Wood).clicked() {
                actions.push(CoopHubUiAction::BroadcastMessage(
                    CoopHubMessage::TaskBoardSync(runtime.task_board.tasks.clone()),
                ));
            }
        });

        ui.add_space(6.0);

        // Add new task row
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut state.new_task_title)
                    .desired_width(210.0)
                    .hint_text(i18n::localize_str("新增分工或献祭项（如：收集5个金星防风草）").as_ref()),
            );

            ComboBox::from_id_salt("coop_hub_new_task_cat")
                .selected_text(state.new_task_category.label())
                .width(104.0)
                .show_ui(ui, |ui| {
                    for &cat in TaskCategory::all() {
                        ui.selectable_value(&mut state.new_task_category, cat, cat.label());
                    }
                });

            ui.add(
                TextEdit::singleline(&mut state.new_task_assignee)
                    .desired_width(96.0)
                    .hint_text(i18n::localize_str("认领人(可选)").as_ref()),
            );

            ui.add(
                TextEdit::singleline(&mut state.new_task_note)
                    .desired_width(150.0)
                    .hint_text(i18n::localize_str("备注（位置/数量）").as_ref()),
            );

            let can_add = !state.new_task_title.trim().is_empty();
            if ui
                .add_enabled_ui(can_add, |ui| {
                    pixel_chip_button(ui, "添加分工", PixelBtnStyle::Green)
                })
                .inner
                .clicked()
            {
                let assignee = if state.new_task_assignee.trim().is_empty() {
                    None
                } else {
                    Some(state.new_task_assignee.clone())
                };
                let item = runtime.task_board.create_task(
                    state.new_task_title.clone(),
                    state.new_task_category,
                    assignee,
                    state.new_task_note.clone(),
                    ctx.local_peer_name,
                );
                state.new_task_title.clear();
                state.new_task_note.clear();
                actions.push(CoopHubUiAction::BroadcastMessage(
                    CoopHubMessage::TaskUpsert(item),
                ));
            }
        });

        ui.add_space(6.0);

        // Category filter chips
        ui.horizontal_wrapped(|ui| {
            let all_active = state.task_category_filter.is_none();
            if pixel_chip_button(
                ui,
                "全部",
                if all_active {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                },
            )
            .clicked()
            {
                state.task_category_filter = None;
            }
            for &cat in TaskCategory::all() {
                let active = state.task_category_filter == Some(cat);
                if pixel_chip_button(
                    ui,
                    cat.label(),
                    if active {
                        PixelBtnStyle::Gold
                    } else {
                        PixelBtnStyle::Parchment
                    },
                )
                .clicked()
                {
                    state.task_category_filter = Some(cat);
                }
            }
            ui.add_space(8.0);
            pixel_checkbox(ui, &mut state.hide_done_tasks, "隐藏已完成");
        });
    });

    ui.add_space(6.0);

    // Task list
    let visible_tasks: Vec<_> = runtime
        .task_board
        .active_tasks()
        .into_iter()
        .filter(|t| {
            state
                .task_category_filter
                .is_none_or(|cat| t.category == cat)
        })
        .filter(|t| !state.hide_done_tasks || !t.done)
        .cloned()
        .collect();

    if visible_tasks.is_empty() {
        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.label(
                RichText::new(crate::i18n::localize_str("当前没有待办分工。可以点击上方「导入今日日常模板」或「导入社区中心冲刺模板」快速开始，修改会自动经加密通道同步给所有队友。").as_ref())
                    .size(13.0)
                    .color(INK_MUTED),
            );
        });
        return;
    }

    for task in visible_tasks {
        let card_fill = if task.done {
            PARCHMENT_DIM
        } else {
            PARCHMENT_CARD
        };
        let (cat_bg, cat_fg) = category_badge_colors(task.category);
        stardew_card(ui, card_fill, WOOD_OUTLINE, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut done_flag = task.done;
                if pixel_checkbox(ui, &mut done_flag, "").changed() {
                    if let Some(updated) = runtime
                        .task_board
                        .toggle_done(&task.id, ctx.local_peer_name)
                    {
                        actions.push(CoopHubUiAction::BroadcastMessage(
                            CoopHubMessage::TaskUpsert(updated),
                        ));
                    }
                }

                pixel_badge(ui, task.category.label(), cat_bg, cat_fg);

                let title_rt = if task.done {
                    RichText::new(&task.title)
                        .size(14.5)
                        .strikethrough()
                        .color(INK_MUTED)
                } else {
                    RichText::new(&task.title)
                        .size(14.5)
                        .strong()
                        .color(INK_PRIMARY)
                };
                ui.label(title_rt);

                if let Some(ref who) = task.assignee {
                    pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("负责：{who}") } else { format!("Owner: {who}") }, JUNIMO_SOFT, JUNIMO_LO);
                } else {
                    pixel_badge(ui, "待认领", HONEY_SOFT, INK_PRIMARY);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                        if let Some((id, updated_at_ms, by)) = runtime
                            .task_board
                            .delete_task(&task.id, ctx.local_peer_name)
                        {
                            actions.push(CoopHubUiAction::BroadcastMessage(
                                CoopHubMessage::TaskDelete {
                                    id,
                                    updated_at_ms,
                                    by,
                                },
                            ));
                        }
                    }

                    let claimed_by_me = task
                        .assignee
                        .as_deref()
                        .is_some_and(|a| a == ctx.local_peer_name);
                    let claim_label = if claimed_by_me {
                        "释放认领"
                    } else {
                        "我来负责"
                    };
                    if pixel_chip_button(
                        ui,
                        claim_label,
                        if claimed_by_me {
                            PixelBtnStyle::Parchment
                        } else {
                            PixelBtnStyle::Gold
                        },
                    )
                    .clicked()
                    {
                        let next = if claimed_by_me {
                            None
                        } else {
                            Some(ctx.local_peer_name.to_string())
                        };
                        if let Some(updated) =
                            runtime
                                .task_board
                                .set_assignee(&task.id, next, ctx.local_peer_name)
                        {
                            actions.push(CoopHubUiAction::BroadcastMessage(
                                CoopHubMessage::TaskUpsert(updated),
                            ));
                        }
                    }
                });
            });

            if !task.note.is_empty() || !task.updated_by.is_empty() {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if !task.note.is_empty() {
                        ui.label(
                            RichText::new(format!("{}{}", crate::i18n::localize_str("备注："), task.note))
                                .size(12.5)
                                .color(INK_MUTED),
                        );
                    }
                    if !task.updated_by.is_empty() {
                        ui.label(
                            RichText::new(format!("{}{}", crate::i18n::localize_str("· 最近更新："), task.updated_by))
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    }
                });
            }
        });
        ui.add_space(4.0);
    }
}

fn category_badge_colors(cat: TaskCategory) -> (Color32, Color32) {
    match cat {
        TaskCategory::DailyChore => (JUNIMO_SOFT, JUNIMO_LO),
        TaskCategory::BundleTurnIn => (HONEY_SOFT, INK_PRIMARY),
        TaskCategory::SpecialOrder => (BERRY_SOFT, BERRY_WARN),
        TaskCategory::ResourceRun => (PARCHMENT_INPUT, WOOD_MID),
    }
}

// ============================================================================
// Tab 2: 共享进度与面板
// ============================================================================

fn render_shared_panel_tab(
    ui: &mut Ui,
    state: &mut CoopHubPanelState,
    runtime: &mut CoopHubRuntime,
    ctx: &CoopHubRenderCtx<'_>,
    actions: &mut Vec<CoopHubUiAction>,
) {
    // Privacy / sharing toggles
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "面板共享开关（实时经加密隧道同步）", 15.0, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pixel_chip_button(ui, "立即广播我的面板", PixelBtnStyle::Green).clicked() {
                    actions.push(CoopHubUiAction::BroadcastLocalPanelNow);
                }
            });
        });
        ui.add_space(6.0);
        let mut store_changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            store_changed |= labeled_toggle(
                ui,
                "共享玩家进度",
                &mut runtime.store.share_settings.share_player_progress,
            );
            store_changed |= labeled_toggle(
                ui,
                "共享 JunimoBOX 情报面板",
                &mut runtime.store.share_settings.share_junimobox_panel,
            );
            store_changed |= labeled_toggle(
                ui,
                "同步采购清单勾选",
                &mut runtime.store.share_settings.share_shopping_checks,
            );
            store_changed |= labeled_toggle(
                ui,
                "共享 Mod 防作弊审计",
                &mut runtime.store.share_settings.share_mod_integrity,
            );
        });
        if store_changed {
            actions.push(CoopHubUiAction::SaveStore);
            actions.push(CoopHubUiAction::BroadcastLocalPanelNow);
        }
    });

    ui.add_space(6.0);

    // Collect local + remote panels
    let mut all_panels: Vec<PeerSharedPanel> = Vec::new();
    if let Some(local) = ctx.local_panel {
        all_panels.push(local.clone());
    }
    let mut remote_keys: Vec<String> = runtime.peer_panels.keys().cloned().collect();
    remote_keys.sort();
    for k in remote_keys {
        if let Some(p) = runtime.peer_panels.get(&k) {
            if p.peer_id != ctx.local_peer_id {
                all_panels.push(p.clone());
            }
        }
    }

    // Multi-player progress overview cards
    stardew_panel(ui, |ui| {
        pixel_bold_label(
            ui,
            &if crate::i18n::active_lang().is_chinese() { format!("同一存档多玩家实时进度总览（{} 人已共享）", all_panels.len()) } else { format!("Live Co-op Progress Overview ({} shared)", all_panels.len()) },
            15.0,
            INK_PRIMARY,
        );
        ui.add_space(6.0);

        if all_panels.is_empty() {
            ui.label(
                RichText::new(crate::i18n::localize_str("尚未收到玩家进度快照。启动星露谷并开启伴生 Mod 后，这里会实时展示同房各位农夫的位置、金钱、体力、升级中工具、收集包与完美度进度。").as_ref())
                    .size(13.0)
                    .color(INK_MUTED),
            );
        } else {
            for p in &all_panels {
                let is_selected = state
                    .selected_peer_id
                    .as_deref()
                    .is_some_and(|id| id == p.peer_id);
                let border = if is_selected { GOLD_COIN } else { WOOD_OUTLINE };
                stardew_card(ui, PARCHMENT_CARD, border, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let is_me = p.peer_id == ctx.local_peer_id;
                        pixel_bold_label(
                            ui,
                            &if is_me {
                                if crate::i18n::active_lang().is_chinese() { format!("{}（本机）", p.peer_name) } else { format!("{} (Local)", p.peer_name) }
                            } else {
                                p.peer_name.clone()
                            },
                            15.0,
                            INK_PRIMARY,
                        );
                        if !p.save_name.is_empty() {
                            pixel_badge(ui, &format!("{}{}", crate::i18n::localize_str("存档："), p.save_name), PARCHMENT_INPUT, INK_MUTED);
                        }
                        if let Some(ref prog) = p.progress {
                            if !prog.season_day_label.is_empty() {
                                pixel_badge(ui, &prog.season_day_label, HONEY_SOFT, INK_PRIMARY);
                            }
                            if !prog.location.is_empty() {
                                pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("位置：{}", prog.location) } else { format!("Loc: {}", prog.location) }, JUNIMO_SOFT, JUNIMO_LO);
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pixel_chip_button(
                                ui,
                                if is_selected { "正在查看面板" } else { "查看共享面板" },
                                if is_selected {
                                    PixelBtnStyle::Gold
                                } else {
                                    PixelBtnStyle::Parchment
                                },
                            )
                            .clicked()
                            {
                                state.selected_peer_id = Some(p.peer_id.clone());
                            }
                        });
                    });

                    if let Some(ref prog) = p.progress {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.label(
                                RichText::new(if crate::i18n::active_lang().is_chinese() { format!("农夫：{}", prog.farmer_name) } else { format!("Farmer: {}", prog.farmer_name) })
                                    .size(13.0)
                                    .color(INK_PRIMARY),
                            );
                            ui.label(
                                RichText::new(if crate::i18n::active_lang().is_chinese() { format!("金钱：{}", format_gold_compact(prog.money)) } else { format!("Gold: {}", format_gold_compact(prog.money)) })
                                    .size(13.0)
                                    .strong()
                                    .color(WOOD_MID),
                            );
                            ui.label(
                                RichText::new(if crate::i18n::active_lang().is_chinese() {
                                    format!(
                                        "生命：{}/{} · 体力：{}/{}",
                                        prog.health, prog.max_health, prog.stamina, prog.max_stamina
                                    )
                                } else {
                                    format!(
                                        "HP: {}/{} · Energy: {}/{}",
                                        prog.health, prog.max_health, prog.stamina, prog.max_stamina
                                    )
                                })
                                .size(13.0)
                                .color(INK_PRIMARY),
                            );
                            if let Some(ref tool) = prog.tool_upgrading {
                                pixel_badge(
                                    ui,
                                    &if crate::i18n::active_lang().is_chinese() { format!("铁匠升级：{tool}（剩 {} 天）", prog.tool_days_left) } else { format!("Clint: {tool} ({}d left)", prog.tool_days_left) },
                                    HONEY_SOFT,
                                    INK_PRIMARY,
                                );
                            }
                        });
                        ui.add_space(3.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.label(
                                RichText::new(if crate::i18n::active_lang().is_chinese() {
                                    format!(
                                        "背包晶球：{} · 进行中任务：{} · 钓鱼：{} · 出货：{}",
                                        prog.geodes_in_bag,
                                        prog.active_orders_count,
                                        prog.fish_caught_count,
                                        prog.shipped_count
                                    )
                                } else {
                                    format!(
                                        "Geodes: {} · Orders: {} · Fish: {} · Shipped: {}",
                                        prog.geodes_in_bag,
                                        prog.active_orders_count,
                                        prog.fish_caught_count,
                                        prog.shipped_count
                                    )
                                })
                                .size(12.5)
                                .color(INK_MUTED),
                            );
                            ui.label(
                                RichText::new(if crate::i18n::active_lang().is_chinese() {
                                    format!(
                                        "献祭：{}/{} · 完美度：{:.1}%",
                                        prog.bundles_done, prog.bundles_total, prog.perfection_pct
                                    )
                                } else {
                                    format!(
                                        "Bundles: {}/{} · Perfection: {:.1}%",
                                        prog.bundles_done, prog.bundles_total, prog.perfection_pct
                                    )
                                })
                                .size(12.5)
                                .strong()
                                .color(JUNIMO_LO),
                            );
                        });
                        if prog.bundles_total > 0 {
                            ui.add_space(4.0);
                            let ratio = (prog.bundles_done as f32 / prog.bundles_total as f32)
                                .clamp(0.0, 1.0);
                            pixel_progress_bar(
                                ui,
                                ratio,
                                &if crate::i18n::active_lang().is_chinese() {
                                    format!(
                                        "社区中心献祭 {}/{} · 完美度 {:.1}%",
                                        prog.bundles_done, prog.bundles_total, prog.perfection_pct
                                    )
                                } else {
                                    format!(
                                        "Community Center {}/{} · Perfection {:.1}%",
                                        prog.bundles_done, prog.bundles_total, prog.perfection_pct
                                    )
                                },
                                JUNIMO_GREEN,
                            );
                        }
                    }
                });
                ui.add_space(4.0);
            }
        }
    });

    ui.add_space(6.0);

    // Selected peer's shared JunimoBOX intelligence panel + room-wide shared shopping list
    let inspected_panel = state
        .selected_peer_id
        .as_deref()
        .and_then(|id| all_panels.iter().find(|p| p.peer_id == id))
        .or_else(|| all_panels.first());

    if let Some(selected) = inspected_panel {
        stardew_panel(ui, |ui| {
            pixel_bold_label(
                ui,
                &if crate::i18n::active_lang().is_chinese() { format!("{} 的共享 JunimoBOX 情报面板", selected.peer_name) } else { format!("{}'s Shared JunimoBOX Intel Panel", selected.peer_name) },
                15.0,
                INK_PRIMARY,
            );
            ui.add_space(6.0);

            if let Some(ref pdata) = selected.panel {
                if let Some(ref geode) = pdata.next_rare_geode_hint {
                    stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                        ui.label(
                            RichText::new(if crate::i18n::active_lang().is_chinese() { format!("晶球预测亮点：{geode}") } else { format!("Geode Highlight: {geode}") })
                                .size(13.5)
                                .strong()
                                .color(INK_PRIMARY),
                        );
                    });
                    ui.add_space(4.0);
                }

                render_info_list_card(ui, "旅行货车 / 猪车亮点", &pdata.upcoming_cart_highlights);
                render_info_list_card(ui, "即将发生的夜间事件", &pdata.upcoming_night_events);
                render_info_list_card(ui, "当前时段可钓高价值/献祭鱼", &pdata.fish_right_now_highlights);
                render_info_list_card(ui, "作物紧急提醒", &pdata.crop_urgent_warnings);
                render_info_list_card(ui, "进行中的特别任务", &pdata.active_special_orders);
            } else {
                ui.label(
                    RichText::new(crate::i18n::localize_str("该玩家暂未共享 JunimoBOX 情报面板详情。").as_ref())
                        .size(13.0)
                        .color(INK_MUTED),
                );
            }
        });
        ui.add_space(6.0);
    }

    // Room-wide synced shopping checklist
    stardew_panel(ui, |ui| {
        pixel_bold_label(ui, "房间共享采购清单（勾选实时同步）", 15.0, INK_PRIMARY);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut state.shopping_quick_input)
                    .desired_width(240.0)
                    .hint_text(i18n::localize_str("添加要采购的种子/材料（如：80个蓝莓种子）").as_ref()),
            );
            if pixel_chip_button(ui, "+ 加入共享清单", PixelBtnStyle::Green).clicked()
                && !state.shopping_quick_input.trim().is_empty()
            {
                let key = state.shopping_quick_input.trim().to_string();
                let ts = now_ms();
                runtime.merge_shopping_check(
                    key.clone(),
                    false,
                    ctx.local_peer_name.to_string(),
                    ts,
                );
                actions.push(CoopHubUiAction::ToggleSharedShoppingKey(key.clone(), false));
                actions.push(CoopHubUiAction::BroadcastMessage(
                    CoopHubMessage::ShoppingCheckSync {
                        item_key: key,
                        checked: false,
                        by: ctx.local_peer_name.to_string(),
                        updated_at_ms: ts,
                    },
                ));
                state.shopping_quick_input.clear();
            }
        });
        ui.add_space(4.0);

        let mut keys: Vec<String> = runtime.shared_shopping_checks.keys().cloned().collect();
        keys.sort();
        if keys.is_empty() {
            ui.label(
                RichText::new(crate::i18n::localize_str("暂无共享采购条目。勾选后队友界面会同步划掉，避免重复购买。").as_ref())
                    .size(12.5)
                    .color(INK_MUTED),
            );
        } else {
            for key in keys {
                if let Some((checked, by, _)) = runtime.shared_shopping_checks.get(&key).cloned() {
                    let mut next_checked = checked;
                    ui.horizontal(|ui| {
                        if pixel_checkbox(ui, &mut next_checked, &key).changed() {
                            let ts = now_ms();
                            runtime.merge_shopping_check(
                                key.clone(),
                                next_checked,
                                ctx.local_peer_name.to_string(),
                                ts,
                            );
                            actions.push(CoopHubUiAction::ToggleSharedShoppingKey(
                                key.clone(),
                                next_checked,
                            ));
                            actions.push(CoopHubUiAction::BroadcastMessage(
                                CoopHubMessage::ShoppingCheckSync {
                                    item_key: key.clone(),
                                    checked: next_checked,
                                    by: ctx.local_peer_name.to_string(),
                                    updated_at_ms: ts,
                                },
                            ));
                        }
                        ui.label(
                            RichText::new(format!("({by})"))
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    });
                }
            }
        }
    });
}

fn render_info_list_card(ui: &mut Ui, heading: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
        pixel_bold_label(ui, heading, 13.5, INK_PRIMARY);
        ui.add_space(2.0);
        for line in items {
            ui.label(RichText::new(format!("• {line}")).size(12.5).color(INK_PRIMARY));
        }
    });
    ui.add_space(4.0);
}

fn labeled_toggle(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        if toggle_switch(ui, *value).clicked() {
            *value = !*value;
            changed = true;
        }
        ui.label(RichText::new(label).size(13.0).color(INK_PRIMARY));
    });
    changed
}

// ============================================================================
// Tab 3: 上帝模式与防作弊审计
// ============================================================================

fn render_anti_cheat_tab(
    ui: &mut Ui,
    runtime: &CoopHubRuntime,
    ctx: &CoopHubRenderCtx<'_>,
    actions: &mut Vec<CoopHubUiAction>,
) {
    let mut reports: Vec<PeerIntegrityReport> = Vec::new();
    if let Some(local) = ctx.local_integrity {
        reports.push(local.clone());
    }
    let mut remote_keys: Vec<String> = runtime.integrity_reports.keys().cloned().collect();
    remote_keys.sort();
    for k in remote_keys {
        if let Some(rep) = runtime.integrity_reports.get(&k) {
            if rep.peer_id != ctx.local_peer_id {
                reports.push(rep.clone());
            }
        }
    }

    let clean_cnt = reports
        .iter()
        .filter(|r| r.overall_level == ModRiskLevel::Clean)
        .count();
    let assist_cnt = reports
        .iter()
        .filter(|r| r.overall_level == ModRiskLevel::AssistUtility)
        .count();
    let cheat_cnt = reports
        .iter()
        .filter(|r| r.overall_level == ModRiskLevel::CheatOrGodMode)
        .count();

    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "房间上帝模式与防作弊审计", 15.5, INK_PRIMARY);
            ui.add_space(8.0);
            pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("纯净 {clean_cnt}") } else { format!("Clean {clean_cnt}") }, JUNIMO_SOFT, JUNIMO_LO);
            pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("辅助 {assist_cnt}") } else { format!("Assist {assist_cnt}") }, HONEY_SOFT, INK_PRIMARY);
            pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("上帝/作弊 {cheat_cnt}") } else { format!("God/Cheat {cheat_cnt}") }, BERRY_SOFT, BERRY_WARN);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pixel_chip_button(ui, "重新扫描并广播审计", PixelBtnStyle::Gold).clicked() {
                    actions.push(CoopHubUiAction::RefreshLocalAudit);
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(crate::i18n::localize_str("自动检测房间内每位玩家是否安装了 CJB 作弊菜单、物品生成器、TimeSpeed、无限体力、骷髅洞穴电梯等作弊/辅助 Mod，以及是否触发过 JunimoBOX 内置上帝模式。").as_ref())
                .size(12.5)
                .color(INK_MUTED),
        );
    });

    ui.add_space(6.0);

    if reports.is_empty() {
        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.label(
                RichText::new(crate::i18n::localize_str("暂无审计报告。点击右上角「重新扫描并广播审计」即可生成本机报告并与联机队友交换。").as_ref())
                    .size(13.0)
                    .color(INK_MUTED),
            );
        });
        return;
    }

    for rep in reports {
        let (badge_bg, badge_fg, border) = match rep.overall_level {
            ModRiskLevel::Clean => (JUNIMO_SOFT, JUNIMO_LO, JUNIMO_GREEN),
            ModRiskLevel::AssistUtility => (HONEY_SOFT, INK_PRIMARY, GOLD_COIN),
            ModRiskLevel::CheatOrGodMode => (BERRY_SOFT, BERRY_WARN, BERRY_WARN),
        };
        let is_me = rep.peer_id == ctx.local_peer_id;
        stardew_card(ui, PARCHMENT_CARD, border, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(
                    ui,
                    &if is_me {
                        if crate::i18n::active_lang().is_chinese() { format!("{}（本机）", rep.peer_name) } else { format!("{} (Local)", rep.peer_name) }
                    } else {
                        rep.peer_name.clone()
                    },
                    15.0,
                    INK_PRIMARY,
                );
                pixel_badge(ui, rep.overall_level.label(), badge_bg, badge_fg);
                pixel_badge(
                    ui,
                    &if crate::i18n::active_lang().is_chinese() { format!("Mod 数：{}", rep.total_mods) } else { format!("Mods: {}", rep.total_mods) },
                    PARCHMENT_INPUT,
                    INK_MUTED,
                );

                if !ctx.local_mod_pack_hash.is_empty() && !rep.mod_pack_hash.is_empty() {
                    if rep.mod_pack_hash == ctx.local_mod_pack_hash {
                        pixel_badge(ui, "✓ Mod 包哈希一致", JUNIMO_SOFT, JUNIMO_LO);
                    } else {
                        pixel_badge(
                            ui,
                            &if crate::i18n::active_lang().is_chinese() { format!("Mod 哈希不同 ({})", rep.mod_pack_hash) } else { format!("Mod Hash Mismatch ({})", rep.mod_pack_hash) },
                            HONEY_SOFT,
                            INK_PRIMARY,
                        );
                    }
                }
            });

            if rep.junimobox_god_mode_used {
                ui.add_space(4.0);
                let detail = rep
                    .god_mode_last_action
                    .as_deref()
                    .unwrap_or("已触发内置修改操作");
                pixel_badge(
                    ui,
                    &if crate::i18n::active_lang().is_chinese() {
                        format!(
                            "⚠ 本次会话使用过 JunimoBOX 上帝模式（{} 次 · 最近：{}）",
                            rep.god_mode_action_count.max(1),
                            detail
                        )
                    } else {
                        format!(
                            "⚠ JunimoBOX God Mode used this session ({}x · latest: {})",
                            rep.god_mode_action_count.max(1),
                            detail
                        )
                    },
                    BERRY_SOFT,
                    BERRY_WARN,
                );
            }

            if rep.flagged_mods.is_empty() {
                if !rep.junimobox_god_mode_used {
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(crate::i18n::localize_str("未检测到已知作弊、上帝模式或强力辅助 Mod。").as_ref())
                            .size(12.5)
                            .color(JUNIMO_LO),
                    );
                }
            } else {
                ui.add_space(4.0);
                for fm in &rep.flagged_mods {
                    let (fm_bg, fm_fg) = match fm.level {
                        ModRiskLevel::Clean => (JUNIMO_SOFT, JUNIMO_LO),
                        ModRiskLevel::AssistUtility => (HONEY_SOFT, INK_PRIMARY),
                        ModRiskLevel::CheatOrGodMode => (BERRY_SOFT, BERRY_WARN),
                    };
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, fm.level.label(), fm_bg, fm_fg);
                        ui.label(
                            RichText::new(format!("{} ({})", fm.name, fm.unique_id))
                                .size(13.0)
                                .strong()
                                .color(INK_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("— {}", fm.reason_zh))
                                .size(12.5)
                                .color(INK_MUTED),
                        );
                    });
                }
            }
        });
        ui.add_space(4.0);
    }
}

// ============================================================================
// Tab 4: 固定联机档案与在线请求
// ============================================================================

fn render_presets_and_invites_tab(
    ui: &mut Ui,
    state: &mut CoopHubPanelState,
    runtime: &mut CoopHubRuntime,
    ctx: &CoopHubRenderCtx<'_>,
    actions: &mut Vec<CoopHubUiAction>,
) {
    // Section A: Saved Co-op Presets
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "固定联机档案（一键复现房间/存档/Mod方案/默认分工）", 15.0, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn_text = if state.show_preset_editor {
                    "收起新建表单"
                } else {
                    "+ 新建固定联机档案"
                };
                if pixel_chip_button(ui, btn_text, PixelBtnStyle::Gold).clicked() {
                    state.show_preset_editor = !state.show_preset_editor;
                    if state.show_preset_editor && state.preset_room_name.is_empty() {
                        state.preset_room_name = ctx.current_room_name.to_string();
                        state.preset_save_name = ctx.current_save_name.to_string();
                        if !ctx.current_transport_mode.is_empty() {
                            state.preset_transport = ctx.current_transport_mode.to_string();
                        }
                    }
                }
            });
        });

        if state.show_preset_editor {
            ui.add_space(6.0);
            stardew_card(ui, PARCHMENT_INPUT, WOOD_MID, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut state.preset_name)
                            .desired_width(150.0)
                            .hint_text(i18n::localize_str("档案名称（如：周末四人车）").as_ref()),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.preset_room_name)
                            .desired_width(140.0)
                            .hint_text(i18n::localize_str("房间名").as_ref()),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.preset_save_name)
                            .desired_width(140.0)
                            .hint_text(i18n::localize_str("绑定存档名").as_ref()),
                    );
                    ui.add(
                        TextEdit::singleline(&mut state.preset_mod_profile)
                            .desired_width(130.0)
                            .hint_text(i18n::localize_str("Mod 方案名").as_ref()),
                    );
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ComboBox::from_id_salt("coop_preset_transport")
                        .selected_text(transport_label(&state.preset_transport))
                        .width(120.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.preset_transport, "lan".into(), i18n::localize_str("局域网直连").as_ref());
                            ui.selectable_value(&mut state.preset_transport, "p2p".into(), i18n::localize_str("P2P 打洞").as_ref());
                            ui.selectable_value(&mut state.preset_transport, "tailscale".into(), i18n::localize_str("Tailscale 组网").as_ref());
                        });
                    ComboBox::from_id_salt("coop_preset_session")
                        .selected_text(session_label(&state.preset_session_mode))
                        .width(110.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut state.preset_session_mode, "one_v_one".into(), i18n::localize_str("双人 (1v1)").as_ref());
                            ui.selectable_value(&mut state.preset_session_mode, "multiplayer".into(), i18n::localize_str("多人 (最多8人)").as_ref());
                        });
                    ui.add(
                        TextEdit::singleline(&mut state.preset_target_addr)
                            .desired_width(160.0)
                            .hint_text(i18n::localize_str("默认目标地址/好友IP(可选)").as_ref()),
                    );
                    pixel_checkbox(ui, &mut state.preset_strict_anti_cheat, "严格防作弊");
                    pixel_checkbox(ui, &mut state.preset_auto_share_panel, "自动共享面板");
                });
                ui.add_space(6.0);
                if pixel_button(ui, "保存固定联机档案", PixelBtnStyle::Green).clicked()
                    && !state.preset_name.trim().is_empty()
                {
                    let default_tasks: Vec<(String, TaskCategory)> = runtime
                        .task_board
                        .active_tasks()
                        .into_iter()
                        .take(12)
                        .map(|t| (t.title.clone(), t.category))
                        .collect();
                    runtime.store.presets.push(SavedCoopPreset {
                        id: make_unique_id("preset"),
                        name: state.preset_name.trim().to_string(),
                        room_name: state.preset_room_name.trim().to_string(),
                        save_name: state.preset_save_name.trim().to_string(),
                        transport_mode: state.preset_transport.clone(),
                        session_mode: state.preset_session_mode.clone(),
                        target_address: state.preset_target_addr.trim().to_string(),
                        mod_profile_name: state.preset_mod_profile.trim().to_string(),
                        strict_anti_cheat: state.preset_strict_anti_cheat,
                        auto_share_panel: state.preset_auto_share_panel,
                        default_tasks,
                    });
                    state.preset_name.clear();
                    state.show_preset_editor = false;
                    actions.push(CoopHubUiAction::SaveStore);
                }
            });
        }

        ui.add_space(6.0);

        if runtime.store.presets.is_empty() {
            ui.label(
                RichText::new(crate::i18n::localize_str("尚未保存固定联机档案。可将常用房间、存档、传输模式和当前分工清单打包成一个档案，下次一键开房或直连。").as_ref())
                    .size(12.5)
                    .color(INK_MUTED),
            );
        } else {
            let mut remove_preset_id: Option<String> = None;
            for preset in &runtime.store.presets {
                stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, &preset.name, 14.5, INK_PRIMARY);
                        pixel_badge(ui, transport_label(&preset.transport_mode), HONEY_SOFT, INK_PRIMARY);
                        pixel_badge(ui, session_label(&preset.session_mode), PARCHMENT_INPUT, INK_MUTED);
                        if preset.strict_anti_cheat {
                            pixel_badge(ui, "严格防作弊", BERRY_SOFT, BERRY_WARN);
                        }
                        if preset.auto_share_panel {
                            pixel_badge(ui, "自动共享面板", JUNIMO_SOFT, JUNIMO_LO);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                remove_preset_id = Some(preset.id.clone());
                            }
                            if pixel_chip_button(ui, "一键按档案启动", PixelBtnStyle::Green).clicked() {
                                actions.push(CoopHubUiAction::LaunchPreset(preset.clone()));
                            }
                        });
                    });
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() {
                            format!(
                                "房间：{} · 存档：{} · Mod 方案：{} · 预设分工 {} 项",
                                if preset.room_name.is_empty() { "-" } else { &preset.room_name },
                                if preset.save_name.is_empty() { "-" } else { &preset.save_name },
                                if preset.mod_profile_name.is_empty() { "-" } else { &preset.mod_profile_name },
                                preset.default_tasks.len()
                            )
                        } else {
                            format!(
                                "Room: {} · Save: {} · Mod Preset: {} · {} default task(s)",
                                if preset.room_name.is_empty() { "-" } else { &preset.room_name },
                                if preset.save_name.is_empty() { "-" } else { &preset.save_name },
                                if preset.mod_profile_name.is_empty() { "-" } else { &preset.mod_profile_name },
                                preset.default_tasks.len()
                            )
                        })
                        .size(12.5)
                        .color(INK_MUTED),
                    );
                });
                ui.add_space(4.0);
            }
            if let Some(rid) = remove_preset_id {
                runtime.store.presets.retain(|p| p.id != rid);
                actions.push(CoopHubUiAction::SaveStore);
            }
        }
    });

    ui.add_space(6.0);

    // Section B: Favorite Online Peers & Direct Co-op Invite Requests
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "在线 JunimoBOX 好友与直连联机请求（UDP 24650）", 15.0, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pixel_chip_button(ui, "扫描局域网在线好友", PixelBtnStyle::Gold).clicked() {
                    actions.push(CoopHubUiAction::PingLanPeers);
                }
            });
        });

        ui.add_space(6.0);

        // Add favorite peer form
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut state.new_peer_nickname)
                    .desired_width(120.0)
                    .hint_text(i18n::localize_str("好友昵称").as_ref()),
            );
            ui.add(
                TextEdit::singleline(&mut state.new_peer_endpoint)
                    .desired_width(170.0)
                    .hint_text(i18n::localize_str("局域网 / Tailscale IP").as_ref()),
            );
            ui.add(
                TextEdit::singleline(&mut state.new_peer_note)
                    .desired_width(130.0)
                    .hint_text(i18n::localize_str("备注（可选）").as_ref()),
            );
            if pixel_chip_button(ui, "+ 收藏好友", PixelBtnStyle::Green).clicked()
                && !state.new_peer_endpoint.trim().is_empty()
            {
                let ep = state.new_peer_endpoint.trim().to_string();
                let nick = if state.new_peer_nickname.trim().is_empty() {
                    ep.clone()
                } else {
                    state.new_peer_nickname.trim().to_string()
                };
                runtime.store.saved_peers.push(SavedCoopPeer {
                    id: make_unique_id("peer"),
                    nickname: nick,
                    endpoint: ep.clone(),
                    last_seen_ms: 0,
                    online: false,
                    last_room_name: None,
                    note: state.new_peer_note.trim().to_string(),
                });
                state.new_peer_nickname.clear();
                state.new_peer_endpoint.clear();
                state.new_peer_note.clear();
                actions.push(CoopHubUiAction::SaveStore);
                actions.push(CoopHubUiAction::PingPeerEndpoint(ep));
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(crate::i18n::localize_str("邀请附言：").as_ref()).size(12.5).color(INK_MUTED));
            ui.add(
                TextEdit::singleline(&mut state.invite_message)
                    .desired_width(280.0)
                    .hint_text(i18n::localize_str("发送联机请求时的附言").as_ref()),
            );
        });

        ui.add_space(6.0);

        if runtime.store.saved_peers.is_empty() {
            ui.label(
                RichText::new(crate::i18n::localize_str("暂无收藏好友。可点击「扫描局域网在线好友」或手动填写好友的 Tailscale / 局域网 IP 后直接发送联机邀请。").as_ref())
                    .size(12.5)
                    .color(INK_MUTED),
            );
        } else {
            let mut remove_peer_id: Option<String> = None;
            for peer in &runtime.store.saved_peers {
                stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if peer.online {
                            pixel_badge(ui, "● 在线", JUNIMO_SOFT, JUNIMO_LO);
                        } else {
                            pixel_badge(ui, "○ 离线/未探测", PARCHMENT_DIM, INK_MUTED);
                        }
                        pixel_bold_label(ui, &peer.nickname, 14.5, INK_PRIMARY);
                        ui.label(
                            RichText::new(&peer.endpoint)
                                .size(12.5)
                                .color(INK_MUTED),
                        );
                        if let Some(ref room) = peer.last_room_name {
                            pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("房间：{room}") } else { format!("Room: {room}") }, HONEY_SOFT, INK_PRIMARY);
                        }
                        if !peer.note.is_empty() {
                            ui.label(
                                RichText::new(format!("· {}", peer.note))
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if pixel_chip_button(ui, "移除", PixelBtnStyle::Red).clicked() {
                                remove_peer_id = Some(peer.id.clone());
                            }
                            if pixel_chip_button(ui, "发送联机请求", PixelBtnStyle::Green).clicked() {
                                let req = CoopInviteRequest {
                                    request_id: make_unique_id("inv"),
                                    from_peer_name: ctx.local_peer_name.to_string(),
                                    from_endpoint: String::new(),
                                    room_name: if ctx.current_room_name.is_empty() {
                                        if crate::i18n::active_lang().is_chinese() { format!("{} 的农场", ctx.local_peer_name) } else { format!("{}'s Farm", ctx.local_peer_name) }
                                    } else {
                                        ctx.current_room_name.to_string()
                                    },
                                    save_name: ctx.current_save_name.to_string(),
                                    transport_mode: if ctx.current_transport_mode.is_empty() {
                                        "tailscale".into()
                                    } else {
                                        ctx.current_transport_mode.to_string()
                                    },
                                    join_token: ctx.current_join_token.to_string(),
                                    mod_pack_hash: ctx.local_mod_pack_hash.to_string(),
                                    message: state.invite_message.clone(),
                                    sent_at_ms: now_ms(),
                                    status: InviteStatus::Pending,
                                };
                                runtime.outgoing_invites.insert(0, req.clone());
                                if runtime.outgoing_invites.len() > 24 {
                                    runtime.outgoing_invites.truncate(24);
                                }
                                actions.push(CoopHubUiAction::SendInvite {
                                    target_endpoint: peer.endpoint.clone(),
                                    request: req,
                                });
                            }
                            if pixel_chip_button(ui, "探测在线", PixelBtnStyle::Parchment).clicked() {
                                actions.push(CoopHubUiAction::PingPeerEndpoint(
                                    peer.endpoint.clone(),
                                ));
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
            if let Some(pid) = remove_peer_id {
                runtime.store.saved_peers.retain(|p| p.id != pid);
                actions.push(CoopHubUiAction::SaveStore);
            }
        }

        // Outgoing invites status log
        if !runtime.outgoing_invites.is_empty() {
            ui.add_space(6.0);
            pixel_bold_label(ui, "最近发出的联机请求", 13.5, INK_PRIMARY);
            ui.add_space(3.0);
            for inv in runtime.outgoing_invites.iter().take(6) {
                let (bg, fg) = match inv.status {
                    InviteStatus::Pending => (HONEY_SOFT, INK_PRIMARY),
                    InviteStatus::Accepted => (JUNIMO_SOFT, JUNIMO_LO),
                    InviteStatus::Declined => (BERRY_SOFT, BERRY_WARN),
                };
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, inv.status.label(), bg, fg);
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() {
                            format!(
                                "房间「{}」· 存档：{} · “{}”",
                                inv.room_name,
                                if inv.save_name.is_empty() { "-" } else { &inv.save_name },
                                inv.message
                            )
                        } else {
                            format!(
                                "Room \"{}\" · Save: {} · \"{}\"",
                                inv.room_name,
                                if inv.save_name.is_empty() { "-" } else { &inv.save_name },
                                inv.message
                            )
                        })
                        .size(12.5)
                        .color(INK_PRIMARY),
                    );
                });
            }
        }
    });
}

fn transport_label(mode: &str) -> &'static str {
    match mode {
        "lan" => "局域网直连",
        "p2p" => "P2P 打洞",
        "tailscale" => "Tailscale 组网",
        _ => "Tailscale 组网",
    }
}

fn session_label(mode: &str) -> &'static str {
    match mode {
        "one_v_one" => "双人 (1v1)",
        _ => "多人 (最多8人)",
    }
}
