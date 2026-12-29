using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using GenericModConfigMenu;
using HarmonyLib;
using Microsoft.Xna.Framework;
using Microsoft.Xna.Framework.Graphics;
using StardewModdingAPI;
using StardewModdingAPI.Events;
using StardewModdingAPI.Utilities;
using StardewValley;
using StardewValley.Buildings;
using StardewValley.Locations;
using StardewValley.Menus;
using StardewValley.Objects;
using StardewValley.SpecialOrders;
using StardewValley.TerrainFeatures;

namespace JunimoBox.Companion
{
    /// <summary>
    /// JunimoBox Unified Companion Mod (v3.6.0).
    /// Thin native SMAPI adapter: reads raw Stardew Valley API fields and executes main-thread
    /// GameLoop.UpdateTicked commands over a single local Keep-Alive HTTP gateway (127.0.0.1:24649).
    /// All heavy analytics, translations, grouping, and mtime caching run in Rust (JunimoBox).
    /// </summary>
    public sealed class ModEntry : Mod
    {
        private const int GatewayPort = 24649;
        private const string ModVersion = "4.3.5-nightly.20261229";
        private const int GatewayProtocolVersion = 2;
        private static readonly string[] SupportedCapabilities =
        {
            "health", "handshake", "state", "subscribe", "gmcm", "gmcm_live_callbacks", "terrain_reset",
            "god", "command", "screenshot", "livephoto", "quick_sleep_exit", "hud"
        };
        private static readonly int[] SkillXpThresholds = { 0, 100, 380, 770, 1300, 2150, 3300, 4800, 6900, 10000, 15000 };

        private readonly GmcmBridgeApi _gmcm = new();

        /// <summary>UniqueID of the standalone in-game config menu mod (third-party, MIT).</summary>
        private const string StandaloneMenuId = "spacechase0.GenericModConfigMenu";
        /// <summary>Written by JunimoBox next to manifest.json: sync | standalone | off.</summary>
        private const string ModeFileName = "junimo_config_mode.txt";

        /// <summary>Junimo Config mode for this session.</summary>
        private string _configMode = "off";

        // Mirror mode: Harmony prefixes copy every registration made through the standalone
        // menu's API into the Junimo Config store, keyed by the original method's metadata token.
        private static GmcmBridgeApi? s_mirrorStore;
        // Standalone mode: answers other mods' API requests for the config menu's UniqueID.
        private static GmcmBridgeApi? s_standaloneApi;
        private static FieldInfo? s_standaloneApiModField;
        private static readonly Dictionary<int, MethodInfo> s_mirrorTargets = new();
        private static readonly HashSet<string> MirroredMethodNames = new(StringComparer.Ordinal)
        {
            "Register", "Unregister", "AddSectionTitle", "AddSubHeader", "AddParagraph", "AddBoolOption", "AddNumberOption",
            "AddTextOption", "AddKeybind", "AddKeybindList", "AddPage", "OnFieldChanged", "SetTitleScreenOnlyForNextOptions"
        };
        private readonly ConcurrentQueue<Action> _mainThreadQueue = new();

        private HttpListener? _listener;
        private Thread? _serverThread;
        private Thread? _pushThread;
        private readonly AutoResetEvent _pushSignal = new(false);
        private readonly HttpClient _pushClient = new() { Timeout = TimeSpan.FromMilliseconds(280) };

        private volatile bool _running;
        private volatile bool _snapshotDirty = true;
        private volatile bool _hudEnabled; // F7 is opt-in for each game process.
        private volatile bool _timeFrozen;
        private bool? _savedPauseWhenUnfocused;
        private bool _pendingSleepAfterWarp;
        private int _sleepWarpTimeoutTicks;
        private bool _exitAfterSave;
        private int _exitCountdownTicks;
        private bool _sleepStarted;
        private int _freeTicksAfterSleep;
        private int _frozenTimeOfDay = 600;
        private string? _pushUrl;

        // God-Mode session audit tracking
        private readonly object _godAuditLock = new();
        private int _godModeActionCount;
        private string _godModeLastAction = "";
        private string _godModeLastUtc = "";

        // Lock-free atomic snapshot envelope (prevents Seq/Bytes tearing across threads)
        private sealed class SnapshotEnvelope
        {
            public readonly long Seq;
            public readonly byte[] Bytes;
            public SnapshotEnvelope(long seq, byte[] bytes) { Seq = seq; Bytes = bytes; }
        }
        private long _snapshotSeq;
        private SnapshotEnvelope _snapshot = new(0, Encoding.UTF8.GetBytes("{\"isLoaded\":false}"));
        private int _ticksSinceLastSnapshot;

        // Pre-formatted zero-allocation HUD lines (updated only when snapshot changes)
        private volatile string _hudLine1 = "JunimoBox";
        private volatile string _hudLine2 = "";

        // Live Photo capture state machine (countdown + multi-mode ring/post capture)
        private readonly object _lpLock = new();
        private volatile bool _lpEnabled = true;
        private SButton _lpHotkey = SButton.F8;
        private float _lpCountdownSec = 3.0f;
        private float _lpDurationSec = 3.0f;
        private int _lpFps = 15;
        private string _lpMode = "start_after_countdown";
        private bool _lpHideHud = true;

        private string _lpPhase = "idle"; // idle | countdown | recording | saving | ready | error
        private DateTime _lpLastHotkeyPressUtc = DateTime.MinValue;
        private const double LpDoubleTapWindowMs = 450.0;
        private DateTime _lpCountdownEndUtc;
        private int _lpCountdownTotalMs;
        private DateTime _lpRecStartUtc;
        private int _lpRecTotalMs;
        private int _lpTickStride = 4;
        private int _lpTickAcc;
        private volatile bool _lpCaptureThisFrame;
        private int _lpMaxFrames = 45;
        private readonly Queue<byte[]> _lpFrameQueue = new();
        private Color[]? _lpColorBuf;
        private int _lpCapW;
        private int _lpCapH;
        private LivePhotoReadyJobDto? _lpReadyJob;
        private readonly LivePhotoSavedTokens _lpSavedTokens = new();
        // Main-thread drawing and notification consumption only.
        private DateTime _lpSavedUntilUtc;
        private bool _lpSavedKeyFrameOnly;
        private string? _lpLastError;

        private static readonly JsonSerializerOptions JsonOpts = new()
        {
            PropertyNameCaseInsensitive = true,
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase
        };

        public override void Entry(IModHelper helper)
        {
            helper.Events.GameLoop.UpdateTicked += OnUpdateTicked;
            helper.Events.GameLoop.OneSecondUpdateTicked += OnOneSecondUpdateTicked;
            helper.Events.GameLoop.SaveLoaded += (_, _) => { _timeFrozen = false; _pendingSleepAfterWarp = false; _exitAfterSave = false; _sleepStarted = false; _exitCountdownTicks = 0; ResetGodModeAudit(); ResetLivePhotoSavedNotice(); MarkDirty(immediate: true); };
            helper.Events.GameLoop.DayStarted += (_, _) => MarkDirty(immediate: true);
            helper.Events.GameLoop.TimeChanged += (_, _) => MarkDirty(immediate: true);
            helper.Events.GameLoop.Saved += (_, _) =>
            {
                MarkDirty(immediate: true);
                // Only the save that ends the night we started counts; another mod saving while
                // we're still warping home must not close the game.
                if (_exitAfterSave && _sleepStarted)
                {
                    _exitAfterSave = false;
                    _sleepStarted = false;
                    _exitCountdownTicks = 20;
                    Monitor.Log("JunimoBox: Save completed, exiting Stardew Valley cleanly.", LogLevel.Info);
                }
            };
            helper.Events.GameLoop.ReturnedToTitle += (_, _) => { _timeFrozen = false; _pendingSleepAfterWarp = false; _exitAfterSave = false; _sleepStarted = false; _exitCountdownTicks = 0; ResetGodModeAudit(); ResetLivePhotoSavedNotice(); lock (_lpLock) { CancelLivePhotoLocked(); } MarkDirty(immediate: true); };
            helper.Events.Player.InventoryChanged += (_, _) => MarkDirty(immediate: false);
            helper.Events.Input.ButtonPressed += OnButtonPressed;
            helper.Events.Display.RenderedWorld += OnRenderedWorld;
            helper.Events.Display.RenderedHud += OnRenderedHud;

            _configMode = ReadConfigMode(helper);
            if (_configMode == "sync")
            {
                _gmcm.LocateMenu = () => AccessTools.TypeByName("GenericModConfigMenu.Mod");
                _gmcm.Warn = msg => Monitor.Log(msg, LogLevel.Warn);
                InstallMirror();
            }
            else if (_configMode == "standalone")
                InstallStandaloneApi();

            StartGateway();
            Monitor.Log($"JunimoBox Companion v{ModVersion} unified gateway active on http://127.0.0.1:{GatewayPort} (Junimo Config: {_configMode})", LogLevel.Info);
        }

        /// <summary>The companion never offers an API under its own UniqueID.</summary>
        public override object? GetApi() => null;

        private string ReadConfigMode(IModHelper helper)
        {
            string mode = "standalone";
            try
            {
                var file = Path.Combine(helper.DirectoryPath, ModeFileName);
                if (File.Exists(file))
                {
                    var raw = File.ReadAllText(file).Trim().ToLowerInvariant();
                    mode = raw switch
                    {
                        "sync" or "mirror" => "sync",
                        "standalone" or "builtin" => "standalone",
                        "off" => "off",
                        _ => mode
                    };
                }
            }
            catch (Exception ex)
            {
                Monitor.Log($"Junimo Config: could not read {ModeFileName}: {ex.Message}", LogLevel.Trace);
            }

            if (mode == "off")
                return mode;
            // Whatever was chosen, an installed standalone menu is mirrored, never replaced;
            // without it, sync falls back to standalone so settings still reach JunimoBox.
            return helper.ModRegistry.IsLoaded(StandaloneMenuId) ? "sync" : "standalone";
        }

        /// <summary>
        /// Standalone mode: patches SMAPI's mod registry so that when another mod asks for the
        /// config menu's API (and that menu is not installed), it gets Junimo Config instead.
        /// The companion keeps its own UniqueID; SMAPI wraps the object in its usual proxy.
        /// </summary>
        private void InstallStandaloneApi()
        {
            try
            {
                var registryType = AccessTools.TypeByName("StardewModdingAPI.Framework.ModHelpers.ModRegistryHelper");
                var getApi = registryType?
                    .GetMethods(BindingFlags.Public | BindingFlags.Instance)
                    .FirstOrDefault(m => m.Name == "GetApi"
                        && !m.IsGenericMethodDefinition
                        && m.GetParameters().Length == 1
                        && m.GetParameters()[0].ParameterType == typeof(string));
                if (getApi is null)
                {
                    Monitor.Log("Junimo Config standalone mode: SMAPI's API lookup was not found; settings hub is off this session.", LogLevel.Warn);
                    _configMode = "off";
                    return;
                }

                s_standaloneApi = _gmcm;
                var harmony = new Harmony(ModManifest.UniqueID + ".ConfigStandalone");
                harmony.Patch(getApi, prefix: new HarmonyMethod(typeof(ModEntry).GetMethod(nameof(StandaloneGetApiPrefix), BindingFlags.NonPublic | BindingFlags.Static)));
                Monitor.Log("Junimo Config standalone mode: answering config-menu API requests.", LogLevel.Info);
            }
            catch (Exception ex)
            {
                Monitor.Log($"Junimo Config standalone mode failed to start: {ex}", LogLevel.Warn);
                _configMode = "off";
            }
        }

        /// <summary>Harmony prefix on ModRegistryHelper.GetApi(string uniqueID).</summary>
        private static bool StandaloneGetApiPrefix(string __0, ref object? __result)
        {
            if (s_standaloneApi is null || !string.Equals(__0, StandaloneMenuId, StringComparison.OrdinalIgnoreCase))
                return true;
            __result = s_standaloneApi;
            return false;
        }

        /// <summary>
        /// Hooks the standalone menu's API with Harmony prefixes so every registration other mods
        /// make there is copied into Junimo Config. The standalone menu keeps working unchanged.
        /// </summary>
        private void InstallMirror()
        {
            try
            {
                var apiType = AccessTools.TypeByName("GenericModConfigMenu.Framework.Api");
                if (apiType is null)
                {
                    Monitor.Log("Junimo Config: menu API not found; using registered GMCM controls only.", LogLevel.Warn);
                    return;
                }

                s_mirrorStore = _gmcm;
                s_standaloneApiModField = AccessTools.Field(apiType, "mod");
                var harmony = new Harmony(ModManifest.UniqueID + ".ConfigSync");
                var prefix = new HarmonyMethod(typeof(ModEntry).GetMethod(nameof(MirrorPrefix), BindingFlags.NonPublic | BindingFlags.Static));

                int patched = 0;
                foreach (var target in typeof(GmcmBridgeApi).GetMethods(BindingFlags.Public | BindingFlags.Instance))
                {
                    if (target.DeclaringType != typeof(GmcmBridgeApi) || !MirroredMethodNames.Contains(target.Name))
                        continue;
                    var paramTypes = target.GetParameters().Select(p => p.ParameterType).ToArray();
                    var original = apiType.GetMethod(target.Name, BindingFlags.Public | BindingFlags.Instance, null, paramTypes, null);
                    if (original is null)
                        continue;
                    s_mirrorTargets[original.MetadataToken] = target;
                    harmony.Patch(original, prefix: prefix);
                    patched++;
                }
                Monitor.Log($"Junimo Config sync mode: mirroring {patched} config-menu API methods.", LogLevel.Info);
            }
            catch (Exception ex)
            {
                Monitor.Log($"Junimo Config: mirroring incomplete; using registered GMCM controls where available: {ex}", LogLevel.Warn);
            }
        }

        /// <summary>Harmony prefix: copy the call into Junimo Config, then let the original run.</summary>
        private static void MirrorPrefix(object __instance, MethodBase __originalMethod, object?[] __args)
        {
            try
            {
                if (s_mirrorStore is null || !s_mirrorTargets.TryGetValue(__originalMethod.MetadataToken, out var target))
                    return;
                var args = (object?[])__args.Clone();
                // The standalone API accepts a null manifest and falls back to the calling mod's own.
                if (args.Length > 0 && args[0] is null && s_standaloneApiModField is not null)
                    args[0] = s_standaloneApiModField.GetValue(__instance);
                if (args.Length > 0 && args[0] is null)
                    return;
                target.Invoke(s_mirrorStore, args);
            }
            catch (Exception ex)
            {
                System.Diagnostics.Debug.WriteLine($"JunimoBox GMCM mirror error: {ex.Message}");
            }
        }

        private void MarkDirty(bool immediate)
        {
            _snapshotDirty = true;
            if (immediate)
                _ticksSinceLastSnapshot = 999;
        }

        private void OnButtonPressed(object? sender, ButtonPressedEventArgs e)
        {
            if (!Context.IsWorldReady) return;
            if (e.Button == SButton.F7)
            {
                _hudEnabled = !_hudEnabled;
                MarkDirty(immediate: true);
            }
            else if (_lpEnabled && e.Button == _lpHotkey)
            {
                var now = DateTime.UtcNow;
                bool startInstant = false;
                lock (_lpLock)
                {
                    if (_lpPhase == "countdown")
                    {
                        if ((now - _lpLastHotkeyPressUtc).TotalMilliseconds <= LpDoubleTapWindowMs)
                        {
                            _lpLastHotkeyPressUtc = DateTime.MinValue;
                            startInstant = true;
                        }
                        else
                        {
                            CancelLivePhotoLocked();
                            Game1.addHUDMessage(new HUDMessage("JunimoBox: 已取消 Live Photo 拍摄", HUDMessage.error_type));
                            return;
                        }
                    }
                    else if (_lpPhase == "recording")
                    {
                        _lpLastHotkeyPressUtc = DateTime.MinValue;
                        CancelLivePhotoLocked();
                        Game1.addHUDMessage(new HUDMessage("JunimoBox: 已取消 Live Photo 拍摄", HUDMessage.error_type));
                        return;
                    }
                    else
                    {
                        _lpLastHotkeyPressUtc = now;
                    }
                }
                if (startInstant)
                    StartLivePhotoCapture(0f, _lpDurationSec, _lpFps, "start_after_countdown", _lpHideHud);
                else
                    StartLivePhotoCapture(_lpCountdownSec, _lpDurationSec, _lpFps, _lpMode, _lpHideHud);
            }
        }

        /// <summary>
        /// Main-thread game loop tick (60Hz): drains real-time God Edit, GMCM, Screenshot,
        /// and unified commands with sub-16ms latency.
        /// </summary>
        private void OnUpdateTicked(object? sender, UpdateTickedEventArgs e)
        {
            // 1. Drain GMCM mutations
            _gmcm.DrainMainThreadActions();

            // 2. Drain God Edit / unified commands
            bool mutated = false;
            while (_mainThreadQueue.TryDequeue(out var action))
            {
                try { action(); mutated = true; } catch (Exception ex) { Monitor.Log($"Companion cmd error: {ex.Message}", LogLevel.Trace); }
            }

            // 3. Enforce optional time freeze cleanly in UpdateTicked
            if (_timeFrozen && Context.IsWorldReady)
            {
                Game1.timeOfDay = _frozenTimeOfDay;
                Game1.gameTimeInterval = 0;
            }

            // 3b. Drive instant warp-to-bed -> sleep -> save -> exit state machine
            TickQuickSleepExit(e);

            // 3c. Drive Live Photo synchronized countdown & frame capture cadence
            TickLivePhoto();

            // 4. Refresh pre-serialized snapshot immediately after mutations
            if (mutated)
            {
                CaptureRawSnapshot();
            }
        }

        private void StartQuickSleepAndExit()
        {
            if (!Context.IsWorldReady)
                return;
            if (_exitAfterSave || _pendingSleepAfterWarp)
                return; // already running

            // Never cut into a cutscene, festival or a night that is already ending.
            if (Game1.activeClickableMenu is not null && Game1.activeClickableMenu is not LevelUpMenu)
            {
                Game1.exitActiveMenu();
            }
            if (Game1.eventUp || Game1.CurrentEvent is not null || Game1.isFestival() || Game1.newDay || Game1.fadeToBlack
                || Game1.activeClickableMenu is LevelUpMenu)
            {
                Game1.addHUDMessage(new HUDMessage("JunimoBox: 现在不能回床（过场、节日、选职业或已经在睡）", HUDMessage.error_type));
                return;
            }

            // Co-op: a farmhand can't start a day itself, and the host quitting would drop everyone
            // still playing. Only allow it when the host is alone.
            if (Context.IsMultiplayer && (!Context.IsMainPlayer || Game1.getOnlineFarmers().Count > 1))
            {
                Game1.addHUDMessage(new HUDMessage("JunimoBox: 联机时请正常上床睡觉，回床保存退出只在单人时可用", HUDMessage.error_type));
                return;
            }

            _timeFrozen = false;
            _exitAfterSave = true;
            _exitCountdownTicks = 0;
            _sleepStarted = false;
            _freeTicksAfterSleep = 0;
            if (Game1.activeClickableMenu is not null)
                Game1.exitActiveMenu();

            FarmHouse? home = Utility.getHomeOfFarmer(Game1.player);
            Point bed = home?.getBedSpot() ?? new Point(9, 9);
            Game1.addHUDMessage(new HUDMessage("JunimoBox: 正在回床睡眠并保存退出...", HUDMessage.newQuest_type));

            if (home is not null && Game1.currentLocation == home)
            {
                Game1.player.setTileLocation(new Vector2(bed.X, bed.Y));
                TriggerImmediateSleep();
            }
            else
            {
                _pendingSleepAfterWarp = true;
                _sleepWarpTimeoutTicks = 180;
                string targetLoc = home?.NameOrUniqueName ?? "FarmHouse";
                Game1.warpFarmer(targetLoc, bed.X, bed.Y, false);
            }
        }

        private void TriggerImmediateSleep()
        {
            if (Game1.activeClickableMenu is not null)
                Game1.exitActiveMenu();
            Game1.player.isInBed.Value = true;
            _sleepStarted = true;

            // Prefer the game's own "go to bed" path: it records bedtime (which sets tomorrow's
            // energy), the wake-up spot and the co-op ready check, the same as answering
            // "Go to sleep? Yes" by the bed. Fall back to starting the day directly.
            var startSleep = Helper.Reflection.GetMethod(Game1.currentLocation, "startSleep", required: false);
            if (startSleep is not null)
            {
                startSleep.Invoke();
                return;
            }
            Game1.player.timeWentToBed.Value = Game1.timeOfDay;
            if (Game1.IsMasterGame)
                Game1.NewDay(0f);
        }

        private void CancelQuickSleepExit(string reason)
        {
            _pendingSleepAfterWarp = false;
            _exitAfterSave = false;
            _sleepStarted = false;
            _freeTicksAfterSleep = 0;
            Game1.addHUDMessage(new HUDMessage($"JunimoBox: 回床保存退出已取消（{reason}）", HUDMessage.error_type));
        }

        private void TickQuickSleepExit(UpdateTickedEventArgs e)
        {
            if (_pendingSleepAfterWarp)
            {
                _sleepWarpTimeoutTicks--;
                if (Context.IsWorldReady && !Game1.isWarping && Game1.currentLocation is FarmHouse)
                {
                    _pendingSleepAfterWarp = false;
                    TriggerImmediateSleep();
                }
                else if (_sleepWarpTimeoutTicks <= 0)
                {
                    // Sleeping wherever the warp left us would wake the player up there tomorrow.
                    CancelQuickSleepExit("没能传送回家");
                }
            }

            if (_exitAfterSave && _sleepStarted)
            {
                // If the night never starts (ready check cancelled, a mod blocked it), the player gets
                // control back. Disarm then, or the next ordinary save would close the game.
                bool free = Context.IsPlayerFree && !Game1.newDay && !Game1.fadeToBlack && !Game1.globalFade;
                _freeTicksAfterSleep = free ? _freeTicksAfterSleep + 1 : 0;
                if (_freeTicksAfterSleep >= 300)
                    CancelQuickSleepExit("没有进入睡眠");
            }

            if (_exitAfterSave && e.IsMultipleOf(15))
            {
                if (Game1.activeClickableMenu is ShippingMenu sm && sm.okButton is not null)
                {
                    sm.receiveLeftClick(sm.okButton.bounds.Center.X, sm.okButton.bounds.Center.Y, true);
                }
                // A profession choice is left to the player; only plain level-up cards are closed.
                else if (Game1.activeClickableMenu is LevelUpMenu lm && !lm.isProfessionChooser && lm.okButton is not null)
                {
                    lm.receiveLeftClick(lm.okButton.bounds.Center.X, lm.okButton.bounds.Center.Y, true);
                }
            }

            if (_exitCountdownTicks > 0)
            {
                _exitCountdownTicks--;
                if (_exitCountdownTicks == 0)
                    Game1.quit = true;
            }
        }

        private void OnOneSecondUpdateTicked(object? sender, OneSecondUpdateTickedEventArgs e)
        {
            _ticksSinceLastSnapshot++;
            // Capture immediately when dirty, or refresh every 3 seconds while world is ready
            if (_snapshotDirty || (Context.IsWorldReady && _ticksSinceLastSnapshot >= 3))
            {
                CaptureRawSnapshot();
            }
        }

        private void OnRenderedWorld(object? sender, RenderedWorldEventArgs e)
        {
            if (_lpCaptureThisFrame && _lpHideHud)
            {
                _lpCaptureThisFrame = false;
                CaptureBackBufferFrame();
            }
        }

        private void OnRenderedHud(object? sender, RenderedHudEventArgs e)
        {
            if (_lpCaptureThisFrame && !_lpHideHud)
            {
                _lpCaptureThisFrame = false;
                CaptureBackBufferFrame();
            }

            DrawLivePhotoOverlay(e.SpriteBatch);
            var statusBounds = DrawStatusHud(e.SpriteBatch);
            DrawLivePhotoSavedNotice(e.SpriteBatch, statusBounds);
        }

        private Rectangle? DrawStatusHud(SpriteBatch sb)
        {
            if (!_hudEnabled || !Context.IsWorldReady || Game1.eventUp || Game1.activeClickableMenu is not null)
                return null;

            var line1 = _hudLine1;
            var line2 = _hudLine2;
            if (string.IsNullOrEmpty(line1)) return null;

            var font = Game1.smallFont;
            var s1 = font.MeasureString(line1);
            var s2 = string.IsNullOrEmpty(line2) ? Vector2.Zero : font.MeasureString(line2);
            const int padX = 12;
            const int padY = 8;
            const int x = 14;
            const int y = 14;
            float textWidth = Math.Max(s1.X, s2.X);
            float textHeight = s1.Y + (s2.Y > 0 ? s2.Y + 4 : 0);
            var viewport = Game1.uiViewport;
            float availableWidth = viewport.Width - 2f * (x + padX);
            float availableHeight = viewport.Height - 2f * (y + padY);
            if (textWidth <= 0 || textHeight <= 0 || availableWidth <= 0 || availableHeight <= 0)
                return null;
            float scale = Math.Min(1f, Math.Min(availableWidth / textWidth, availableHeight / textHeight));
            int w = (int)Math.Ceiling(textWidth * scale) + 2 * padX;
            int h = (int)Math.Ceiling(textHeight * scale) + 2 * padY;

            var bgRect = new Rectangle(x, y, w, h);
            sb.Draw(Game1.staminaRect, bgRect, new Color(36, 18, 10, 205));
            // Crisp 2px wooden pixel border
            var borderColor = new Color(214, 142, 74, 240);
            sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, 2), borderColor);
            sb.Draw(Game1.staminaRect, new Rectangle(x, y + h - 2, w, 2), borderColor);
            sb.Draw(Game1.staminaRect, new Rectangle(x, y, 2, h), borderColor);
            sb.Draw(Game1.staminaRect, new Rectangle(x + w - 2, y, 2, h), borderColor);

            sb.DrawString(font, line1, new Vector2(x + padX, y + padY), new Color(255, 246, 222),
                0f, Vector2.Zero, scale, SpriteEffects.None, 1f);
            if (!string.IsNullOrEmpty(line2))
                sb.DrawString(font, line2, new Vector2(x + padX, y + padY + (s1.Y + 4) * scale),
                    new Color(250, 214, 118), 0f, Vector2.Zero, scale, SpriteEffects.None, 1f);
            return bgRect;
        }

        private void StartLivePhotoCapture(float countdownSec, float durationSec, int fps, string mode, bool hideHud)
        {
            lock (_lpLock)
            {
                _lpCountdownSec = Math.Clamp(countdownSec, 0f, 15f);
                _lpDurationSec = Math.Clamp(durationSec, 1.0f, 15f);
                _lpFps = Math.Clamp(fps, 10, 30);
                _lpMode = string.Equals(mode, "stop_at_countdown", StringComparison.OrdinalIgnoreCase)
                    ? "stop_at_countdown"
                    : "start_after_countdown";
                _lpHideHud = hideHud;
                _lpTickStride = Math.Max(1, (int)Math.Round(60.0 / _lpFps));
                _lpTickAcc = 0;
                _lpCaptureThisFrame = false;
                _lpFrameQueue.Clear();
                _lpReadyJob = null;
                _lpLastError = null;
                _lpRecTotalMs = (int)Math.Round(_lpDurationSec * 1000.0);
                _lpMaxFrames = Math.Max(4, (int)Math.Ceiling(_lpDurationSec * _lpFps) + 2);
                _lpCountdownTotalMs = (int)Math.Round(_lpCountdownSec * 1000.0);

                var now = DateTime.UtcNow;
                if (_lpCountdownTotalMs > 0)
                {
                    _lpPhase = "countdown";
                    _lpCountdownEndUtc = now.AddMilliseconds(_lpCountdownTotalMs);
                    if (_lpMode == "stop_at_countdown")
                        _lpRecStartUtc = now;
                }
                else
                {
                    _lpPhase = "recording";
                    _lpRecStartUtc = now;
                }
            }
        }

        private void CancelLivePhotoLocked()
        {
            _lpPhase = "idle";
            _lpCaptureThisFrame = false;
            _lpFrameQueue.Clear();
            _lpLastError = null;
        }

        private void TickLivePhoto()
        {
            if (!Context.IsWorldReady) return;
            bool shouldFinish = false;
            lock (_lpLock)
            {
                if (_lpPhase == "countdown")
                {
                    var remMs = (_lpCountdownEndUtc - DateTime.UtcNow).TotalMilliseconds;
                    if (_lpMode == "stop_at_countdown")
                    {
                        if (_lpTickAcc % _lpTickStride == 0)
                            _lpCaptureThisFrame = true;
                        _lpTickAcc++;
                    }
                    if (remMs <= 0)
                    {
                        if (_lpMode == "stop_at_countdown")
                        {
                            _lpCaptureThisFrame = false;
                            shouldFinish = true;
                        }
                        else
                        {
                            _lpPhase = "recording";
                            _lpRecStartUtc = DateTime.UtcNow;
                            _lpTickAcc = 0;
                            _lpCaptureThisFrame = true; // capture immediate frame 0 right after countdown ends
                        }
                    }
                }
                else if (_lpPhase == "recording")
                {
                    var elapsedMs = (DateTime.UtcNow - _lpRecStartUtc).TotalMilliseconds;
                    if (_lpTickAcc % _lpTickStride == 0)
                        _lpCaptureThisFrame = true;
                    _lpTickAcc++;
                    if (elapsedMs >= _lpRecTotalMs)
                    {
                        _lpCaptureThisFrame = false;
                        shouldFinish = true;
                    }
                }
            }

            if (shouldFinish)
                FlushLivePhotoFramesAsync();
        }

        private void CaptureBackBufferFrame()
        {
            try
            {
                var gd = Game1.graphics?.GraphicsDevice;
                if (gd is null) return;
                if (!LivePhotoCapture.TryRead(gd, ref _lpColorBuf, out var bytes, out int outW, out int outH))
                    return;

                lock (_lpLock)
                {
                    if (_lpFrameQueue.Count == 0)
                    {
                        _lpCapW = outW;
                        _lpCapH = outH;
                    }
                    else if (outW != _lpCapW || outH != _lpCapH)
                    {
                        // Ignore mid-recording window resize frames to keep frames.rgba stride uniform
                        return;
                    }
                    _lpFrameQueue.Enqueue(bytes);
                    while (_lpFrameQueue.Count > _lpMaxFrames)
                        _lpFrameQueue.Dequeue();
                }
            }
            catch (Exception ex)
            {
                Monitor.Log($"LivePhoto frame capture skipped: {ex.Message}", LogLevel.Trace);
            }
        }

        private void FlushLivePhotoFramesAsync()
        {
            List<byte[]> frames;
            int w, h, fps;
            string mode;
            long saveGeneration;
            string gameDate = $"Y{Game1.year}_{Game1.currentSeason ?? "spring"}_D{Game1.dayOfMonth:D2}";
            lock (_lpLock)
            {
                if (_lpFrameQueue.Count == 0)
                {
                    _lpPhase = "error";
                    _lpLastError = "未采集到任何游戏画面帧";
                    return;
                }
                frames = new List<byte[]>(_lpFrameQueue);
                _lpFrameQueue.Clear();
                w = _lpCapW;
                h = _lpCapH;
                fps = _lpFps;
                mode = _lpMode;
                saveGeneration = _lpSavedTokens.Generation;
                _lpPhase = "saving";
            }

            Task.Run(() =>
            {
                try
                {
                    var jobId = $"{DateTime.Now:yyyyMMdd_HHmmss}";
                    var rootTemp = Path.Combine(Path.GetTempPath(), "junimobox_livephoto");
                    Directory.CreateDirectory(rootTemp);
                    try
                    {
                        var stale = new DirectoryInfo(rootTemp)
                            .GetDirectories()
                            .OrderByDescending(d => d.CreationTimeUtc)
                            .Skip(2);
                        foreach (var oldDir in stale)
                            try { oldDir.Delete(true); } catch { }
                    }
                    catch { }
                    var tempDir = Path.Combine(rootTemp, jobId);
                    Directory.CreateDirectory(tempDir);
                    var rawFile = Path.Combine(tempDir, "frames.rgba");
                    using (var fs = new FileStream(rawFile, FileMode.Create, FileAccess.Write, FileShare.Read, 1 << 20))
                    {
                        foreach (var f in frames)
                            fs.Write(f, 0, f.Length);
                    }
                    int keyIdx = mode == "stop_at_countdown" ? frames.Count - 1 : 0;
                    var job = new LivePhotoReadyJobDto
                    {
                        JobId = jobId,
                        TempDir = tempDir,
                        Width = w,
                        Height = h,
                        Fps = fps,
                        FrameCount = frames.Count,
                        KeyFrameIndex = keyIdx,
                        GameDate = gameDate,
                        Mode = mode
                    };
                    lock (_lpLock)
                    {
                        // Don't publish a completed asynchronous capture into another save.
                        job.CompletionToken = _lpSavedTokens.Issue(saveGeneration);
                        if (job.CompletionToken is null) return;
                        _lpReadyJob = job;
                        _lpPhase = "ready";
                    }
                }
                catch (Exception ex)
                {
                    lock (_lpLock)
                    {
                        if (_lpSavedTokens.Generation != saveGeneration) return;
                        _lpPhase = "error";
                        _lpLastError = $"实况帧落盘失败: {ex.Message}";
                    }
                }
            });
        }

        private void ResetLivePhotoSavedNotice()
        {
            lock (_lpLock)
            {
                _lpSavedTokens.Reset();
                _lpReadyJob = null;
            }
            _lpSavedUntilUtc = DateTime.MinValue;
        }

        private void DrawLivePhotoSavedNotice(SpriteBatch batch, Rectangle? statusBounds)
        {
            if (!Context.IsWorldReady || DateTime.UtcNow >= _lpSavedUntilUtc)
                return;
            var viewport = Game1.uiViewport;
            if (viewport.Width <= 44 || viewport.Height < 32) return;
            string text = GameHudText.Saved(LocalizedContentManager.CurrentLanguageCode.ToString(), _lpSavedKeyFrameOnly);
            var size = Game1.smallFont.MeasureString(text);
            if (size.X <= 0) return;
            const int pad = 14;
            float scale = Math.Min(1f, (viewport.Width - 2f * pad - 16f) / size.X);
            int width = (int)Math.Ceiling(size.X * scale) + 2 * pad;
            int height = (int)Math.Ceiling(size.Y * scale) + 16;
            int x = (viewport.Width - width) / 2;
            int y = Math.Max(84, (int)(viewport.Height * 0.11f));
            if (statusBounds is Rectangle status && status.Intersects(new Rectangle(x, y, width, height)))
                y = status.Bottom + 8;
            if (y + height > viewport.Height) return;

            batch.Draw(Game1.staminaRect, new Rectangle(x, y, width, height), new Color(232, 172, 95, 255));
            batch.Draw(Game1.staminaRect, new Rectangle(x + 2, y + 2, width - 4, height - 4), new Color(44, 27, 14, 244));
            batch.DrawString(Game1.smallFont, text, new Vector2(x + pad, y + 8), new Color(255, 243, 204),
                0f, Vector2.Zero, scale, SpriteEffects.None, 1f);
        }

        private void DrawLivePhotoOverlay(SpriteBatch sb)
        {
            string phase, mode;
            double remMs = 0, totalCdMs = 1, recElapsedMs = 0, recTotalMs = 1;
            lock (_lpLock)
            {
                phase = _lpPhase;
                mode = _lpMode;
                if (phase == "countdown")
                {
                    remMs = Math.Max(0, (_lpCountdownEndUtc - DateTime.UtcNow).TotalMilliseconds);
                    totalCdMs = Math.Max(1, _lpCountdownTotalMs);
                }
                else if (phase == "recording")
                {
                    recElapsedMs = Math.Max(0, (DateTime.UtcNow - _lpRecStartUtc).TotalMilliseconds);
                    recTotalMs = Math.Max(1, _lpRecTotalMs);
                }
            }

            if (phase != "countdown" && phase != "recording" && phase != "saving")
                return;

            var vp = Game1.uiViewport;
            var font = Game1.smallFont;
            int bannerY = Math.Max(84, (int)(vp.Height * 0.11f));
            double pulse = 0.55 + 0.45 * Math.Sin(DateTime.UtcNow.Ticks / 1_200_000.0);

            if (phase == "countdown")
            {
                int sec = Math.Max(1, (int)Math.Ceiling(remMs / 1000.0));
                bool isStopMode = mode == "stop_at_countdown";
                string title = isStopMode
                    ? $"● LIVE 录制中 · {sec} 秒后定格"
                    : $"◎ LIVE 倒计时  {sec}";
                string sub = isStopMode
                    ? "倒计时结束自动定格"
                    : $"倒计时结束开始录制 · 双击 {_lpHotkey} 立即开录";
                const float titleScale = 1.28f;
                var s1 = font.MeasureString(title) * titleScale;
                var s2 = font.MeasureString(sub);
                int padX = 26, padY = 14;
                int w = (int)Math.Ceiling(Math.Max(s1.X, s2.X)) + padX * 2;
                int h = (int)Math.Ceiling(s1.Y + s2.Y) + padY * 2 + 20;
                int x = (vp.Width - w) / 2;
                int y = bannerY;

                sb.Draw(Game1.staminaRect, new Rectangle(x - 3, y - 3, w + 6, h + 6), new Color(18, 8, 5, 165));
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, h), new Color(42, 20, 10, 240));
                var border = isStopMode
                    ? new Color(242, 76, 68, (int)(205 + 50 * pulse))
                    : new Color(248, 202, 74, 255);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, 4), border);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y + h - 4, w, 4), border);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, 4, h), border);
                sb.Draw(Game1.staminaRect, new Rectangle(x + w - 4, y, 4, h), border);

                sb.DrawString(font, title, new Vector2(x + (w - s1.X) / 2f, y + padY), new Color(255, 248, 218),
                    0f, Vector2.Zero, titleScale, SpriteEffects.None, 1f);
                sb.DrawString(font, sub, new Vector2(x + (w - s2.X) / 2f, y + padY + s1.Y + 4), new Color(242, 206, 140));

                float pct = (float)Math.Clamp(remMs / totalCdMs, 0.0, 1.0);
                int barW = w - padX * 2;
                int barY = y + h - 14;
                sb.Draw(Game1.staminaRect, new Rectangle(x + padX, barY, barW, 7), new Color(82, 46, 26, 230));
                sb.Draw(Game1.staminaRect, new Rectangle(x + padX, barY, (int)(barW * pct), 7), border);
            }
            else if (phase == "recording")
            {
                // Prominent pulsing corner viewfinder brackets around the game screen (drawn after frame capture)
                var frameRed = new Color(242, 62, 54, (int)(165 + 90 * pulse));
                const int m = 20;
                const int arm = 46;
                const int thick = 6;
                sb.Draw(Game1.staminaRect, new Rectangle(m, m, arm, thick), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(m, m, thick, arm), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(vp.Width - m - arm, m, arm, thick), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(vp.Width - m - thick, m, thick, arm), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(m, vp.Height - m - thick, arm, thick), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(m, vp.Height - m - arm, thick, arm), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(vp.Width - m - arm, vp.Height - m - thick, arm, thick), frameRed);
                sb.Draw(Game1.staminaRect, new Rectangle(vp.Width - m - thick, vp.Height - m - arm, thick, arm), frameRed);

                string title = $"LIVE 正在录制  {recElapsedMs / 1000.0:0.0}s / {recTotalMs / 1000.0:0.0}s";
                string sub = $"按 {_lpHotkey} 可随时取消";
                const float titleScale = 1.24f;
                var s1 = font.MeasureString(title) * titleScale;
                var s2 = font.MeasureString(sub);
                int dotSpace = 24;
                int padX = 24, padY = 13;
                int w = (int)Math.Ceiling(Math.Max(s1.X + dotSpace, s2.X)) + padX * 2;
                int h = (int)Math.Ceiling(s1.Y + s2.Y) + padY * 2 + 18;
                int x = (vp.Width - w) / 2;
                int y = bannerY;

                sb.Draw(Game1.staminaRect, new Rectangle(x - 3, y - 3, w + 6, h + 6), new Color(24, 6, 6, 175));
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, h), new Color(56, 14, 12, 242));
                var red = new Color(248, 74, 64, 255);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, 4), red);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y + h - 4, w, 4), red);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, 4, h), red);
                sb.Draw(Game1.staminaRect, new Rectangle(x + w - 4, y, 4, h), red);

                // Pulsing red REC indicator block
                float rowStartX = x + (w - (s1.X + dotSpace)) / 2f;
                int dotSize = 14;
                int dotY = y + padY + (int)((s1.Y - dotSize) / 2f);
                sb.Draw(Game1.staminaRect, new Rectangle((int)rowStartX, dotY, dotSize, dotSize),
                    new Color(255, 68, 58, (int)(130 + 125 * pulse)));

                sb.DrawString(font, title, new Vector2(rowStartX + dotSpace, y + padY), new Color(255, 244, 240),
                    0f, Vector2.Zero, titleScale, SpriteEffects.None, 1f);
                sb.DrawString(font, sub, new Vector2(x + (w - s2.X) / 2f, y + padY + s1.Y + 3), new Color(255, 198, 190));

                float pct = (float)Math.Clamp(recElapsedMs / recTotalMs, 0.0, 1.0);
                int barW = w - padX * 2;
                int barY = y + h - 13;
                sb.Draw(Game1.staminaRect, new Rectangle(x + padX, barY, barW, 6), new Color(102, 28, 24, 235));
                sb.Draw(Game1.staminaRect, new Rectangle(x + padX, barY, (int)(barW * pct), 6), red);
            }
            else if (phase == "saving")
            {
                string txt = "◎ JunimoBOX 正在处理实况画面…";
                var sz = font.MeasureString(txt);
                int padX = 22, padY = 12;
                int w = (int)Math.Ceiling(sz.X) + padX * 2;
                int h = (int)Math.Ceiling(sz.Y) + padY * 2;
                int x = (vp.Width - w) / 2;
                int y = bannerY;
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, h), new Color(40, 22, 12, 238));
                var gold = new Color(242, 196, 72, 250);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, w, 3), gold);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y + h - 3, w, 3), gold);
                sb.Draw(Game1.staminaRect, new Rectangle(x, y, 3, h), gold);
                sb.Draw(Game1.staminaRect, new Rectangle(x + w - 3, y, 3, h), gold);
                sb.DrawString(font, txt, new Vector2(x + padX, y + padY), new Color(255, 236, 178));
            }
        }

        /// <summary>
        /// Thin raw state collector on game main thread. Zero translation, zero grouping, zero complex analytics.
        /// Serializes once into an immutable UTF-8 byte[] published atomically to HTTP & push threads.
        /// </summary>
        private void CaptureRawSnapshot()
        {
            _snapshotDirty = false;
            _ticksSinceLastSnapshot = 0;

            try
            {
                if (!Context.IsWorldReady || Game1.player is null)
                {
                    var idle = new RawGameState
                    {
                        IsLoaded = false,
                        HudEnabled = _hudEnabled,
                        LoadedModCount = Helper.ModRegistry.GetAll().Count(),
                        CapturedAtUnix = DateTimeOffset.UtcNow.ToUnixTimeSeconds(),
                        GodModeAudit = SnapshotGodModeAudit()
                    };
                    PublishSnapshot(idle);
                    return;
                }

                var p = Game1.player;
                var farm = Game1.getFarm();
                var state = new RawGameState
                {
                    IsLoaded = true,
                    IsPaused = Game1.paused || Game1.activeClickableMenu is not null,
                    IsMultiplayer = Context.IsMultiplayer,
                    HudEnabled = _hudEnabled,
                    TimeFrozen = _timeFrozen,
                    CapturedAtUnix = DateTimeOffset.UtcNow.ToUnixTimeSeconds(),
                    LoadedModCount = Helper.ModRegistry.GetAll().Count(),

                    SaveFolder = Constants.SaveFolderName ?? "",
                    PlayerName = p.Name ?? "",
                    FarmName = p.farmName.Value ?? "",
                    FarmType = Game1.whichFarm,
                    GameSeed = Game1.uniqueIDForThisGame,
                    DaysPlayed = Game1.stats?.DaysPlayed ?? 0,
                    Year = Game1.year,
                    Season = Game1.currentSeason ?? "spring",
                    DayOfMonth = Game1.dayOfMonth,
                    DayOfWeek = Game1.dayOfMonth % 7,
                    TimeOfDay = Game1.timeOfDay,
                    CurrentLocation = Game1.currentLocation?.DisplayName ?? Game1.currentLocation?.Name ?? "",

                    DailyLuck = p.DailyLuck,
                    LuckLevel = p.LuckLevel,
                    WeatherToday = ReadTodayWeather(),
                    WeatherTomorrow = Game1.weatherForTomorrow ?? "Sun",
                    WeatherIslandTomorrow = ReadIslandWeatherTomorrow(),
                    IsGreenRainTomorrow = Utility.isGreenRainDay(Game1.dayOfMonth + 1, Game1.season),

                    FestivalToday = Utility.isFestivalDay(Game1.dayOfMonth, Game1.season) ? (Game1.CurrentEvent?.FestivalName ?? "Festival") : "",
                    IsWeddingToday = Game1.weddingToday,
                    TravelingCartToday = (Game1.dayOfMonth % 7 == 5 || Game1.dayOfMonth % 7 == 0),
                    BooksellerToday = Utility.getDaysOfBooksellerThisSeason().Contains(Game1.dayOfMonth),
                    QueenOfSauceToday = (Game1.dayOfMonth % 7 == 0 || Game1.dayOfMonth % 7 == 3),

                    Money = p.Money,
                    TotalMoneyEarned = p.totalMoneyEarned,
                    QiGems = p.QiGems,
                    ClubCoins = p.clubCoins,
                    Stamina = (int)Math.Round(p.Stamina),
                    MaxStamina = p.MaxStamina,
                    Health = p.health,
                    MaxHealth = p.maxHealth,
                    MaxItems = p.MaxItems,
                    FarmingLevel = p.FarmingLevel,
                    MiningLevel = p.MiningLevel,
                    ForagingLevel = p.ForagingLevel,
                    FishingLevel = p.FishingLevel,
                    CombatLevel = p.CombatLevel,
                    DeepestMineLevel = p.deepestMineLevel,
                    StardropsFound = p.mailReceived.Count(m => m.StartsWith("CF_", StringComparison.Ordinal)),
                    GoldenWalnuts = Game1.netWorldState.Value?.GoldenWalnuts ?? 0,
                    MuseumDonations = ReadMuseumDonationCount(),
                    IsJojaMember = p.hasOrWillReceiveMail("JojaMember")
                };

                // Shipping bin raw totals
                if (farm is not null)
                {
                    var bin = farm.getShippingBin(p);
                    int binCount = 0;
                    long binValue = 0;
                    foreach (var item in bin)
                    {
                        if (item is null) continue;
                        binCount += item.Stack;
                        binValue += (long)item.sellToStorePrice() * item.Stack;
                    }
                    state.ShippingBinCount = binCount;
                    state.ShippingBinValue = binValue;

                    // Farm crops & machines & animals
                    int fcTot = 0, fcReady = 0, fcWater = 0, mReady = 0, mWork = 0;
                    ScanLocationCropsAndMachines(farm, ref fcTot, ref fcReady, ref fcWater, ref mReady, ref mWork);
                    foreach (var b in farm.buildings)
                    {
                        var indoor = b.indoors.Value;
                        if (indoor is null) continue;
                        int d1 = 0, d2 = 0, d3 = 0;
                        ScanLocationCropsAndMachines(indoor, ref d1, ref d2, ref d3, ref mReady, ref mWork);
                    }

                    // Greenhouse crops & machines
                    int ghTot = 0, ghReady = 0, ghWater = 0;
                    if (Game1.getLocationFromName("Greenhouse") is GameLocation gh)
                    {
                        ScanLocationCropsAndMachines(gh, ref ghTot, ref ghReady, ref ghWater, ref mReady, ref mWork);
                    }

                    state.FarmCropsTotal = fcTot;
                    state.FarmCropsReady = fcReady;
                    state.FarmCropsNeedWater = fcWater;
                    state.GreenhouseCropsTotal = ghTot;
                    state.GreenhouseCropsReady = ghReady;
                    state.MachinesReady = mReady;
                    state.MachinesWorking = mWork;

                    foreach (var animal in farm.getAllFarmAnimals())
                    {
                        state.AnimalsTotal++;
                        if (!animal.wasPet.Value && !animal.wasAutoPet.Value)
                            state.AnimalsUnpetted++;
                        if (!string.IsNullOrEmpty(animal.currentProduce.Value))
                            state.AnimalsProduceReady++;
                    }
                }

                // NPCs & Birthdays
                CollectNpcs(p, state);

                // Backpack & Chest Giftable Items
                CollectOwnedItems(p, state);

                // Community Center Bundles
                CollectBundles(state);

                // Active Quests
                foreach (var q in p.questLog)
                {
                    if (q is null || q.completed.Value) continue;
                    state.Quests.Add(new RawQuestInfo
                    {
                        Title = q.GetName() ?? "",
                        Description = q.GetDescription() ?? "",
                        Objective = q.currentObjective ?? "",
                        DaysLeft = q.daysLeft.Value
                    });
                }

                // Tool Upgrade, Geodes, Special Orders, Fish Caught, Farmhands & God-Mode Audit
                state.ToolBeingUpgraded = CollectToolUpgrade(p);
                state.Geodes = CollectGeodes(p);
                CollectSpecialOrders(p, state);
                CollectFishCaught(p, state);
                CollectFarmhands(state);
                state.GodModeAudit = SnapshotGodModeAudit();

                // Cache compact localized HUD text outside the render callback.
                var luckPct = (int)Math.Round(state.DailyLuck * 100.0);
                (_hudLine1, _hudLine2) = GameHudText.Status(
                    LocalizedContentManager.CurrentLanguageCode.ToString(), state.Year, state.Season,
                    state.DayOfMonth, FormatTime(state.TimeOfDay), luckPct, state.WeatherTomorrow,
                    state.Money, state.ShippingBinValue, state.FarmCropsReady + state.GreenhouseCropsReady,
                    state.MachinesReady, state.AnimalsUnpetted);

                PublishSnapshot(state);
            }
            catch (Exception ex)
            {
                Monitor.Log($"CaptureRawSnapshot warning: {ex.Message}", LogLevel.Trace);
            }
        }

        private void PublishSnapshot(RawGameState state)
        {
            long nextSeq = Interlocked.Increment(ref _snapshotSeq);
            state.SnapshotSeq = nextSeq;
            var bytes = JsonSerializer.SerializeToUtf8Bytes(state, JsonOpts);
            Volatile.Write(ref _snapshot, new SnapshotEnvelope(nextSeq, bytes));
            if (!string.IsNullOrEmpty(Volatile.Read(ref _pushUrl)))
                _pushSignal.Set();
        }

        private static string ReadTodayWeather()
        {
            try
            {
                return Game1.getLocationFromName("Farm")?.GetWeather()?.Weather ?? (Game1.isRaining ? "Rain" : "Sun");
            }
            catch
            {
                return Game1.isRaining ? "Rain" : "Sun";
            }
        }

        private static string ReadIslandWeatherTomorrow()
        {
            try
            {
                return Game1.netWorldState.Value?.GetWeatherForLocation("Island")?.WeatherForTomorrow ?? "Sun";
            }
            catch
            {
                return "Sun";
            }
        }

        private static int ReadMuseumDonationCount()
        {
            try
            {
                return Game1.netWorldState.Value?.MuseumPieces?.Count() ?? 0;
            }
            catch
            {
                return 0;
            }
        }

        private static void ScanLocationCropsAndMachines(
            GameLocation loc,
            ref int cropsTotal,
            ref int cropsReady,
            ref int cropsNeedWater,
            ref int machinesReady,
            ref int machinesWorking)
        {
            foreach (var tf in loc.terrainFeatures.Values)
            {
                if (tf is HoeDirt dirt && dirt.crop is not null && !dirt.crop.dead.Value)
                {
                    cropsTotal++;
                    if (dirt.readyForHarvest())
                        cropsReady++;
                    else if (dirt.state.Value == HoeDirt.dry)
                        cropsNeedWater++;
                }
            }
            foreach (var obj in loc.Objects.Values)
            {
                if (obj is null) continue;
                if (obj.readyForHarvest.Value && obj.heldObject.Value is not null)
                    machinesReady++;
                else if (obj.MinutesUntilReady > 0 && obj.heldObject.Value is not null)
                    machinesWorking++;
            }
        }

        private static void CollectNpcs(Farmer p, RawGameState state)
        {
            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var npc in Utility.getAllCharacters())
            {
                if (npc is null || !npc.IsVillager || string.IsNullOrEmpty(npc.Name)) continue;
                if (!seen.Add(npc.Name)) continue;

                p.friendshipData.TryGetValue(npc.Name, out var fs);
                bool isBday = npc.isBirthday();
                if (isBday)
                    state.BirthdayNpcs.Add(npc.displayName ?? npc.Name);

                state.Npcs.Add(new RawNpcInfo
                {
                    Name = npc.Name,
                    DisplayName = npc.displayName ?? npc.Name,
                    Points = fs?.Points ?? 0,
                    Hearts = (fs?.Points ?? 0) / 250,
                    MaxHearts = Utility.GetMaximumHeartsForCharacter(npc),
                    TalkedToday = fs?.TalkedToToday ?? false,
                    GiftsToday = fs?.GiftsToday ?? 0,
                    GiftsThisWeek = fs?.GiftsThisWeek ?? 0,
                    BirthdaySeason = npc.Birthday_Season ?? "",
                    BirthdayDay = npc.Birthday_Day,
                    IsBirthdayToday = isBday,
                    Status = fs?.Status.ToString() ?? "Friendly",
                    Location = npc.currentLocation?.DisplayName ?? npc.currentLocation?.Name ?? ""
                });
            }
        }

        private static void CollectOwnedItems(Farmer p, RawGameState state)
        {
            var map = new Dictionary<string, RawOwnedItem>(StringComparer.OrdinalIgnoreCase);

            static void AddItem(Dictionary<string, RawOwnedItem> map, Item? item, bool fromBag)
            {
                if (item is null || item.Stack <= 0 || !item.canBeGivenAsGift()) return;
                string itemId = item.ItemId ?? "";
                string name = item.Name ?? "";
                string key = !string.IsNullOrEmpty(itemId) ? itemId : name;
                if (string.IsNullOrEmpty(key)) return;
                if (!map.TryGetValue(key, out var entry))
                {
                    entry = new RawOwnedItem
                    {
                        ItemId = itemId,
                        Name = name,
                        DisplayName = item.DisplayName ?? name
                    };
                    map[key] = entry;
                }
                if (fromBag) entry.BagCount += item.Stack;
                else entry.ChestCount += item.Stack;
            }

            foreach (var item in p.Items)
                AddItem(map, item, fromBag: true);

            static void ScanChests(GameLocation? loc, Farmer p, Dictionary<string, RawOwnedItem> map)
            {
                if (loc is null) return;
                foreach (var obj in loc.Objects.Values)
                {
                    if (obj is Chest chest && chest.playerChest.Value)
                    {
                        var items = chest.GetItemsForPlayer(p.UniqueMultiplayerID);
                        if (items is null) continue;
                        foreach (var item in items)
                            AddItem(map, item, fromBag: false);
                    }
                }
                if (loc is FarmHouse fh && fh.fridge.Value is Chest fridge)
                {
                    foreach (var item in fridge.Items)
                        AddItem(map, item, fromBag: false);
                }
            }

            if (Game1.getLocationFromName("Farm") is Farm farm)
            {
                ScanChests(farm, p, map);
                foreach (var b in farm.buildings)
                    ScanChests(b.indoors.Value, p, map);
            }
            ScanChests(Game1.getLocationFromName("FarmHouse"), p, map);
            ScanChests(Game1.getLocationFromName("Greenhouse"), p, map);
            ScanChests(Game1.getLocationFromName("IslandFarmHouse"), p, map);
            ScanChests(Game1.getLocationFromName("IslandWest"), p, map);

            state.OwnedItems.AddRange(map.Values);
        }

        private static void CollectBundles(RawGameState state)
        {
            if (Game1.getLocationFromName("CommunityCenter") is not CommunityCenter cc)
                return;

            // Room completion flags (0..5: Pantry, CraftsRoom, FishTank, BoilerRoom, Vault, Bulletin)
            for (int r = 0; r < 6; r++)
            {
                state.BundleRooms.Add(new RawBundleRoom
                {
                    RoomId = r,
                    Complete = cc.areasComplete.Count > r && cc.areasComplete[r]
                });
            }

            var bundleData = Game1.netWorldState.Value?.BundleData;
            if (bundleData is null) return;

            foreach (var kv in bundleData)
            {
                var keyParts = kv.Key.Split('/');
                if (keyParts.Length < 2 || !int.TryParse(keyParts[1], out int bundleId))
                    continue;

                string roomName = keyParts[0];
                var fields = kv.Value.Split('/');
                if (fields.Length < 3) continue;

                string displayName = fields.Length > 6 && !string.IsNullOrWhiteSpace(fields[6]) ? fields[6] : fields[0];
                int requiredCount = fields.Length > 4 && int.TryParse(fields[4], out int req) ? req : 0;

                bool[]? slots = null;
                cc.bundles.TryGetValue(bundleId, out slots);

                var itemTokens = fields[2].Split(' ', StringSplitOptions.RemoveEmptyEntries);
                var items = new List<RawBundleItem>();
                int completedSlots = 0;

                for (int i = 0; i + 2 < itemTokens.Length; i += 3)
                {
                    int slotIdx = i / 3;
                    string itemId = itemTokens[i];
                    int.TryParse(itemTokens[i + 1], out int count);
                    int.TryParse(itemTokens[i + 2], out int quality);
                    bool submitted = slots is not null && slotIdx < slots.Length && slots[slotIdx];
                    if (submitted) completedSlots++;

                    string itemName = itemId;
                    if (itemId == "-1")
                    {
                        itemName = $"{count:N0}G";
                    }
                    else
                    {
                        try
                        {
                            var data = ItemRegistry.GetData($"(O){itemId}") ?? ItemRegistry.GetData(itemId);
                            if (data is not null && !string.IsNullOrEmpty(data.DisplayName))
                                itemName = data.DisplayName;
                        }
                        catch { }
                    }

                    items.Add(new RawBundleItem
                    {
                        ItemId = itemId,
                        DisplayName = itemName,
                        Count = count,
                        Quality = quality,
                        Submitted = submitted
                    });
                }

                if (requiredCount <= 0) requiredCount = items.Count;
                bool isComplete = completedSlots >= requiredCount || cc.isBundleComplete(bundleId);

                state.Bundles.Add(new RawBundleInfo
                {
                    BundleId = bundleId,
                    RoomKey = roomName,
                    Name = displayName,
                    RequiredCount = requiredCount,
                    CompletedSlots = completedSlots,
                    IsComplete = isComplete,
                    Items = items
                });
            }
        }

        private void ResetGodModeAudit()
        {
            lock (_godAuditLock)
            {
                _godModeActionCount = 0;
                _godModeLastAction = "";
                _godModeLastUtc = "";
            }
        }

        private void RecordGodModeAction(string actionSummary)
        {
            lock (_godAuditLock)
            {
                _godModeActionCount++;
                _godModeLastAction = actionSummary;
                _godModeLastUtc = DateTime.UtcNow.ToString("O");
            }
        }

        private RawGodModeAudit SnapshotGodModeAudit()
        {
            lock (_godAuditLock)
            {
                return new RawGodModeAudit
                {
                    Used = _godModeActionCount > 0,
                    ActionCount = _godModeActionCount,
                    LastAction = _godModeLastAction,
                    LastUtc = _godModeLastUtc
                };
            }
        }

        private static RawToolUpgrade? CollectToolUpgrade(Farmer p)
        {
            try
            {
                var tool = p.toolBeingUpgraded.Value;
                if (tool is null)
                    return null;
                int daysLeft = p.daysLeftForToolUpgrade.Value;
                return new RawToolUpgrade
                {
                    ToolName = tool.Name ?? "",
                    DisplayName = tool.DisplayName ?? tool.Name ?? "",
                    UpgradeLevel = tool.UpgradeLevel,
                    DaysLeft = daysLeft,
                    ReadyToPickup = daysLeft <= 0
                };
            }
            catch
            {
                return null;
            }
        }

        private static RawGeodeInventory CollectGeodes(Farmer p)
        {
            var inv = new RawGeodeInventory();
            try
            {
                inv.TotalCracked = (int)Math.Min(Game1.stats?.GeodesCracked ?? 0u, int.MaxValue);
                foreach (var item in p.Items)
                {
                    if (item is null || item.Stack <= 0) continue;
                    string id = item.ItemId ?? "";
                    switch (id)
                    {
                        case "535": inv.Geode += item.Stack; break;
                        case "536": inv.FrozenGeode += item.Stack; break;
                        case "537": inv.MagmaGeode += item.Stack; break;
                        case "749": inv.OmniGeode += item.Stack; break;
                        case "275": inv.ArtifactTrove += item.Stack; break;
                        case "791": inv.GoldenCoconut += item.Stack; break;
                        case "MysteryBox": inv.MysteryBox += item.Stack; break;
                        case "GoldenMysteryBox": inv.GoldenMysteryBox += item.Stack; break;
                    }
                }
                inv.TotalInInventory = inv.Geode + inv.FrozenGeode + inv.MagmaGeode + inv.OmniGeode
                    + inv.ArtifactTrove + inv.GoldenCoconut + inv.MysteryBox + inv.GoldenMysteryBox;
            }
            catch { }
            return inv;
        }

        private static void CollectSpecialOrders(Farmer p, RawGameState state)
        {
            try
            {
                var orders = p.team?.specialOrders;
                if (orders is null) return;
                foreach (var order in orders)
                {
                    if (order is null) continue;
                    if (order.questState.Value == SpecialOrderStatus.Failed) continue;
                    var rawOrder = new RawSpecialOrder
                    {
                        QuestKey = order.questKey.Value ?? "",
                        Title = order.GetName() ?? order.questKey.Value ?? "",
                        Requester = order.requester.Value ?? "",
                        OrderType = string.Equals(order.orderType.Value, "Qi", StringComparison.OrdinalIgnoreCase) ? "Qi" : "Town",
                        DaysLeft = order.GetDaysLeft(),
                        IsComplete = order.questState.Value == SpecialOrderStatus.Complete
                    };
                    if (order.objectives is not null)
                    {
                        foreach (var obj in order.objectives)
                        {
                            if (obj is null) continue;
                            try
                            {
                                rawOrder.Objectives.Add(new RawSpecialOrderObjective
                                {
                                    Description = obj.GetDescription() ?? "",
                                    CurrentCount = obj.GetCount(),
                                    MaxCount = obj.GetMaxCount()
                                });
                            }
                            catch { }
                        }
                    }
                    state.SpecialOrders.Add(rawOrder);
                }
            }
            catch { }
        }

        private static void CollectFishCaught(Farmer p, RawGameState state)
        {
            try
            {
                if (p.fishCaught is null) return;
                foreach (var key in p.fishCaught.Keys)
                {
                    if (!string.IsNullOrEmpty(key))
                        state.FishCaughtIds.Add(key);
                }
            }
            catch { }
        }

        private static void CollectFarmhands(RawGameState state)
        {
            try
            {
                var onlineIds = new HashSet<long>();
                foreach (var online in Game1.getOnlineFarmers())
                {
                    if (online is not null)
                        onlineIds.Add(online.UniqueMultiplayerID);
                }
                foreach (var f in Game1.getAllFarmers())
                {
                    if (f is null) continue;
                    var upgrading = f.toolBeingUpgraded.Value;
                    state.Farmhands.Add(new RawFarmhandInfo
                    {
                        Name = f.Name ?? "",
                        IsMainPlayer = f.IsMainPlayer,
                        IsOnline = onlineIds.Contains(f.UniqueMultiplayerID),
                        Location = f.currentLocation?.DisplayName ?? f.currentLocation?.Name ?? "",
                        Money = f.Money,
                        Health = f.health,
                        MaxHealth = f.maxHealth,
                        Stamina = (int)Math.Round(f.Stamina),
                        MaxStamina = f.MaxStamina,
                        ToolUpgrading = upgrading is not null ? (upgrading.DisplayName ?? upgrading.Name ?? "") : "",
                        ToolDaysLeft = upgrading is not null ? f.daysLeftForToolUpgrade.Value : 0,
                        FishCaughtCount = f.fishCaught?.Count() ?? 0,
                        QuestsCount = f.questLog?.Count(q => q is not null && !q.completed.Value) ?? 0
                    });
                }
            }
            catch { }
        }

        private void ApplyGodEditOnMainThread(GodEditRequest req)
        {
            if (!Context.IsWorldReady || Game1.player is null) return;
            // The farm can change between queuing the edit and the next game tick.
            if (req.SaveFolder is not null && req.SaveFolder != Constants.SaveFolderName) return;
            var p = Game1.player;

            if (req.Money.HasValue)
                p.Money = Math.Clamp(req.Money.Value, 0, 999_999_999);
            if (req.MoneyDelta.HasValue)
                p.Money = Math.Clamp(p.Money + req.MoneyDelta.Value, 0, 999_999_999);
            if (req.TotalMoneyEarned.HasValue)
                p.totalMoneyEarned = (uint)Math.Clamp(req.TotalMoneyEarned.Value, p.Money, 999_999_999);
            if (req.QiGems.HasValue)
                p.QiGems = Math.Clamp(req.QiGems.Value, 0, 999_999);
            if (req.ClubCoins.HasValue)
                p.clubCoins = Math.Clamp(req.ClubCoins.Value, 0, 999_999);

            if (req.MaxStamina.HasValue)
                p.maxStamina.Value = Math.Clamp(req.MaxStamina.Value, 50, 5000);
            if (req.Stamina.HasValue)
                p.Stamina = Math.Clamp(req.Stamina.Value, 0, p.MaxStamina);
            if (req.MaxHealth.HasValue)
                p.maxHealth = Math.Clamp(req.MaxHealth.Value, 50, 5000);
            if (req.Health.HasValue)
                p.health = Math.Clamp(req.Health.Value, 1, p.maxHealth);
            if (req.RefillVitals == true)
            {
                p.Stamina = p.MaxStamina;
                p.health = p.maxHealth;
            }

            if (req.MaxItems.HasValue)
            {
                int target = Math.Clamp(req.MaxItems.Value, 12, 36);
                if (target > p.MaxItems)
                    p.increaseBackpackSize(target - p.MaxItems);
                else
                    p.MaxItems = target;
            }

            if (req.FarmingLevel.HasValue) SetSkillLevel(p, Farmer.farmingSkill, req.FarmingLevel.Value);
            if (req.MiningLevel.HasValue) SetSkillLevel(p, Farmer.miningSkill, req.MiningLevel.Value);
            if (req.ForagingLevel.HasValue) SetSkillLevel(p, Farmer.foragingSkill, req.ForagingLevel.Value);
            if (req.FishingLevel.HasValue) SetSkillLevel(p, Farmer.fishingSkill, req.FishingLevel.Value);
            if (req.CombatLevel.HasValue) SetSkillLevel(p, Farmer.combatSkill, req.CombatLevel.Value);

            if (!string.IsNullOrWhiteSpace(req.PlayerName))
                p.Name = req.PlayerName.Trim();
            if (!string.IsNullOrWhiteSpace(req.FarmName))
                p.farmName.Value = req.FarmName.Trim();

            if (req.TimeOfDay.HasValue)
            {
                int t = Math.Clamp(req.TimeOfDay.Value, 600, 2550);
                // Align minutes to valid 00..50
                int hr = t / 100;
                int min = Math.Clamp((t % 100) / 10 * 10, 0, 50);
                Game1.timeOfDay = hr * 100 + min;
                _frozenTimeOfDay = Game1.timeOfDay;
            }
            if (req.FreezeTime.HasValue)
            {
                _timeFrozen = req.FreezeTime.Value;
                _frozenTimeOfDay = Game1.timeOfDay;
            }
            if (!string.IsNullOrWhiteSpace(req.WeatherTomorrow))
            {
                Game1.weatherForTomorrow = req.WeatherTomorrow.Trim();
            }

            RecordGodModeAction(SummarizeGodEdit(req));
        }

        private static string SummarizeGodEdit(GodEditRequest req)
        {
            var parts = new List<string>();
            if (req.Money.HasValue) parts.Add($"money={req.Money.Value}");
            if (req.MoneyDelta.HasValue) parts.Add($"moneyDelta={req.MoneyDelta.Value}");
            if (req.TotalMoneyEarned.HasValue) parts.Add("totalMoneyEarned");
            if (req.QiGems.HasValue) parts.Add($"qiGems={req.QiGems.Value}");
            if (req.ClubCoins.HasValue) parts.Add($"clubCoins={req.ClubCoins.Value}");
            if (req.Stamina.HasValue || req.MaxStamina.HasValue) parts.Add("stamina");
            if (req.Health.HasValue || req.MaxHealth.HasValue) parts.Add("health");
            if (req.RefillVitals == true) parts.Add("refillVitals");
            if (req.MaxItems.HasValue) parts.Add($"maxItems={req.MaxItems.Value}");
            if (req.FarmingLevel.HasValue || req.MiningLevel.HasValue || req.ForagingLevel.HasValue || req.FishingLevel.HasValue || req.CombatLevel.HasValue)
                parts.Add("skills");
            if (!string.IsNullOrWhiteSpace(req.PlayerName)) parts.Add("playerName");
            if (!string.IsNullOrWhiteSpace(req.FarmName)) parts.Add("farmName");
            if (req.TimeOfDay.HasValue) parts.Add($"time={req.TimeOfDay.Value}");
            if (req.FreezeTime.HasValue) parts.Add($"freezeTime={req.FreezeTime.Value}");
            if (!string.IsNullOrWhiteSpace(req.WeatherTomorrow)) parts.Add($"weather={req.WeatherTomorrow.Trim()}");
            return parts.Count > 0 ? "god_edit: " + string.Join(", ", parts) : "god_edit";
        }

        private static void SetSkillLevel(Farmer p, int skillIndex, int rawLevel)
        {
            int lv = Math.Clamp(rawLevel, 0, 10);
            switch (skillIndex)
            {
                case Farmer.farmingSkill: p.farmingLevel.Value = lv; break;
                case Farmer.miningSkill: p.miningLevel.Value = lv; break;
                case Farmer.foragingSkill: p.foragingLevel.Value = lv; break;
                case Farmer.fishingSkill: p.fishingLevel.Value = lv; break;
                case Farmer.combatSkill: p.combatLevel.Value = lv; break;
            }
            if (p.experiencePoints.Count > skillIndex)
                p.experiencePoints[skillIndex] = SkillXpThresholds[lv];
        }

        private void StartGateway()
        {
            try
            {
                _listener = new HttpListener();
                _listener.Prefixes.Add($"http://127.0.0.1:{GatewayPort}/");
                _listener.Start();
                _running = true;

                _serverThread = new Thread(ServeLoop) { IsBackground = true, Name = "JunimoBox-Gateway" };
                _serverThread.Start();

                _pushThread = new Thread(PushLoop) { IsBackground = true, Name = "JunimoBox-Push" };
                _pushThread.Start();
            }
            catch (Exception ex)
            {
                Monitor.Log($"JunimoBox Companion gateway failed to bind 127.0.0.1:{GatewayPort}: {ex.Message}", LogLevel.Warn);
            }
        }

        private void PushLoop()
        {
            long lastPushedSeq = -1;
            while (_running)
            {
                _pushSignal.WaitOne(1500);
                if (!_running) break;

                var url = Volatile.Read(ref _pushUrl);
                if (string.IsNullOrEmpty(url)) continue;

                var snap = Volatile.Read(ref _snapshot);
                long seq = snap.Seq;
                if (seq == lastPushedSeq) continue;

                var bytes = snap.Bytes;
                try
                {
                    using var content = new ByteArrayContent(bytes);
                    content.Headers.ContentType = new System.Net.Http.Headers.MediaTypeHeaderValue("application/json");
                    using var resp = _pushClient.PostAsync(url, content).GetAwaiter().GetResult();
                    if (resp.IsSuccessStatusCode)
                        lastPushedSeq = seq;
                }
                catch
                {
                    // Silent backoff if JunimoBox closed or restarted
                }
            }
        }

        private void ServeLoop()
        {
            while (_running && _listener is { IsListening: true })
            {
                try
                {
                    var ctx = _listener.GetContext();
                    ThreadPool.QueueUserWorkItem(_ => HandleRequest(ctx));
                }
                catch
                {
                    if (!_running) break;
                }
            }
        }

        private void HandleRequest(HttpListenerContext ctx)
        {
            try
            {
                ctx.Response.KeepAlive = true;
                var method = ctx.Request.HttpMethod;
                var path = ctx.Request.Url?.AbsolutePath ?? "/";

                // 1. Fast Health Check & Capability Handshake
                if (method == "GET" && (path == "/v1/health" || path == "/v1/handshake"))
                {
                    WriteJson(ctx.Response, 200, new
                    {
                        ok = true,
                        protocolVersion = GatewayProtocolVersion,
                        modVersion = ModVersion,
                        capabilities = SupportedCapabilities,
                        configMode = _configMode,
                        saveLoaded = Context.IsWorldReady,
                        saveFolder = Constants.SaveFolderName ?? "",
                        snapshotSeq = Volatile.Read(ref _snapshotSeq),
                        hudEnabled = _hudEnabled,
                        timeFrozen = _timeFrozen,
                        gmcmCount = _gmcm.RegisteredCount,
                        pauseWhenUnfocused = Game1.options?.pauseWhenOutOfFocus ?? true
                    });
                    return;
                }

                // 2. Lock-free Zero-Alloc State Snapshot (Conditional 304!)
                if (method == "GET" && path == "/v1/state")
                {
                    var snap = Volatile.Read(ref _snapshot);
                    long seq = snap.Seq;
                    var sinceStr = ctx.Request.QueryString["since"];
                    if (long.TryParse(sinceStr, out long since) && since == seq)
                    {
                        ctx.Response.StatusCode = 304;
                        ctx.Response.Headers["X-Snapshot-Seq"] = seq.ToString();
                        ctx.Response.ContentLength64 = 0;
                        ctx.Response.OutputStream.Close();
                        return;
                    }
                    var bytes = snap.Bytes;
                    ctx.Response.StatusCode = 200;
                    ctx.Response.ContentType = "application/json; charset=utf-8";
                    ctx.Response.Headers["X-Snapshot-Seq"] = seq.ToString();
                    ctx.Response.ContentLength64 = bytes.Length;
                    ctx.Response.OutputStream.Write(bytes, 0, bytes.Length);
                    ctx.Response.OutputStream.Close();
                    return;
                }

                // 3. Push Subscription Registration
                if (method == "POST" && path == "/v1/subscribe")
                {
                    var body = ReadBody(ctx.Request);
                    var req = JsonSerializer.Deserialize<SubscribeRequest>(body, JsonOpts);
                    if (req is not null && !string.IsNullOrWhiteSpace(req.PushUrl) && req.PushUrl.StartsWith("http://127.0.0.1:", StringComparison.Ordinal))
                    {
                        Volatile.Write(ref _pushUrl, req.PushUrl.Trim());
                        _pushSignal.Set();
                        WriteJson(ctx.Response, 200, new { ok = true });
                        return;
                    }
                    WriteJson(ctx.Response, 400, new { ok = false, error = "invalid loopback pushUrl" });
                    return;
                }

                // 4. Unified Real-Time God Editor (executes on GameLoop.UpdateTicked)
                if (method == "POST" && (path == "/v1/god/apply" || path == "/v1/god_edit"))
                {
                    if (!Context.IsWorldReady)
                    {
                        WriteJson(ctx.Response, 409, new { ok = false, error = "游戏尚未载入存档" });
                        return;
                    }
                    var body = ReadBody(ctx.Request);
                    var req = JsonSerializer.Deserialize<GodEditRequest>(body, JsonOpts);
                    if (req is null)
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "invalid payload" });
                        return;
                    }
                    if (req.SaveFolder is not null && req.SaveFolder != Constants.SaveFolderName)
                    {
                        WriteJson(ctx.Response, 409, new { ok = false, error = "The active save changed." });
                        return;
                    }
                    _mainThreadQueue.Enqueue(() => ApplyGodEditOnMainThread(req));
                    WriteJson(ctx.Response, 200, new { ok = true, queued = true });
                    return;
                }

                // 4b. God Mode Live Item Spawner (executes on GameLoop.UpdateTicked)
                if (method == "POST" && (path == "/v1/god/give" || path == "/v1/give_item"))
                {
                    if (!Context.IsWorldReady || Game1.player is null)
                    {
                        WriteJson(ctx.Response, 409, new { ok = false, error = "游戏尚未载入存档" });
                        return;
                    }
                    var body = ReadBody(ctx.Request);
                    var req = JsonSerializer.Deserialize<GiveItemRequest>(body, JsonOpts);
                    if (req is null || string.IsNullOrWhiteSpace(req.ItemId))
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "invalid itemId" });
                        return;
                    }
                    var itemId = req.ItemId.Trim();
                    int count = Math.Clamp(req.Count <= 0 ? 1 : req.Count, 1, 999);
                    int quality = req.Quality is 0 or 1 or 2 or 4 ? req.Quality : 0;
                    _mainThreadQueue.Enqueue(() =>
                    {
                        if (!Context.IsWorldReady || Game1.player is null) return;
                        var item = ItemRegistry.Create(itemId, count, quality, allowNull: true);
                        if (item is not null)
                        {
                            Game1.player.addItemByMenuIfNecessary(item);
                            Game1.playSound("coin");
                            RecordGodModeAction($"give_item: {itemId} x{count}");
                            MarkDirty(immediate: true);
                        }
                    });
                    WriteJson(ctx.Response, 200, new { ok = true, itemId, count, quality });
                    return;
                }

                // 4c. Live Game Item Catalog (reads ItemRegistry directly, including Mod items!)
                if (method == "GET" && path == "/v1/items")
                {
                    var tcs = new TaskCompletionSource<object>(TaskCreationOptions.RunContinuationsAsynchronously);
                    _mainThreadQueue.Enqueue(() =>
                    {
                        try
                        {
                            var list = new List<object>();
                            foreach (var typeDef in ItemRegistry.ItemTypes)
                            {
                                string prefix = typeDef.Identifier;
                                if (prefix is not ("(O)" or "(BC)" or "(W)" or "(H)" or "(B)" or "(T)"))
                                    continue;
                                foreach (var id in typeDef.GetAllIds())
                                {
                                    var data = typeDef.GetData(id);
                                    if (data is null || string.IsNullOrWhiteSpace(data.DisplayName)) continue;
                                    list.Add(new
                                    {
                                        qualifiedId = data.QualifiedItemId,
                                        displayName = data.DisplayName,
                                        category = prefix,
                                        price = 0
                                    });
                                }
                            }
                            tcs.TrySetResult(list);
                        }
                        catch
                        {
                            tcs.TrySetResult(Array.Empty<object>());
                        }
                    });
                    var ok = tcs.Task.Wait(TimeSpan.FromSeconds(3));
                    WriteJson(ctx.Response, 200, ok ? tcs.Task.Result : Array.Empty<object>());
                    return;
                }

                // 5. Unified Command Dispatch
                if (method == "POST" && path == "/v1/command")
                {
                    var body = ReadBody(ctx.Request);
                    var req = JsonSerializer.Deserialize<UnifiedCommandRequest>(body, JsonOpts);
                    if (req is null || string.IsNullOrWhiteSpace(req.Command))
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "missing command" });
                        return;
                    }
                    switch (req.Command.ToLowerInvariant())
                    {
                        case "refresh_snapshot":
                            _mainThreadQueue.Enqueue(CaptureRawSnapshot);
                            break;
                        case "toggle_hud":
                            _hudEnabled = !_hudEnabled;
                            _mainThreadQueue.Enqueue(CaptureRawSnapshot);
                            break;
                        case "set_hud":
                            _hudEnabled = req.BoolValue ?? false;
                            _mainThreadQueue.Enqueue(CaptureRawSnapshot);
                            break;
                        case "set_freeze_time":
                            _mainThreadQueue.Enqueue(() =>
                            {
                                _timeFrozen = req.BoolValue ?? false;
                                if (Context.IsWorldReady) _frozenTimeOfDay = Game1.timeOfDay;
                            });
                            break;
                        case "refill_vitals":
                            _mainThreadQueue.Enqueue(() => ApplyGodEditOnMainThread(new GodEditRequest { RefillVitals = true }));
                            break;
                        case "warp_home":
                            _mainThreadQueue.Enqueue(() =>
                            {
                                if (Context.IsWorldReady)
                                    Game1.warpFarmer("Farm", 64, 15, false);
                            });
                            break;
                        case "quick_sleep_exit":
                            _mainThreadQueue.Enqueue(StartQuickSleepAndExit);
                            break;
                        case "livephoto_saved":
                            // Closed payload: the desktop supplies only a one-use token,
                            // and text is picked from the running game's locale here.
                            var completionToken = req.StringValue;
                            _mainThreadQueue.Enqueue(() =>
                            {
                                if (!Context.IsWorldReady) return;
                                lock (_lpLock)
                                {
                                    if (!_lpSavedTokens.Consume(completionToken)) return;
                                }
                                _lpSavedKeyFrameOnly = req.BoolValue == true;
                                _lpSavedUntilUtc = DateTime.UtcNow.AddSeconds(3.2);
                            });
                            break;
                        case "hud_notify":
                            _mainThreadQueue.Enqueue(() =>
                            {
                                if (!Context.IsWorldReady || string.IsNullOrWhiteSpace(req.StringValue)) return;
                                int msgType = req.IntValue ?? HUDMessage.newQuest_type;
                                Game1.addHUDMessage(new HUDMessage(req.StringValue, msgType));
                            });
                            break;
                        case "set_pause_when_unfocused":
                            _mainThreadQueue.Enqueue(() =>
                            {
                                if (Game1.options is null) return;
                                bool target = req.BoolValue ?? true;
                                if (!target)
                                {
                                    if (_savedPauseWhenUnfocused is null)
                                        _savedPauseWhenUnfocused = Game1.options.pauseWhenOutOfFocus;
                                    Game1.options.pauseWhenOutOfFocus = false;
                                }
                                else
                                {
                                    Game1.options.pauseWhenOutOfFocus = _savedPauseWhenUnfocused ?? true;
                                    _savedPauseWhenUnfocused = null;
                                }
                            });
                            break;
                        default:
                            WriteJson(ctx.Response, 400, new { ok = false, error = $"unknown command: {req.Command}" });
                            return;
                    }
                    WriteJson(ctx.Response, 200, new { ok = true, hudEnabled = _hudEnabled, timeFrozen = _timeFrozen, pauseWhenUnfocused = Game1.options?.pauseWhenOutOfFocus ?? true });
                    return;
                }

                // 6. Unified Screenshot Capture (main-thread safe via UpdateTicked)
                if (method == "GET" && path == "/v1/screenshot")
                {
                    if (!Context.IsWorldReady)
                    {
                        WriteJson(ctx.Response, 409, new { ok = false, error = "游戏尚未载入存档" });
                        return;
                    }
                    var tcs = new TaskCompletionSource<string?>(TaskCreationOptions.RunContinuationsAsynchronously);
                    _mainThreadQueue.Enqueue(() =>
                    {
                        try
                        {
                            var name = $"junimobox_{DateTime.Now:yyyyMMdd_HHmmss}";
                            var savedPath = Game1.game1.takeMapScreenshot(1.0f, name, null);
                            tcs.TrySetResult(savedPath);
                        }
                        catch
                        {
                            tcs.TrySetResult(null);
                        }
                    });
                    var finished = tcs.Task.Wait(TimeSpan.FromSeconds(4));
                    var screenshotPath = finished ? tcs.Task.Result : null;
                    if (string.IsNullOrEmpty(screenshotPath))
                    {
                        WriteJson(ctx.Response, 500, new { ok = false, error = "screenshot capture timed out or failed" });
                        return;
                    }
                    WriteJson(ctx.Response, 200, new { ok = true, path = screenshotPath });
                    return;
                }

                // 6b. Live Photo Synchronized Countdown, Config & Capture Routes
                if (method == "GET" && path == "/v1/livephoto/status")
                {
                    object payload;
                    lock (_lpLock)
                    {
                        int cdRem = _lpPhase == "countdown"
                            ? Math.Max(0, (int)Math.Ceiling((_lpCountdownEndUtc - DateTime.UtcNow).TotalMilliseconds))
                            : 0;
                        int recEl = _lpPhase == "recording" || (_lpPhase == "countdown" && _lpMode == "stop_at_countdown")
                            ? Math.Max(0, (int)(DateTime.UtcNow - _lpRecStartUtc).TotalMilliseconds)
                            : 0;
                        payload = new
                        {
                            phase = _lpPhase,
                            countdownRemainingMs = cdRem,
                            countdownTotalMs = _lpCountdownTotalMs,
                            recordingElapsedMs = recEl,
                            recordingTotalMs = _lpRecTotalMs,
                            capturedFrames = _lpFrameQueue.Count,
                            mode = _lpMode,
                            hotkey = _lpHotkey.ToString(),
                            enabled = _lpEnabled,
                            readyJob = _lpReadyJob,
                            error = _lpLastError
                        };
                    }
                    WriteJson(ctx.Response, 200, payload);
                    return;
                }

                if (method == "POST" && path == "/v1/livephoto/start")
                {
                    if (!Context.IsWorldReady)
                    {
                        WriteJson(ctx.Response, 409, new { ok = false, error = "游戏尚未载入存档，请先进入游戏画面" });
                        return;
                    }
                    var req = JsonSerializer.Deserialize<LivePhotoStartDto>(ReadBody(ctx.Request), JsonOpts) ?? new LivePhotoStartDto();
                    _mainThreadQueue.Enqueue(() =>
                    {
                        StartLivePhotoCapture(
                            req.CountdownSec ?? _lpCountdownSec,
                            req.DurationSec ?? _lpDurationSec,
                            req.Fps ?? _lpFps,
                            req.Mode ?? _lpMode,
                            req.HideHud ?? _lpHideHud
                        );
                    });
                    WriteJson(ctx.Response, 200, new { ok = true });
                    return;
                }

                if (method == "POST" && path == "/v1/livephoto/cancel")
                {
                    lock (_lpLock) { CancelLivePhotoLocked(); }
                    WriteJson(ctx.Response, 200, new { ok = true });
                    return;
                }

                if (method == "POST" && path == "/v1/livephoto/config")
                {
                    var req = JsonSerializer.Deserialize<LivePhotoConfigDto>(ReadBody(ctx.Request), JsonOpts);
                    if (req is not null)
                    {
                        lock (_lpLock)
                        {
                            if (req.Enabled.HasValue) _lpEnabled = req.Enabled.Value;
                            if (!string.IsNullOrWhiteSpace(req.Hotkey) && Enum.TryParse<SButton>(req.Hotkey, true, out var btn))
                                _lpHotkey = btn;
                            if (req.CountdownSec.HasValue) _lpCountdownSec = Math.Clamp(req.CountdownSec.Value, 0f, 15f);
                            if (req.DurationSec.HasValue) _lpDurationSec = Math.Clamp(req.DurationSec.Value, 1f, 15f);
                            if (req.Fps.HasValue) _lpFps = Math.Clamp(req.Fps.Value, 10, 30);
                            if (!string.IsNullOrWhiteSpace(req.Mode))
                                _lpMode = string.Equals(req.Mode, "stop_at_countdown", StringComparison.OrdinalIgnoreCase)
                                    ? "stop_at_countdown"
                                    : "start_after_countdown";
                            if (req.HideHud.HasValue) _lpHideHud = req.HideHud.Value;
                        }
                    }
                    WriteJson(ctx.Response, 200, new { ok = true });
                    return;
                }

                if (method == "POST" && path == "/v1/livephoto/ack")
                {
                    var req = JsonSerializer.Deserialize<LivePhotoAckDto>(ReadBody(ctx.Request), JsonOpts);
                    lock (_lpLock)
                    {
                        if (_lpReadyJob is not null && (string.IsNullOrEmpty(req?.JobId) || _lpReadyJob.JobId == req.JobId))
                        {
                            _lpReadyJob = null;
                            if (_lpPhase == "ready") _lpPhase = "idle";
                        }
                    }
                    WriteJson(ctx.Response, 200, new { ok = true });
                    return;
                }

                // 7. GMCM Bridge (Unified under /v1/gmcm/* + legacy /gmcm/* compatibility)
                if (method == "GET" && (path == "/v1/gmcm/mods" || path == "/gmcm/mods"))
                {
                    WriteJson(ctx.Response, 200, _gmcm.OnGameThread(_gmcm.SnapshotAllMods));
                    return;
                }

                if (method == "POST" && (path == "/v1/gmcm/set" || path == "/gmcm/set"))
                {
                    var req = JsonSerializer.Deserialize<SetOptionRequest>(ReadBody(ctx.Request), JsonOpts);
                    if (req is null || string.IsNullOrWhiteSpace(req.ModId))
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "invalid payload" });
                        return;
                    }
                    var err = _gmcm.OnGameThread(() => _gmcm.SetOption(req.ModId, req.FieldId, req.Value));
                    WriteJson(ctx.Response, err is null ? 200 : 400, new { ok = err is null, applied = err is null, error = err });
                    return;
                }

                if (method == "POST" && (path == "/v1/gmcm/reset" || path == "/gmcm/reset"))
                {
                    var req = JsonSerializer.Deserialize<ResetModRequest>(ReadBody(ctx.Request), JsonOpts);
                    if (req is null || string.IsNullOrWhiteSpace(req.ModId))
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "invalid payload" });
                        return;
                    }
                    var err = _gmcm.OnGameThread(() => _gmcm.ResetMod(req.ModId));
                    WriteJson(ctx.Response, err is null ? 200 : 400, new { ok = err is null, applied = err is null, error = err });
                    return;
                }

                // 8. Misplaced Mod Resource / Terrain Reset (Reset Terrain Features + SMAPI bushreset)
                if (method == "POST" && path == "/v1/terrain/reset")
                {
                    if (!Context.IsWorldReady)
                    {
                        WriteJson(ctx.Response, 409, new { ok = false, error = "存档尚未加载，请先进入游戏存档后再执行地形清理。" });
                        return;
                    }
                    var req = JsonSerializer.Deserialize<TerrainResetReqDto>(ReadBody(ctx.Request), JsonOpts) ?? new TerrainResetReqDto();
                    var res = RunTerrainResetOnMainThread(req);
                    WriteJson(ctx.Response, res.Ok ? 200 : 500, res);
                    return;
                }

                WriteJson(ctx.Response, 404, new { ok = false, error = "not found" });
            }
            catch (Exception ex)
            {
                try { WriteJson(ctx.Response, 500, new { ok = false, error = ex.Message }); } catch { }
            }
        }

        private TerrainResetRespDto RunTerrainResetOnMainThread(TerrainResetReqDto req)
        {
            var result = new TerrainResetRespDto { DryRun = req.DryRun };
            using var done = new ManualResetEventSlim(false);
            _mainThreadQueue.Enqueue(() =>
            {
                try
                {
                    var locs = string.Equals(req.Scope, "all", StringComparison.OrdinalIgnoreCase)
                        ? Game1.locations.Where(l => l is not null).ToList()
                        : (Game1.currentLocation is not null ? new List<GameLocation> { Game1.currentLocation } : new List<GameLocation>());

                    foreach (var loc in locs)
                    {
                        result.LocationsScanned++;
                        int mapW = loc.Map?.Layers.FirstOrDefault()?.LayerWidth ?? 0;
                        int mapH = loc.Map?.Layers.FirstOrDefault()?.LayerHeight ?? 0;
                        if (mapW <= 0 || mapH <= 0) continue;

                        bool IsOutOfBounds(float tx, float ty) => tx < 0 || ty < 0 || tx >= mapW || ty >= mapH;
                        bool IsWaterMisplaced(int tx, int ty)
                        {
                            if (!req.CleanWaterBlocked) return false;
                            try { return loc.isWaterTile(tx, ty); } catch { return false; }
                        }

                        // 1. Bushes reset (SMAPI debug bushreset / Reset Terrain Features; protects player tea saplings)
                        if (req.ResetBushes)
                        {
                            var toRemoveBushes = new List<StardewValley.TerrainFeatures.LargeTerrainFeature>();
                            foreach (var ltf in loc.largeTerrainFeatures)
                            {
                                if (ltf is StardewValley.TerrainFeatures.Bush bush)
                                {
                                    if (bush.size.Value == StardewValley.TerrainFeatures.Bush.greenTeaBush)
                                        continue;
                                    toRemoveBushes.Add(ltf);
                                }
                            }
                            result.BushesReset += toRemoveBushes.Count;
                            if (!req.DryRun && toRemoveBushes.Count > 0)
                            {
                                foreach (var b in toRemoveBushes)
                                    loc.largeTerrainFeatures.Remove(b);
                                try { loc.loadObjects(); } catch { }
                            }
                        }

                        // 2. Out-of-bounds / misplaced terrainFeatures (trees, grass, hoe dirt, flooring)
                        if (req.CleanOutOfBoundsTerrain)
                        {
                            var badKeys = new List<Vector2>();
                            foreach (var pair in loc.terrainFeatures.Pairs)
                            {
                                var k = pair.Key;
                                if (IsOutOfBounds(k.X, k.Y) || IsWaterMisplaced((int)k.X, (int)k.Y))
                                    badKeys.Add(k);
                            }
                            result.TerrainCleaned += badKeys.Count;
                            if (!req.DryRun)
                            {
                                foreach (var k in badKeys)
                                    loc.terrainFeatures.Remove(k);
                            }
                        }

                        // 3. Out-of-bounds / misplaced resourceClumps (stumps, logs, boulders)
                        if (req.CleanOutOfBoundsClumps)
                        {
                            var badClumps = new List<StardewValley.TerrainFeatures.ResourceClump>();
                            foreach (var rc in loc.resourceClumps)
                            {
                                var t = rc.Tile;
                                if (IsOutOfBounds(t.X, t.Y) || IsWaterMisplaced((int)t.X, (int)t.Y))
                                    badClumps.Add(rc);
                            }
                            result.ClumpsCleaned += badClumps.Count;
                            if (!req.DryRun)
                            {
                                foreach (var rc in badClumps)
                                    loc.resourceClumps.Remove(rc);
                            }
                        }

                        // 4. Out-of-bounds / misplaced objects (debris, weeds, leftover mod props)
                        if (req.CleanOutOfBoundsObjects)
                        {
                            var badObjs = new List<Vector2>();
                            foreach (var pair in loc.objects.Pairs)
                            {
                                var k = pair.Key;
                                if (IsOutOfBounds(k.X, k.Y) || IsWaterMisplaced((int)k.X, (int)k.Y))
                                    badObjs.Add(k);
                            }
                            result.ObjectsCleaned += badObjs.Count;
                            if (!req.DryRun)
                            {
                                foreach (var k in badObjs)
                                    loc.objects.Remove(k);
                            }
                        }
                    }

                    result.Ok = true;
                    string verb = req.DryRun ? "扫描完成" : "清理完成";
                    result.Summary = $"{verb}：检查 {result.LocationsScanned} 张地图 · 灌木 {result.BushesReset} · 越界地形 {result.TerrainCleaned} · 越界资源块 {result.ClumpsCleaned} · 越界杂物 {result.ObjectsCleaned}";
                    if (!req.DryRun)
                        Monitor.Log($"JunimoBox TerrainReset: {result.Summary}", LogLevel.Info);
                }
                catch (Exception ex)
                {
                    result.Ok = false;
                    result.Error = ex.Message;
                }
                finally
                {
                    done.Set();
                }
            });
            if (!done.Wait(TimeSpan.FromSeconds(4)))
            {
                result.Ok = false;
                result.Error = "主线程执行超时（请确保游戏未处于完全冻结状态）";
            }
            return result;
        }

        private static string ReadBody(HttpListenerRequest req)
        {
            const int MaxBodyBytes = 1024 * 1024;
            if (req.ContentLength64 > MaxBodyBytes)
                throw new InvalidOperationException("Request body exceeds 1 MiB limit.");
            using var ms = new MemoryStream();
            var buf = new byte[8192];
            int total = 0;
            int read;
            while ((read = req.InputStream.Read(buf, 0, Math.Min(buf.Length, MaxBodyBytes - total + 1))) > 0)
            {
                total += read;
                if (total > MaxBodyBytes)
                    throw new InvalidOperationException("Request body exceeds 1 MiB limit.");
                ms.Write(buf, 0, read);
            }
            return Encoding.UTF8.GetString(ms.GetBuffer(), 0, (int)ms.Length);
        }

        private static void WriteJson(HttpListenerResponse resp, int status, object payload)
        {
            var bytes = JsonSerializer.SerializeToUtf8Bytes(payload, JsonOpts);
            resp.StatusCode = status;
            resp.ContentType = "application/json; charset=utf-8";
            resp.ContentLength64 = bytes.Length;
            resp.OutputStream.Write(bytes, 0, bytes.Length);
            resp.OutputStream.Close();
        }

        private static string FormatTime(int t) => $"{(t / 100) % 24:D2}:{t % 100:D2}";

        protected override void Dispose(bool disposing)
        {
            _running = false;
            try { _pushSignal.Set(); } catch { }
            try { _listener?.Stop(); _listener?.Close(); } catch { }
            try { _pushClient.Dispose(); } catch { }
            try { _pushSignal.Dispose(); } catch { }
            base.Dispose(disposing);
        }
    }

    // ==================== Raw Telemetry DTOs (Zero Computation in C#) ====================

    internal sealed class RawGameState
    {
        public long SnapshotSeq { get; set; }
        public long CapturedAtUnix { get; set; }
        public bool IsLoaded { get; set; }
        public bool IsPaused { get; set; }
        public bool IsMultiplayer { get; set; }
        public bool HudEnabled { get; set; }
        public bool TimeFrozen { get; set; }
        public int LoadedModCount { get; set; }

        public string SaveFolder { get; set; } = "";
        public string PlayerName { get; set; } = "";
        public string FarmName { get; set; } = "";
        public int FarmType { get; set; }
        public int Year { get; set; }
        public string Season { get; set; } = "spring";
        public int DayOfMonth { get; set; }
        public int DayOfWeek { get; set; }
        public int TimeOfDay { get; set; }
        public string CurrentLocation { get; set; } = "";

        public double DailyLuck { get; set; }
        public int LuckLevel { get; set; }
        public string WeatherToday { get; set; } = "Sun";
        public string WeatherTomorrow { get; set; } = "Sun";
        public string WeatherIslandTomorrow { get; set; } = "Sun";
        public bool IsGreenRainTomorrow { get; set; }

        public string FestivalToday { get; set; } = "";
        public bool IsWeddingToday { get; set; }
        public bool TravelingCartToday { get; set; }
        public bool BooksellerToday { get; set; }
        public bool QueenOfSauceToday { get; set; }
        public List<string> BirthdayNpcs { get; set; } = new();

        public int Money { get; set; }
        public uint TotalMoneyEarned { get; set; }
        public int QiGems { get; set; }
        public int ClubCoins { get; set; }
        public int Stamina { get; set; }
        public int MaxStamina { get; set; }
        public int Health { get; set; }
        public int MaxHealth { get; set; }
        public int MaxItems { get; set; }
        public int FarmingLevel { get; set; }
        public int MiningLevel { get; set; }
        public int ForagingLevel { get; set; }
        public int FishingLevel { get; set; }
        public int CombatLevel { get; set; }
        public int DeepestMineLevel { get; set; }
        public int StardropsFound { get; set; }
        public int GoldenWalnuts { get; set; }
        public int MuseumDonations { get; set; }
        public bool IsJojaMember { get; set; }

        public int ShippingBinCount { get; set; }
        public long ShippingBinValue { get; set; }
        public int FarmCropsTotal { get; set; }
        public int FarmCropsReady { get; set; }
        public int FarmCropsNeedWater { get; set; }
        public int GreenhouseCropsTotal { get; set; }
        public int GreenhouseCropsReady { get; set; }
        public int MachinesReady { get; set; }
        public int MachinesWorking { get; set; }
        public int AnimalsTotal { get; set; }
        public int AnimalsUnpetted { get; set; }
        public int AnimalsProduceReady { get; set; }

        public List<RawBundleRoom> BundleRooms { get; set; } = new();
        public List<RawBundleInfo> Bundles { get; set; } = new();
        public List<RawNpcInfo> Npcs { get; set; } = new();
        public List<RawQuestInfo> Quests { get; set; } = new();
        public List<RawOwnedItem> OwnedItems { get; set; } = new();

        public ulong GameSeed { get; set; }
        public uint DaysPlayed { get; set; }
        public RawToolUpgrade? ToolBeingUpgraded { get; set; }
        public RawGeodeInventory Geodes { get; set; } = new();
        public List<RawSpecialOrder> SpecialOrders { get; set; } = new();
        public List<string> FishCaughtIds { get; set; } = new();
        public List<RawFarmhandInfo> Farmhands { get; set; } = new();
        public RawGodModeAudit GodModeAudit { get; set; } = new();
    }

    internal sealed class RawToolUpgrade
    {
        public string ToolName { get; set; } = "";
        public string DisplayName { get; set; } = "";
        public int UpgradeLevel { get; set; }
        public int DaysLeft { get; set; }
        public bool ReadyToPickup { get; set; }
    }

    internal sealed class RawGeodeInventory
    {
        public int Geode { get; set; }
        public int FrozenGeode { get; set; }
        public int MagmaGeode { get; set; }
        public int OmniGeode { get; set; }
        public int ArtifactTrove { get; set; }
        public int GoldenCoconut { get; set; }
        public int MysteryBox { get; set; }
        public int GoldenMysteryBox { get; set; }
        public int TotalInInventory { get; set; }
        public int TotalCracked { get; set; }
    }

    internal sealed class RawSpecialOrderObjective
    {
        public string Description { get; set; } = "";
        public int CurrentCount { get; set; }
        public int MaxCount { get; set; }
    }

    internal sealed class RawSpecialOrder
    {
        public string QuestKey { get; set; } = "";
        public string Title { get; set; } = "";
        public string Requester { get; set; } = "";
        public string OrderType { get; set; } = "Town";
        public int DaysLeft { get; set; }
        public bool IsComplete { get; set; }
        public List<RawSpecialOrderObjective> Objectives { get; set; } = new();
    }

    internal sealed class RawFarmhandInfo
    {
        public string Name { get; set; } = "";
        public bool IsMainPlayer { get; set; }
        public bool IsOnline { get; set; }
        public string Location { get; set; } = "";
        public int Money { get; set; }
        public int Health { get; set; }
        public int MaxHealth { get; set; }
        public int Stamina { get; set; }
        public int MaxStamina { get; set; }
        public string ToolUpgrading { get; set; } = "";
        public int ToolDaysLeft { get; set; }
        public int FishCaughtCount { get; set; }
        public int QuestsCount { get; set; }
    }

    internal sealed class RawGodModeAudit
    {
        public bool Used { get; set; }
        public int ActionCount { get; set; }
        public string LastAction { get; set; } = "";
        public string LastUtc { get; set; } = "";
    }

    internal sealed class RawOwnedItem
    {
        public string ItemId { get; set; } = "";
        public string Name { get; set; } = "";
        public string DisplayName { get; set; } = "";
        public int BagCount { get; set; }
        public int ChestCount { get; set; }
    }

    internal sealed class RawBundleRoom
    {
        public int RoomId { get; set; }
        public bool Complete { get; set; }
    }

    internal sealed class RawBundleInfo
    {
        public int BundleId { get; set; }
        public string RoomKey { get; set; } = "";
        public string Name { get; set; } = "";
        public int RequiredCount { get; set; }
        public int CompletedSlots { get; set; }
        public bool IsComplete { get; set; }
        public List<RawBundleItem> Items { get; set; } = new();
    }

    internal sealed class RawBundleItem
    {
        public string ItemId { get; set; } = "";
        public string DisplayName { get; set; } = "";
        public int Count { get; set; }
        public int Quality { get; set; }
        public bool Submitted { get; set; }
    }

    internal sealed class RawNpcInfo
    {
        public string Name { get; set; } = "";
        public string DisplayName { get; set; } = "";
        public int Points { get; set; }
        public int Hearts { get; set; }
        public int MaxHearts { get; set; }
        public bool TalkedToday { get; set; }
        public int GiftsToday { get; set; }
        public int GiftsThisWeek { get; set; }
        public string BirthdaySeason { get; set; } = "";
        public int BirthdayDay { get; set; }
        public bool IsBirthdayToday { get; set; }
        public string Status { get; set; } = "";
        public string Location { get; set; } = "";
    }

    internal sealed class RawQuestInfo
    {
        public string Title { get; set; } = "";
        public string Description { get; set; } = "";
        public string Objective { get; set; } = "";
        public int DaysLeft { get; set; }
    }

    // ==================== Gateway Request DTOs ====================

    internal sealed class SubscribeRequest
    {
        public string PushUrl { get; set; } = "";
    }

    internal sealed class UnifiedCommandRequest
    {
        public string Command { get; set; } = "";
        public bool? BoolValue { get; set; }
        public int? IntValue { get; set; }
        public string? StringValue { get; set; }
    }

    internal sealed class GiveItemRequest
    {
        public string ItemId { get; set; } = "";
        public int Count { get; set; } = 1;
        public int Quality { get; set; } = 0;
    }

    internal sealed class GodEditRequest
    {
        public string? SaveFolder { get; set; }
        public int? Money { get; set; }
        public int? MoneyDelta { get; set; }
        public long? TotalMoneyEarned { get; set; }
        public int? QiGems { get; set; }
        public int? ClubCoins { get; set; }
        public int? Stamina { get; set; }
        public int? MaxStamina { get; set; }
        public int? Health { get; set; }
        public int? MaxHealth { get; set; }
        public bool? RefillVitals { get; set; }
        public int? MaxItems { get; set; }
        public int? FarmingLevel { get; set; }
        public int? MiningLevel { get; set; }
        public int? ForagingLevel { get; set; }
        public int? FishingLevel { get; set; }
        public int? CombatLevel { get; set; }
        public string? PlayerName { get; set; }
        public string? FarmName { get; set; }
        public int? TimeOfDay { get; set; }
        public bool? FreezeTime { get; set; }
        public string? WeatherTomorrow { get; set; }
    }

    internal sealed class SetOptionRequest
    {
        public string ModId { get; set; } = "";
        public string FieldId { get; set; } = "";
        public JsonElement Value { get; set; }
    }

    internal sealed class ResetModRequest
    {
        public string ModId { get; set; } = "";
    }

    // ==================== Embedded GMCM Bridge API ====================

    internal sealed class ModConfigRecord
    {
        public IManifest Manifest { get; }
        public Action Reset { get; }
        public Action Save { get; }
        public List<OptionEntry> Options { get; } = new();
        public List<Action<string, object>> ChangeHandlers { get; } = new();
        public string CurrentPageId { get; set; } = "";
        public bool TitleOnly { get; set; }

        public ModConfigRecord(IManifest manifest, Action reset, Action save)
        {
            Manifest = manifest;
            Reset = reset;
            Save = save;
        }
    }

    internal sealed class OptionEntry
    {
        public string FieldId { get; init; } = "";
        public string Kind { get; init; } = "text";
        public Func<string> Name { get; init; } = () => "";
        public Func<string>? Tooltip { get; init; }
        public Func<object?>? Getter { get; init; }
        public Action<JsonElement>? Setter { get; init; }
        public Action? AfterSave { get; init; }
        public bool TitleOnly { get; set; }
        public double? Min { get; init; }
        public double? Max { get; init; }
        public double? Interval { get; init; }
        public string[]? AllowedValues { get; init; }
        public Func<string, string>? FormatChoice { get; init; }
    }

    public sealed class GmcmBridgeApi : IGenericModConfigMenuApi
    {
        private readonly object _lock = new();
        private readonly Dictionary<string, ModConfigRecord> _mods = new(StringComparer.OrdinalIgnoreCase);
        private readonly ConcurrentQueue<Action> _mainThreadQueue = new();

        public int RegisteredCount { get { lock (_lock) { return _mods.Count + _native.Keys.Count(id => !_mods.ContainsKey(id)); } } }

        // HTTP workers must not read a mod's state or invoke any GMCM delegate.
        // Bound the wait below the desktop's read timeout. Cancel work that has
        // not started; a delayed game tick must never apply a timed-out edit.
        internal T OnGameThread<T>(Func<T> action, int timeoutMs = 950)
        {
            var done = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
            int pending = 1;
            _mainThreadQueue.Enqueue(() =>
            {
                if (Interlocked.Exchange(ref pending, 0) == 0) return;
                try { done.TrySetResult(action()); }
                catch (Exception ex) { done.TrySetException(ex); }
            });
            try { return done.Task.WaitAsync(TimeSpan.FromMilliseconds(timeoutMs)).GetAwaiter().GetResult(); }
            catch (TimeoutException) when (!done.Task.IsCompleted)
            {
                if (Interlocked.Exchange(ref pending, 0) == 1)
                    throw new TimeoutException("GMCM request cancelled before the next game tick.");
                throw new TimeoutException("GMCM callback started but did not confirm completion in time.");
            }
        }

        public void DrainMainThreadActions()
        {
            while (_mainThreadQueue.TryDequeue(out var act)) act();
        }

        public void Register(IManifest mod, Action reset, Action save, bool titleScreenOnly = false)
        {
            lock (_lock)
            {
                _native.Remove(mod.UniqueID);
                _mods[mod.UniqueID] = new ModConfigRecord(mod, reset, save) { TitleOnly = titleScreenOnly };
            }
        }

        public void Unregister(IManifest mod)
        {
            lock (_lock) { _mods.Remove(mod.UniqueID); _native.Remove(mod.UniqueID); }
        }

        public void AddSectionTitle(IManifest mod, Func<string> text, Func<string>? tooltip = null)
            => AddOpt(mod, new OptionEntry { FieldId = NextId(mod, null), Kind = "section", Name = text, Tooltip = tooltip });

        public void AddSubHeader(IManifest mod, Func<string> text)
            => AddOpt(mod, new OptionEntry { FieldId = NextId(mod, null), Kind = "section", Name = text });

        public void AddParagraph(IManifest mod, Func<string> text)
            => AddOpt(mod, new OptionEntry { FieldId = NextId(mod, null), Kind = "paragraph", Name = text });

        public void AddImage(IManifest mod, Func<Texture2D> texture, Rectangle? texturePixelArea = null, int scale = Game1.pixelZoom) { }

        public void AddBoolOption(IManifest mod, Func<bool> getValue, Action<bool> setValue, Func<string> name, Func<string>? tooltip = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id, Kind = "bool", Name = name, Tooltip = tooltip,
                Getter = () => getValue(),
                Setter = el =>
                {
                    var v = el.ValueKind == JsonValueKind.String ? bool.Parse(el.GetString() ?? "") : el.GetBoolean();
                    setValue(v);
                    NotifyChanged(mod.UniqueID, id, v);
                }
            });
        }

        public void AddNumberOption(IManifest mod, Func<int> getValue, Action<int> setValue, Func<string> name, Func<string>? tooltip = null, int? min = null, int? max = null, int? interval = null, Func<int, string>? formatValue = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id, Kind = "int", Name = name, Tooltip = tooltip, Min = min, Max = max, Interval = interval,
                Getter = () => getValue(),
                Setter = el =>
                {
                    int v = el.ValueKind == JsonValueKind.Number ? (int)Math.Round(el.GetDouble()) : int.Parse(el.GetString() ?? "0");
                    setValue(v);
                    NotifyChanged(mod.UniqueID, id, v);
                }
            });
        }

        public void AddNumberOption(IManifest mod, Func<float> getValue, Action<float> setValue, Func<string> name, Func<string>? tooltip = null, float? min = null, float? max = null, float? interval = null, Func<float, string>? formatValue = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id, Kind = "float", Name = name, Tooltip = tooltip, Min = min, Max = max, Interval = interval,
                Getter = () => getValue(),
                Setter = el =>
                {
                    float v = el.ValueKind == JsonValueKind.Number ? (float)el.GetDouble() : float.Parse(el.GetString() ?? "0");
                    setValue(v);
                    NotifyChanged(mod.UniqueID, id, v);
                }
            });
        }

        public void AddTextOption(IManifest mod, Func<string> getValue, Action<string> setValue, Func<string> name, Func<string>? tooltip = null, string[]? allowedValues = null, Func<string, string>? formatAllowedValue = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id, Kind = "text", Name = name, Tooltip = tooltip, AllowedValues = allowedValues,
                FormatChoice = formatAllowedValue,
                Getter = () => getValue(),
                Setter = el =>
                {
                    var v = el.GetString() ?? "";
                    if (allowedValues is { Length: > 0 } && !allowedValues.Contains(v))
                        throw new ArgumentException("Invalid GMCM choice.");
                    setValue(v);
                    NotifyChanged(mod.UniqueID, id, v);
                }
            });
        }

        public void AddKeybind(IManifest mod, Func<SButton> getValue, Action<SButton> setValue, Func<string> name, Func<string>? tooltip = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id, Kind = "keybind", Name = name, Tooltip = tooltip,
                Getter = () => getValue().ToString(),
                Setter = el =>
                {
                    var btn = Enum.Parse<SButton>(el.GetString() ?? "", true);
                    setValue(btn);
                    NotifyChanged(mod.UniqueID, id, btn);
                }
            });
        }

        public void AddKeybindList(IManifest mod, Func<KeybindList> getValue, Action<KeybindList> setValue, Func<string> name, Func<string>? tooltip = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id, Kind = "keybind", Name = name, Tooltip = tooltip,
                Getter = () => getValue()?.ToString() ?? "",
                Setter = el =>
                {
                    var kb = KeybindList.Parse(el.GetString() ?? "");
                    setValue(kb);
                    NotifyChanged(mod.UniqueID, id, kb);
                }
            });
        }

        public void AddPage(IManifest mod, string pageId, Func<string>? pageTitle = null)
        {
            lock (_lock)
            {
                if (_mods.TryGetValue(mod.UniqueID, out var rec))
                {
                    rec.CurrentPageId = pageId;
                    rec.Options.Add(new OptionEntry { FieldId = NextId(mod, null), Kind = "section", Name = pageTitle ?? (() => pageId) });
                }
            }
        }

        public void AddPageLink(IManifest mod, string pageId, Func<string> text, Func<string>? tooltip = null) { }
        public void AddComplexOption(IManifest mod, Func<string> name, Action<SpriteBatch, Vector2> draw, Func<string>? tooltip = null, Action? beforeMenuOpened = null, Action? beforeSave = null, Action? afterSave = null, Action? beforeReset = null, Action? afterReset = null, Action? beforeMenuClosed = null, Func<int>? height = null, string? fieldId = null) { }
        public void AddComplexOptionWithGamepadSupport(IManifest mod, Func<string> name, Action<SpriteBatch, Vector2> draw, Func<string>? tooltip = null,
            Action? beforeMenuOpened = null, Action? beforeSave = null, Action? afterSave = null, Action? beforeReset = null, Action? afterReset = null, Action? beforeMenuClosed = null,
            Func<IEnumerable<ClickableComponent>>? snapRegionsOverride = null, Func<bool>? snapRegionsNeedRefreshing = null, Func<bool?>? usingGamepadMovement = null,
            Func<int>? height = null, string? fieldId = null) { }
        public void SetTitleScreenOnlyForNextOptions(IManifest mod, bool titleScreenOnly)
        {
            lock (_lock) { if (_mods.TryGetValue(mod.UniqueID, out var rec)) rec.TitleOnly = titleScreenOnly; }
        }

        public void OnFieldChanged(IManifest mod, Action<string, object> onChange)
        {
            lock (_lock) { if (_mods.TryGetValue(mod.UniqueID, out var rec)) rec.ChangeHandlers.Add(onChange); }
        }

        public void OpenModMenu(IManifest mod) { }
        public void OpenModMenuAsChildMenu(IManifest mod) { }
        public bool TryGetCurrentMenu(out IManifest? mod, out string? page) { mod = null; page = null; return false; }

        private void AddOpt(IManifest mod, OptionEntry entry)
        {
            lock (_lock)
            {
                if (!_mods.TryGetValue(mod.UniqueID, out var rec)) return;
                entry.TitleOnly = rec.TitleOnly;
                rec.Options.Add(entry);
            }
        }

        private string NextId(IManifest mod, string? fieldId)
        {
            if (!string.IsNullOrWhiteSpace(fieldId)) return fieldId;
            lock (_lock) { return $"opt_{(_mods.TryGetValue(mod.UniqueID, out var rec) ? rec.Options.Count : 0)}"; }
        }

        private void NotifyChanged(string modId, string fieldId, object val)
        {
            lock (_lock)
            {
                if (_mods.TryGetValue(modId, out var rec))
                    foreach (var h in rec.ChangeHandlers)
                        try { h(fieldId, val); } catch { }
            }
        }

        // Sync mode only. GMCM can already have registrations by the time Harmony
        // attaches, and some APIs don't pass through the mirrored overloads.
        internal Func<Type?>? LocateMenu { get; set; }
        internal Action<string>? Warn { get; set; }
        private Type? _menuType;
        private readonly Dictionary<string, ModConfigRecord> _native = new(StringComparer.OrdinalIgnoreCase);
        private readonly HashSet<string> _reported = new(StringComparer.Ordinal);
        private const BindingFlags Members = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance;
        private const BindingFlags Statics = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static;

        private void ReportOnce(string name, Exception ex)
        {
            if (_reported.Add(name))
                Warn?.Invoke($"GMCM sync skipped {name}: {ex.GetBaseException().Message}");
        }

        private static object? Read(object target, string name)
            => target.GetType().GetProperty(name, Members)?.GetValue(target)
                ?? target.GetType().GetField(name, Members)?.GetValue(target);

        // Bind a real callback; never expose a write-only cache, or a no-op Save.
        private static Action? BindAction(object target, string name)
            => Read(target, name) as Action
                ?? target.GetType().GetMethod(name, Members, null, Type.EmptyTypes, null)?.CreateDelegate<Action>(target);

        private System.Collections.IEnumerable? GetConfigs()
        {
            var type = _menuType ??= LocateMenu?.Invoke();
            var instance = (type?.GetField("instance", Statics) ?? type?.GetField("Instance", Statics))?.GetValue(null);
            var manager = instance is null ? null : Read(instance, "ConfigManager");
            return manager?.GetType().GetMethod("GetAll", Members, null, Type.EmptyTypes, null)
                ?.Invoke(manager, null) as System.Collections.IEnumerable;
        }

        private void TrySyncFromStandaloneGmcm()
        {
            _native.Clear();
            if (LocateMenu is null) return;
            try
            {
                if (GetConfigs() is not { } configs) return;
                foreach (var cfg in configs)
                {
                    if (cfg is null) continue;
                    string id = cfg.GetType().Name;
                    try
                    {
                        if (Read(cfg, "ModManifest") is not IManifest manifest) continue;
                        id = manifest.UniqueID;
                        if (Read(cfg, "Pages") is not System.Collections.IDictionary pages) continue;
                        var reset = BindAction(cfg, "Reset");
                        var save = BindAction(cfg, "Save");
                        if (reset is null || save is null) continue;

                        var record = new ModConfigRecord(manifest, reset, save);
                        foreach (System.Collections.DictionaryEntry entry in pages)
                        {
                            var page = entry.Value;
                            if (page is null || Read(page, "Options") is not System.Collections.IEnumerable options) continue;
                            string pageId = entry.Key?.ToString() ?? "";
                            if (pageId.Length != 0)
                                record.Options.Add(new OptionEntry
                                {
                                    FieldId = $"page_{pageId}", Kind = "section",
                                    Name = Read(page, "PageTitle") as Func<string> ?? (() => pageId)
                                });
                            foreach (var option in options)
                            {
                                if (option is null) continue;
                                try
                                {
                                    if (ImportOption(option) is { } item)
                                        record.Options.Add(item);
                                }
                                catch (Exception ex) { ReportOnce($"{id}/{option.GetType().Name}", ex); }
                            }
                        }

                        // In sync mode the real registration is authoritative,
                        // even if a Harmony mirror captured the same number of fields.
                        // Field IDs, page metadata and native callbacks can differ.
                        _native[id] = record;
                    }
                    catch (Exception ex) { ReportOnce(id, ex); }
                }
            }
            catch (Exception ex) { ReportOnce("ConfigManager", ex); }
        }

        private static Type? SimpleBase(Type? type)
        {
            while (type is not null && !(type.IsGenericType && type.Name == "SimpleModOption`1"))
                type = type.BaseType;
            return type;
        }

        private static OptionEntry? ImportOption(object option)
        {
            string? field = Read(option, "FieldId") as string;
            if (string.IsNullOrWhiteSpace(field)) return null;
            var name = Read(option, "Name") as Func<string> ?? Read(option, "Text") as Func<string> ?? (() => field);
            var tip = Read(option, "Tooltip") as Func<string>;
            var type = option.GetType();
            if (type.Name is "SectionTitleModOption" or "SectionSubHeaderModOption" or "ParagraphModOption")
                return new OptionEntry
                {
                    FieldId = field, Kind = type.Name == "ParagraphModOption" ? "paragraph" : "section",
                    Name = name, Tooltip = tip
                };

            // NumericModOption<T> and ChoiceModOption<T> both derive from
            // SimpleModOption<T>. Complex widgets are never fabricated as fields.
            var simple = SimpleBase(type);
            if (simple is null) return null;

            var dataType = simple.GetGenericArguments()[0];
            var choices = Read(option, "Choices") as string[];
            var formatChoice = Read(option, "FormatChoice") as Func<string, string>;
            var onOpen = BindAction(option, "BeforeMenuOpened");
            var beforeSave = BindAction(option, "BeforeSave");
            var afterSave = BindAction(option, "AfterSave");
            if (onOpen is null || beforeSave is null || afterSave is null) return null;

            OptionEntry? Bind<T>(string kind, Func<JsonElement, T> parse)
            {
                // GMCM's Value is an editor cache. Poll the backing mod's getter
                // without disturbing a native menu's unsaved edits. Only the
                // edited control may run BeforeSave; flushing all fields here
                // would write stale values for unrelated settings.
                if (simple.GetField("GetValue", Members)?.GetValue(option) is not Func<T> get
                    || type.GetProperty("Value", Members)?.SetMethod is not { } method) return null;
                var set = method.CreateDelegate<Action<T>>(option);
                return new OptionEntry
                {
                    FieldId = field, Kind = kind, Name = name, Tooltip = tip,
                    TitleOnly = Read(option, "IsTitleScreenOnly") is true,
                    Min = ToNullableDouble(Read(option, "Minimum")),
                    Max = ToNullableDouble(Read(option, "Maximum")),
                    Interval = ToNullableDouble(Read(option, "Interval")),
                    AllowedValues = choices,
                    FormatChoice = formatChoice,
                    Getter = () => kind == "keybind" ? get()?.ToString() ?? "" : get(),
                    Setter = element =>
                    {
                        T value = parse(element);
                        if (choices is not null && value is string text && !choices.Contains(text))
                            throw new ArgumentException("Invalid GMCM choice.");
                        onOpen();
                        set(value); // GMCM enforces ranges, intervals and OnFieldChanged.
                        beforeSave(); // forwards the cached value to the mod's setValue callback.
                    },
                    AfterSave = afterSave
                };
            }

            if (dataType == typeof(bool)) return Bind("bool", el => el.GetBoolean());
            if (dataType == typeof(int)) return Bind("int", el => el.GetInt32());
            if (dataType == typeof(float)) return Bind("float", el =>
            {
                float value = el.GetSingle();
                return float.IsFinite(value) ? value : throw new ArgumentException("Expected a finite number.");
            });
            if (dataType == typeof(string)) return Bind("text", el => el.GetString() ?? "");
            if (dataType == typeof(SButton)) return Bind("keybind", el => Enum.Parse<SButton>(el.GetString() ?? "", true));
            if (dataType == typeof(KeybindList)) return Bind("keybind", el => KeybindList.Parse(el.GetString() ?? ""));
            return null;
        }

        private static double? ToNullableDouble(object? v) => v switch
        {
            int i => i,
            float f when float.IsFinite(f) => f,
            double d when double.IsFinite(d) => d,
            _ => null
        };

        private static Dictionary<string, string>? DisplayChoices(OptionEntry option)
        {
            if (option.FormatChoice is not { } format || option.AllowedValues is not { Length: > 0 } keys)
                return null;
            var labels = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach (var key in keys)
            {
                if (key is null || labels.ContainsKey(key)) continue;
                var label = SafeCall(() => format(key), key);
                labels[key] = string.IsNullOrWhiteSpace(label) ? key : label;
            }
            return labels;
        }

        public object SnapshotAllMods()
        {
            lock (_lock)
            {
                TrySyncFromStandaloneGmcm();
                var menus = LocateMenu is null ? _mods.Values : _native.Values;
                return menus
                    .OrderBy(m => m.Manifest.Name, StringComparer.OrdinalIgnoreCase)
                    .Select(m => new
                    {
                        modId = m.Manifest.UniqueID,
                        name = m.Manifest.Name,
                        author = m.Manifest.Author,
                        version = m.Manifest.Version.ToString(),
                        titleScreenOnly = Context.IsWorldReady
                            && m.Options.Any(o => o.TitleOnly && o.Setter is not null)
                            && !m.Options.Any(o => !o.TitleOnly && o.Setter is not null),
                        options = m.Options.Where(o => !o.TitleOnly || !Context.IsWorldReady).Select(o => new
                        {
                            fieldId = o.FieldId,
                            kind = o.Kind,
                            name = SafeCall(o.Name, o.FieldId),
                            tooltip = o.Tooltip is not null ? SafeCall(o.Tooltip, "") : "",
                            value = o.Getter is not null ? SafeObj(o.Getter) : null,
                            min = ToNullableDouble(o.Min),
                            max = ToNullableDouble(o.Max),
                            interval = ToNullableDouble(o.Interval),
                            allowedValues = o.AllowedValues,
                            choiceLabels = DisplayChoices(o)
                        }).ToList()
                    }).ToList();
            }
        }

        private ModConfigRecord? CurrentRecord(string modId)
        {
            if (LocateMenu is null)
                return _mods.TryGetValue(modId, out var rec) ? rec : null;
            // Re-read the authoritative schema before writes. Never fall back to
            // mirror callbacks for a mod that was removed or re-registered.
            TrySyncFromStandaloneGmcm();
            if (_menuType?.GetProperty("ActiveConfigMenu", Statics)?.GetValue(null)?.GetType().Name == "SpecificModConfigMenu")
                throw new InvalidOperationException("Close the in-game GMCM editor before changing its settings.");
            return _native.TryGetValue(modId, out var live) ? live : null;
        }

        internal string? SetOption(string modId, string fieldId, JsonElement value)
        {
            ModConfigRecord? rec;
            OptionEntry? opt;
            lock (_lock)
            {
                rec = CurrentRecord(modId);
                if (rec is null) return "Mod not registered";
                var matches = rec.Options.Where(o => o.FieldId == fieldId && o.Setter is not null).Take(2).ToArray();
                if (matches.Length != 1) return "Option not editable or ambiguous";
                opt = matches[0];
                if (opt.TitleOnly && Context.IsWorldReady) return "Title screen only";
            }
            opt.Setter!(value);
            rec.Save();
            opt.AfterSave?.Invoke();
            return null;
        }

        internal string? ResetMod(string modId)
        {
            ModConfigRecord? rec;
            lock (_lock)
            {
                rec = CurrentRecord(modId);
                if (rec is null) return "Mod not registered";
                if (Context.IsWorldReady && rec.Options.Any(o => o.TitleOnly && o.Setter is not null))
                    return "Title screen only";
            }
            // The next snapshot reads through the backing getters, not the old
            // menu cache. Never flush the old options over the newly reset model.
            rec.Reset();
            rec.Save();
            return null;
        }

        private static string SafeCall(Func<string> f, string fallback) { try { return f() ?? fallback; } catch { return fallback; } }
        private static object? SafeObj(Func<object?> f)
        {
            try
            {
                return f() switch
                {
                    float number when !float.IsFinite(number) => null,
                    double number when !double.IsFinite(number) => null,
                    var value => value
                };
            }
            catch { return null; }
        }
    }

    internal static class LivePhotoCapture
    {
        internal static bool TryRead(GraphicsDevice device, ref Color[]? reusable,
                                     out byte[] rgba, out int outWidth, out int outHeight)
        {
            rgba = Array.Empty<byte>();
            outWidth = outHeight = 0;

            var bindings = device.GetRenderTargets();
            var target = bindings.Length == 1 ? bindings[0].RenderTarget as RenderTarget2D : null;
            if (bindings.Length != 0 && target is null)
                throw new InvalidOperationException("Live Photo requires one readable 2D colour target.");
            if (target is not null && (target.IsDisposed || target.MultiSampleCount > 1 || target.Format != SurfaceFormat.Color))
                throw new InvalidOperationException("Live Photo cannot read this bound render target before it is resolved.");

            // SMAPI's draw events can run while Stardew is still rendering into
            // an offscreen texture. On OpenGL, the backbuffer reader reverses
            // the rows for a screen framebuffer, which is wrong for that texture.
            // Ask the actual surface for pixels rather than flipping by OS.
            int width = target?.Width ?? device.PresentationParameters.BackBufferWidth;
            int height = target?.Height ?? device.PresentationParameters.BackBufferHeight;
            if (width <= 0 || height <= 0)
                return false;
            int step = width > 1280 ? 2 : 1;
            int outputWidth = (width / step) & ~1;
            int outputHeight = (height / step) & ~1;
            if (outputWidth <= 0 || outputHeight <= 0)
                return false;

            int pixelCount = checked(width * height);
            if (reusable is null || reusable.Length != pixelCount)
                reusable = new Color[pixelCount];
            if (target is not null)
                target.GetData(reusable);
            else
                device.GetBackBufferData(reusable);

            rgba = new byte[checked(outputWidth * outputHeight * 4)];
            int dst = 0;
            for (int y = 0; y < outputHeight; y++)
            {
                int rowOffset = y * step * width;
                for (int x = 0; x < outputWidth; x++)
                {
                    var pixel = reusable[rowOffset + x * step];
                    rgba[dst++] = pixel.R;
                    rgba[dst++] = pixel.G;
                    rgba[dst++] = pixel.B;
                    rgba[dst++] = 255;
                }
            }
            outWidth = outputWidth;
            outHeight = outputHeight;
            return true;
        }
    }

    internal sealed class LivePhotoStartDto
    {
        public float? CountdownSec { get; set; }
        public float? DurationSec { get; set; }
        public int? Fps { get; set; }
        public string? Mode { get; set; }
        public bool? HideHud { get; set; }
    }

    internal sealed class LivePhotoConfigDto
    {
        public bool? Enabled { get; set; }
        public string? Hotkey { get; set; }
        public float? CountdownSec { get; set; }
        public float? DurationSec { get; set; }
        public int? Fps { get; set; }
        public string? Mode { get; set; }
        public bool? HideHud { get; set; }
    }

    // Access is serialized by ModEntry's Live Photo lock.
    internal sealed class LivePhotoSavedTokens
    {
        private readonly List<string> _pending = new();

        public long Generation { get; private set; }

        public void Reset()
        {
            Generation++;
            _pending.Clear();
        }

        public string? Issue(long generation)
        {
            if (generation != Generation) return null;
            if (_pending.Count == 64) _pending.RemoveAt(0);
            string token = Guid.NewGuid().ToString("N");
            _pending.Add(token);
            return token;
        }

        public bool Consume(string? token) =>
            token is not null && token.Length == 32 && _pending.Remove(token);
    }

    internal static class GameHudText
    {
        private sealed class HudLocale
        {
            public readonly string Saved, SavedKeyFrame, Date, Luck, Tomorrow, Crops, Machines, Animals;
            public readonly string[] Seasons, Weather;

            public HudLocale(string saved, string savedKeyFrame, string date, string labels, string seasons, string weather)
            {
                Saved = saved;
                SavedKeyFrame = savedKeyFrame;
                Date = date;
                var fields = labels.Split('|');
                (Luck, Tomorrow, Crops, Machines, Animals) = (fields[0], fields[1], fields[2], fields[3], fields[4]);
                Seasons = seasons.Split('|');
                Weather = weather.Split('|');
            }
        }

        private static readonly Dictionary<string, HudLocale> Locales = new(StringComparer.OrdinalIgnoreCase)
        {
            ["en"] = new("Live Photo saved", "Key frame saved", "Y{0} {1} D{2}", "Luck|Tomorrow|Crops|Machines|Pet",
                "Spring|Summer|Fall|Winter", "Sun|Rain|Storm|Wind|Snow|Festival|Green rain|Wedding|Unknown"),
            ["zh"] = new("实况照片已保存", "关键帧已保存", "第{0}年{1}{2}日", "运气|明日|作物|机器|待抚摸",
                "春季|夏季|秋季|冬季", "晴|雨|雷雨|大风|雪|节日|绿雨|婚礼|未知"),
            ["ja"] = new("ライブフォトを保存しました", "キーフレームを保存しました", "{0}年目 {1}{2}日", "運|明日|作物|機械|なで待ち",
                "春|夏|秋|冬", "晴れ|雨|雷雨|風|雪|祭り|緑の雨|結婚式|不明"),
            ["ko"] = new("라이브 포토를 저장했습니다", "키 프레임을 저장했습니다", "{0}년차 {1} {2}일", "행운|내일|작물|기계|쓰다듬기",
                "봄|여름|가을|겨울", "맑음|비|폭풍|바람|눈|축제|초록비|결혼식|알 수 없음"),
            ["de"] = new("Live-Foto gespeichert", "Einzelbild gespeichert", "Jahr {0}, {2}. {1}", "Glück|Morgen|Pflanzen|Maschinen|Streicheln",
                "Frühling|Sommer|Herbst|Winter", "Sonne|Regen|Gewitter|Wind|Schnee|Fest|Grüner Regen|Hochzeit|Unbekannt"),
            ["es"] = new("Foto animada guardada", "Fotograma clave guardado", "Año {0}, {1} {2}", "Suerte|Mañana|Cultivos|Máquinas|Por acariciar",
                "Primavera|Verano|Otoño|Invierno", "Sol|Lluvia|Tormenta|Viento|Nieve|Festival|Lluvia verde|Boda|Desconocido"),
            ["fr"] = new("Photo animée enregistrée", "Image clé enregistrée", "An {0}, {2} {1}", "Chance|Demain|Cultures|Machines|À caresser",
                "Printemps|Été|Automne|Hiver", "Soleil|Pluie|Orage|Vent|Neige|Festival|Pluie verte|Mariage|Inconnu"),
            ["hu"] = new("Élő fotó mentve", "Kulcskép mentve", "{0}. év, {1} {2}.", "Szerencse|Holnap|Növények|Gépek|Simogatásra vár",
                "Tavasz|Nyár|Ősz|Tél", "Napos|Eső|Vihar|Szél|Hó|Fesztivál|Zöld eső|Esküvő|Ismeretlen"),
            ["it"] = new("Foto animata salvata", "Fotogramma chiave salvato", "Anno {0}, {2} {1}", "Fortuna|Domani|Raccolti|Macchine|Da accarezzare",
                "Primavera|Estate|Autunno|Inverno", "Sole|Pioggia|Temporale|Vento|Neve|Festival|Pioggia verde|Matrimonio|Sconosciuto"),
            ["pt"] = new("Foto animada salva", "Quadro-chave salvo", "Ano {0}, {1} {2}", "Sorte|Amanhã|Cultivos|Máquinas|Sem carinho",
                "Primavera|Verão|Outono|Inverno", "Sol|Chuva|Tempestade|Vento|Neve|Festival|Chuva verde|Casamento|Desconhecido"),
            ["ru"] = new("Живое фото сохранено", "Ключевой кадр сохранён", "Год {0}, {1}, день {2}", "Удача|Завтра|Урожай|Машины|Погладить",
                "Весна|Лето|Осень|Зима", "Ясно|Дождь|Гроза|Ветер|Снег|Праздник|Зелёный дождь|Свадьба|Неизвестно"),
            ["th"] = new("บันทึกภาพเคลื่อนไหวแล้ว", "บันทึกเฟรมหลักแล้ว", "ปี {0} {1} วันที่ {2}", "โชค|พรุ่งนี้|พืชผล|เครื่องจักร|รอลูบ",
                "ฤดูใบไม้ผลิ|ฤดูร้อน|ฤดูใบไม้ร่วง|ฤดูหนาว", "แดดออก|ฝน|พายุ|ลม|หิมะ|เทศกาล|ฝนสีเขียว|งานแต่งงาน|ไม่ทราบ"),
            ["tr"] = new("Canlı fotoğraf kaydedildi", "Ana kare kaydedildi", "Yıl {0}, {1} {2}", "Şans|Yarın|Ekinler|Makineler|Sevilecek",
                "İlkbahar|Yaz|Sonbahar|Kış", "Güneşli|Yağmur|Fırtına|Rüzgâr|Kar|Festival|Yeşil yağmur|Düğün|Bilinmiyor"),
        };

        private static HudLocale For(string language) =>
            Locales.TryGetValue(language, out var locale) ? locale : Locales["en"];

        public static string Saved(string language, bool keyFrameOnly)
        {
            var locale = For(language);
            return keyFrameOnly ? locale.SavedKeyFrame : locale.Saved;
        }

        public static (string, string) Status(string language, int year, string season, int day, string time,
            int luck, string weather, int money, long shippingValue, int crops, int machines, int animals)
        {
            var locale = For(language);
            int seasonIndex = season.ToLowerInvariant() switch
            {
                "spring" => 0, "summer" => 1, "fall" or "autumn" => 2, "winter" => 3, _ => -1,
            };
            int weatherIndex = weather.ToLowerInvariant() switch
            {
                "sun" or "sunny" => 0, "rain" => 1, "storm" => 2, "wind" or "debris" => 3,
                "snow" => 4, "festival" => 5, "greenrain" => 6, "wedding" => 7, _ => 8,
            };
            var date = string.Format(locale.Date, year, seasonIndex < 0 ? season : locale.Seasons[seasonIndex], day);
            string sign = luck >= 0 ? "+" : "";
            return (
                $"{date} {time} | {locale.Luck} {sign}{luck}% | {locale.Tomorrow}: {locale.Weather[weatherIndex]}",
                $"{money:N0}G (+{shippingValue:N0}G) | {locale.Crops}:{crops} {locale.Machines}:{machines} {locale.Animals}:{animals}"
            );
        }
    }

    internal sealed class LivePhotoAckDto
    {
        public string? JobId { get; set; }
    }

    internal sealed class LivePhotoReadyJobDto
    {
        public string JobId { get; set; } = "";
        public string? CompletionToken { get; set; }
        public string TempDir { get; set; } = "";
        public int Width { get; set; }
        public int Height { get; set; }
        public int Fps { get; set; }
        public int FrameCount { get; set; }
        public int KeyFrameIndex { get; set; }
        public string GameDate { get; set; } = "";
        public string Mode { get; set; } = "start_after_countdown";
    }

    internal sealed class TerrainResetReqDto
    {
        public string Scope { get; set; } = "current";
        public bool DryRun { get; set; } = true;
        public bool ResetBushes { get; set; } = true;
        public bool CleanOutOfBoundsTerrain { get; set; } = true;
        public bool CleanOutOfBoundsClumps { get; set; } = true;
        public bool CleanOutOfBoundsObjects { get; set; } = true;
        public bool CleanWaterBlocked { get; set; } = false;
    }

    internal sealed class TerrainResetRespDto
    {
        public bool Ok { get; set; }
        public bool DryRun { get; set; }
        public int LocationsScanned { get; set; }
        public int BushesReset { get; set; }
        public int TerrainCleaned { get; set; }
        public int ClumpsCleaned { get; set; }
        public int ObjectsCleaned { get; set; }
        public string Summary { get; set; } = "";
        public string? Error { get; set; }
    }
}
