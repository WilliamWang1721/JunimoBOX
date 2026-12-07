using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using System.Text.Json;
using System.Threading;
using GenericModConfigMenu;
using Microsoft.Xna.Framework;
using Microsoft.Xna.Framework.Graphics;
using StardewModdingAPI;
using StardewModdingAPI.Events;
using StardewModdingAPI.Utilities;
using StardewValley;

namespace JunimoBox.GmcmBridge
{
    public sealed class ModEntry : Mod
    {
        private readonly GmcmBridgeApi _api = new();
        private HttpListener? _listener;
        private Thread? _serverThread;
        private volatile bool _running;

        public override void Entry(IModHelper helper)
        {
            helper.Events.GameLoop.UpdateTicked += OnUpdateTicked;
            StartIpcServer();
            Monitor.Log("JunimoBox GMCM Bridge active on http://127.0.0.1:24649", LogLevel.Info);
        }

        public override object GetApi() => _api;

        private void OnUpdateTicked(object? sender, UpdateTickedEventArgs e)
        {
            _api.DrainMainThreadActions();
        }

        private void StartIpcServer()
        {
            try
            {
                _listener = new HttpListener();
                _listener.Prefixes.Add("http://127.0.0.1:24649/");
                _listener.Start();
                _running = true;
                _serverThread = new Thread(ServeLoop) { IsBackground = true, Name = "JunimoBox-GMCM-IPC" };
                _serverThread.Start();
            }
            catch (Exception ex)
            {
                Monitor.Log($"JunimoBox GMCM IPC failed to bind 127.0.0.1:24649: {ex.Message}", LogLevel.Warn);
            }
        }

        private void ServeLoop()
        {
            while (_running && _listener is { IsListening: true })
            {
                try
                {
                    var ctx = _listener.GetContext();
                    HandleRequest(ctx);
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
                var path = ctx.Request.Url?.AbsolutePath ?? "/";
                if (ctx.Request.HttpMethod == "GET" && path == "/gmcm/mods")
                {
                    var snapshot = _api.SnapshotAllMods();
                    WriteJson(ctx.Response, 200, snapshot);
                    return;
                }

                if (ctx.Request.HttpMethod == "POST" && path == "/gmcm/set")
                {
                    using var reader = new StreamReader(ctx.Request.InputStream, Encoding.UTF8);
                    var body = reader.ReadToEnd();
                    var req = JsonSerializer.Deserialize<SetOptionRequest>(body, JsonOpts);
                    if (req is null || string.IsNullOrWhiteSpace(req.ModId))
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "invalid payload" });
                        return;
                    }
                    var err = _api.EnqueueSetOption(req.ModId, req.FieldId, req.Value);
                    WriteJson(ctx.Response, err is null ? 200 : 400, new { ok = err is null, error = err });
                    return;
                }

                if (ctx.Request.HttpMethod == "POST" && path == "/gmcm/reset")
                {
                    using var reader = new StreamReader(ctx.Request.InputStream, Encoding.UTF8);
                    var body = reader.ReadToEnd();
                    var req = JsonSerializer.Deserialize<ResetModRequest>(body, JsonOpts);
                    if (req is null || string.IsNullOrWhiteSpace(req.ModId))
                    {
                        WriteJson(ctx.Response, 400, new { ok = false, error = "invalid payload" });
                        return;
                    }
                    var err = _api.EnqueueResetMod(req.ModId);
                    WriteJson(ctx.Response, err is null ? 200 : 400, new { ok = err is null, error = err });
                    return;
                }

                WriteJson(ctx.Response, 404, new { ok = false, error = "not found" });
            }
            catch (Exception ex)
            {
                try { WriteJson(ctx.Response, 500, new { ok = false, error = ex.Message }); } catch { }
            }
        }

        private static readonly JsonSerializerOptions JsonOpts = new()
        {
            PropertyNameCaseInsensitive = true,
            PropertyNamingPolicy = JsonNamingPolicy.CamelCase
        };

        private static void WriteJson(HttpListenerResponse resp, int status, object payload)
        {
            var bytes = Encoding.UTF8.GetBytes(JsonSerializer.Serialize(payload, JsonOpts));
            resp.StatusCode = status;
            resp.ContentType = "application/json; charset=utf-8";
            resp.ContentLength64 = bytes.Length;
            resp.OutputStream.Write(bytes, 0, bytes.Length);
            resp.OutputStream.Close();
        }

        protected override void Dispose(bool disposing)
        {
            _running = false;
            try { _listener?.Stop(); _listener?.Close(); } catch { }
            base.Dispose(disposing);
        }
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

    internal sealed class ModConfigRecord
    {
        public IManifest Manifest { get; }
        public Action Reset { get; }
        public Action Save { get; }
        public List<OptionEntry> Options { get; } = new();
        public List<Action<string, object>> ChangeHandlers { get; } = new();
        public string CurrentPageId { get; set; } = "";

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
        public string Kind { get; init; } = "text"; // section, paragraph, bool, int, float, text, keybind
        public Func<string> Name { get; init; } = () => "";
        public Func<string>? Tooltip { get; init; }
        public Func<object?>? Getter { get; init; }
        public Action<JsonElement>? Setter { get; init; }
        public double? Min { get; init; }
        public double? Max { get; init; }
        public double? Interval { get; init; }
        public string[]? AllowedValues { get; init; }
    }

    public sealed class GmcmBridgeApi : IGenericModConfigMenuApi
    {
        private readonly object _lock = new();
        private readonly Dictionary<string, ModConfigRecord> _mods = new(StringComparer.OrdinalIgnoreCase);
        private readonly ConcurrentQueue<Action> _mainThreadQueue = new();

        public void DrainMainThreadActions()
        {
            while (_mainThreadQueue.TryDequeue(out var act))
            {
                try { act(); } catch { }
            }
        }

        public void Register(IManifest mod, Action reset, Action save, bool titleScreenOnly = false)
        {
            lock (_lock)
            {
                _mods[mod.UniqueID] = new ModConfigRecord(mod, reset, save);
            }
        }

        public void Unregister(IManifest mod)
        {
            lock (_lock) { _mods.Remove(mod.UniqueID); }
        }

        public void AddSectionTitle(IManifest mod, Func<string> text, Func<string>? tooltip = null)
        {
            AddOpt(mod, new OptionEntry { FieldId = NextId(mod, null), Kind = "section", Name = text, Tooltip = tooltip });
        }

        public void AddParagraph(IManifest mod, Func<string> text)
        {
            AddOpt(mod, new OptionEntry { FieldId = NextId(mod, null), Kind = "paragraph", Name = text });
        }

        public void AddImage(IManifest mod, Func<Texture2D> texture, Rectangle? texturePixelArea = null, int scale = Game1.pixelZoom) { }

        public void AddBoolOption(IManifest mod, Func<bool> getValue, Action<bool> setValue, Func<string> name, Func<string>? tooltip = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id,
                Kind = "bool",
                Name = name,
                Tooltip = tooltip,
                Getter = () => getValue(),
                Setter = el =>
                {
                    var v = el.ValueKind == JsonValueKind.True || (el.ValueKind == JsonValueKind.String && bool.TryParse(el.GetString(), out var b) && b);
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
                FieldId = id,
                Kind = "int",
                Name = name,
                Tooltip = tooltip,
                Min = min,
                Max = max,
                Interval = interval,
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
                FieldId = id,
                Kind = "float",
                Name = name,
                Tooltip = tooltip,
                Min = min,
                Max = max,
                Interval = interval,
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
                FieldId = id,
                Kind = "text",
                Name = name,
                Tooltip = tooltip,
                AllowedValues = allowedValues,
                Getter = () => getValue(),
                Setter = el =>
                {
                    var v = el.GetString() ?? "";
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
                FieldId = id,
                Kind = "keybind",
                Name = name,
                Tooltip = tooltip,
                Getter = () => getValue().ToString(),
                Setter = el =>
                {
                    if (Enum.TryParse<SButton>(el.GetString(), true, out var btn))
                    {
                        setValue(btn);
                        NotifyChanged(mod.UniqueID, id, btn);
                    }
                }
            });
        }

        public void AddKeybindList(IManifest mod, Func<KeybindList> getValue, Action<KeybindList> setValue, Func<string> name, Func<string>? tooltip = null, string? fieldId = null)
        {
            var id = NextId(mod, fieldId);
            AddOpt(mod, new OptionEntry
            {
                FieldId = id,
                Kind = "keybind",
                Name = name,
                Tooltip = tooltip,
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
                    rec.Options.Add(new OptionEntry
                    {
                        FieldId = NextId(mod, null),
                        Kind = "section",
                        Name = pageTitle ?? (() => pageId)
                    });
                }
            }
        }

        public void AddPageLink(IManifest mod, string pageId, Func<string> text, Func<string>? tooltip = null) { }
        public void AddComplexOption(IManifest mod, Func<string> name, Action<SpriteBatch, Vector2> draw, Func<string>? tooltip = null, Action? beforeMenuOpened = null, Action? beforeSave = null, Action? afterSave = null, Action? beforeReset = null, Action? afterReset = null, Action? beforeMenuClosed = null, Func<int>? height = null, string? fieldId = null) { }
        public void SetTitleScreenOnlyForNextOptions(IManifest mod, bool titleScreenOnly) { }

        public void OnFieldChanged(IManifest mod, Action<string, object> onChange)
        {
            lock (_lock)
            {
                if (_mods.TryGetValue(mod.UniqueID, out var rec))
                    rec.ChangeHandlers.Add(onChange);
            }
        }

        public void OpenModMenu(IManifest mod) { }
        public bool TryGetCurrentMenu(out IManifest? mod, out string? page) { mod = null; page = null; return false; }

        private void AddOpt(IManifest mod, OptionEntry entry)
        {
            lock (_lock)
            {
                if (_mods.TryGetValue(mod.UniqueID, out var rec))
                    rec.Options.Add(entry);
            }
        }

        private string NextId(IManifest mod, string? fieldId)
        {
            if (!string.IsNullOrWhiteSpace(fieldId)) return fieldId;
            lock (_lock)
            {
                var n = _mods.TryGetValue(mod.UniqueID, out var rec) ? rec.Options.Count : 0;
                return $"opt_{n}";
            }
        }

        private void NotifyChanged(string modId, string fieldId, object val)
        {
            lock (_lock)
            {
                if (_mods.TryGetValue(modId, out var rec))
                {
                    foreach (var h in rec.ChangeHandlers)
                        try { h(fieldId, val); } catch { }
                }
            }
        }

        public object SnapshotAllMods()
        {
            lock (_lock)
            {
                return _mods.Values
                    .OrderBy(m => m.Manifest.Name, StringComparer.OrdinalIgnoreCase)
                    .Select(m => new
                    {
                        modId = m.Manifest.UniqueID,
                        name = m.Manifest.Name,
                        author = m.Manifest.Author,
                        version = m.Manifest.Version.ToString(),
                        options = m.Options.Select(o => new
                        {
                            fieldId = o.FieldId,
                            kind = o.Kind,
                            name = SafeCall(o.Name, o.FieldId),
                            tooltip = o.Tooltip is not null ? SafeCall(o.Tooltip, "") : "",
                            value = o.Getter is not null ? SafeObj(o.Getter) : null,
                            min = o.Min,
                            max = o.Max,
                            interval = o.Interval,
                            allowedValues = o.AllowedValues
                        }).ToList()
                    }).ToList();
            }
        }

        public string? EnqueueSetOption(string modId, string fieldId, JsonElement value)
        {
            ModConfigRecord? rec;
            OptionEntry? opt;
            lock (_lock)
            {
                if (!_mods.TryGetValue(modId, out rec)) return "Mod not registered";
                opt = rec.Options.FirstOrDefault(o => o.FieldId == fieldId);
                if (opt?.Setter is null) return "Option not editable";
            }
            var cloned = value.Clone();
            _mainThreadQueue.Enqueue(() =>
            {
                opt.Setter(cloned);
                rec.Save();
            });
            return null;
        }

        public string? EnqueueResetMod(string modId)
        {
            ModConfigRecord? rec;
            lock (_lock)
            {
                if (!_mods.TryGetValue(modId, out rec)) return "Mod not registered";
            }
            _mainThreadQueue.Enqueue(() =>
            {
                rec.Reset();
                rec.Save();
            });
            return null;
        }

        private static string SafeCall(Func<string> f, string fallback)
        {
            try { return f() ?? fallback; } catch { return fallback; }
        }

        private static object? SafeObj(Func<object?> f)
        {
            try { return f(); } catch { return null; }
        }
    }
}
