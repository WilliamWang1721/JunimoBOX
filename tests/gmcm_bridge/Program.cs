// Offline contract fixture for scripts/test_gmcm_bridge.py. No game resources or mod binaries.
// Model the public shape of GMCM's ModConfig and the cache-backed SimpleModOption<T> family.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using JunimoBox.Companion;
using Microsoft.Xna.Framework;
using Microsoft.Xna.Framework.Graphics;
using StardewModdingAPI;
using StardewModdingAPI.Utilities;

namespace HarmonyLib { }
namespace Microsoft.Xna.Framework
{
    public struct Rectangle { }
    public struct Vector2 { }
    public readonly record struct Color(byte R, byte G, byte B);
}
namespace Microsoft.Xna.Framework.Graphics
{
    public class Texture2D { }
    public class SpriteBatch { }
    public enum SurfaceFormat { Color }
    public record Parameters(int BackBufferWidth, int BackBufferHeight);
    public class RenderTarget2D : Texture2D
    {
        private readonly Color[] pixels;
        public RenderTarget2D(int width, int height, Color[] pixels, int samples = 0)
            => (Width, Height, this.pixels, MultiSampleCount) = (width, height, pixels, samples);
        public int Width { get; }
        public int Height { get; }
        public int MultiSampleCount { get; }
        public bool IsDisposed => false;
        public SurfaceFormat Format => SurfaceFormat.Color;
        public void GetData(Color[] buffer) => pixels.CopyTo(buffer, 0);
    }
    public readonly record struct RenderTargetBinding(Texture2D RenderTarget);
    public class GraphicsDevice
    {
        private readonly Color[] screen;
        private readonly RenderTargetBinding[] bindings;
        public GraphicsDevice(Parameters pp, Color[] screen, params RenderTargetBinding[] bindings)
            => (PresentationParameters, this.screen, this.bindings) = (pp, screen, bindings);
        public Parameters PresentationParameters { get; }
        public RenderTargetBinding[] GetRenderTargets() => bindings;
        public void GetBackBufferData(Color[] buffer)
        {
            if (bindings.Length > 0)
                throw new InvalidOperationException("Readback used the screen API while a texture was bound.");
            screen.CopyTo(buffer, 0);
        }
    }
}
namespace StardewValley { public static class Game1 { public const int pixelZoom = 4; } }
namespace StardewValley.Menus { public class ClickableComponent { } }
namespace StardewValley.Buildings { }
namespace StardewValley.Locations { }
namespace StardewValley.Objects { }
namespace StardewValley.SpecialOrders { }
namespace StardewValley.TerrainFeatures { }
namespace StardewModdingAPI.Events { }
namespace StardewModdingAPI.Utilities
{
    public record KeybindList(string Value) { public static KeybindList Parse(string value) => new(value); }
}
namespace StardewModdingAPI
{
    public enum SButton { None, F5 }
    public static class Context { public static bool IsWorldReady { get; set; } = true; }
    public record IManifest(string UniqueID, string Name, string Author = "test", string Version = "1");
}

internal class Menu
{
    public static Menu instance = new();
    public static object? ActiveConfigMenu { get; set; }
    internal readonly Manager ConfigManager = new();
}
internal class Manager
{
    public List<Config> Configs { get; } = new();
    public IEnumerable<Config> GetAll() => Configs;
}
internal class SpecificModConfigMenu { }
internal record Config(IManifest ModManifest, Action Reset, Action Save)
{
    public Dictionary<string, Page> Pages { get; } = new();
    public IEnumerable<object> GetAllOptions() => Pages.Values.SelectMany(p => p.Options);
}
internal record Page(string Id)
{
    public Func<string> PageTitle => () => Id;
    public List<object> Options { get; } = new();
}
internal record SectionTitleModOption(string FieldId, Func<string> Name);
internal record ComplexModOption(string FieldId);
internal class SimpleModOption<T>
{
    protected readonly Func<T> GetValue;
    protected readonly Action<T> SetValue;
    public string FieldId { get; }
    public Func<string> Name => () => FieldId;
    public Func<string?> Tooltip => () => null;
    public bool IsTitleScreenOnly { get; init; }
    public virtual T Value { get; set; }
    public Action? Saved { get; init; }

    public SimpleModOption(string id, Func<T> getter, Action<T> setter)
    {
        FieldId = id;
        GetValue = getter;
        SetValue = setter;
        Value = getter();
    }

    public void BeforeMenuOpened() => Value = GetValue();
    public void BeforeSave() => SetValue(Value);
    public void AfterSave() => Saved?.Invoke();
}
internal class NumericModOption<T> : SimpleModOption<T> where T : struct
{
    public T? Minimum { get; init; }
    public T? Maximum { get; init; }
    public T? Interval { get; init; }
    public override T Value
    {
        get => base.Value;
        set => base.Value = value is int n ? (T)(object)Math.Clamp(n, 0, 10) : value;
    }
    public NumericModOption(string id, Func<T> getter, Action<T> setter) : base(id, getter, setter) { }
}
internal class ChoiceModOption<T> : SimpleModOption<T>
{
    public T[] Choices { get; }
    public Func<string, string>? FormatChoice { get; init; }
    public ChoiceModOption(string id, Func<T> getter, Action<T> setter, T[] choices)
        : base(id, getter, setter) => Choices = choices;
}

internal static class Program
{
    private static int _count;
    private static void Check(bool ok, string message)
    {
        if (!ok) throw new InvalidOperationException(message);
        _count++;
    }

    private static void CheckLivePhotoCapture()
    {
        Color[] rows = {new(255, 0, 0), new(0, 255, 0), new(0, 0, 255), new(255, 255, 0)};
        byte[] expected = {255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255};
        Color[]? buffer = null;
        var screen = new GraphicsDevice(new(2, 2), rows);
        var offscreen = new GraphicsDevice(new(8, 6), Array.Empty<Color>(), new RenderTargetBinding(new RenderTarget2D(2, 2, rows)));
        Check(LivePhotoCapture.TryRead(screen, ref buffer, out var a, out int w, out int h) &&
            w == 2 && h == 2 && a.SequenceEqual(expected), "screen capture reversed or mirrored the corner markers");
        Check(LivePhotoCapture.TryRead(offscreen, ref buffer, out var b, out w, out h) &&
            w == 2 && h == 2 && b.SequenceEqual(expected), "capture used wrong API, dimensions or orientation for the bound texture");
        var unresolved = new GraphicsDevice(new(8, 6), Array.Empty<Color>(), new RenderTargetBinding(new RenderTarget2D(2, 2, rows, 4)));
        try { LivePhotoCapture.TryRead(unresolved, ref buffer, out _, out _, out _); throw new Exception("unresolved texture read as a valid frame"); }
        catch (InvalidOperationException) { Check(true, "unresolved target rejected"); }
    }

    private static void Main()
    {
        var main = Environment.CurrentManagedThreadId;
        var log = new List<string>();
        int distance = 3;
        bool enabled = true;
        string tool = "hoe";
        const string id = "Pathoschild.TractorMod";
        var tractor = new IManifest(id, "Tractor Mod");
        var config = new Config(tractor, () => { log.Add("reset"); distance = 3; }, () => log.Add("save"));
        var page = new Page("");
        config.Pages.Add("", page);
        page.Options.Add(new SectionTitleModOption("heading", () => "General"));
        page.Options.Add(new ComplexModOption("custom"));
        var slider = new NumericModOption<int>("distance", () => distance, n =>
        {
            Check(Environment.CurrentManagedThreadId == main, "setter did not run on game thread");
            log.Add($"set:{n}");
            distance = n;
        }) { Minimum = 0, Maximum = 10, Interval = 1, Saved = () => log.Add("after") };
        page.Options.Add(slider);
        var next = new Page("Attachments");
        config.Pages.Add(next.Id, next);
        next.Options.Add(new SimpleModOption<bool>("enabled", () => enabled, v => enabled = v));
        next.Options.Add(new ChoiceModOption<string>("tool", () => tool, v => tool = v, new[] { "hoe", "axe", "Auto" })
        { FormatChoice = key => key == "hoe" ? "Houe" : key == "axe" ? "Hache" : throw new InvalidOperationException() });
        var manager = Menu.instance.ConfigManager;
        manager.Configs.Add(config);
        var api = new GmcmBridgeApi { LocateMenu = () => typeof(Menu), Warn = Console.WriteLine };
        api.Register(tractor, () => throw new Exception("wrong reset"), () => throw new Exception("wrong save"));
        api.AddSectionTitle(tractor, () => "Mirrored heading");
        // Capture an equal number of controls under different mirror IDs. Native
        // schema and callbacks must still win, not merely fill incomplete mirrors.
        api.AddNumberOption(tractor, () => -1, _ => throw new Exception("wrong mirror setter"), () => "mirror distance");
        api.AddBoolOption(tractor, () => false, _ => throw new Exception("wrong mirror setter"), () => "mirror enabled");
        api.AddTextOption(tractor, () => "", _ => throw new Exception("wrong mirror setter"), () => "mirror tool");

        T Request<T>(Func<T> work)
        {
            var request = Task.Run(() => api.OnGameThread(work));
            while (!request.IsCompleted) { api.DrainMainThreadActions(); Thread.Yield(); }
            return request.GetAwaiter().GetResult();
        }

        string? Set(string field, object v) => Request(() => api.SetOption(id, field, JsonSerializer.SerializeToElement(v)));
        JsonElement Options() => JsonSerializer.SerializeToElement(Request(api.SnapshotAllMods))[0].GetProperty("options");
        distance = 4;
        var opts = Options();
        Check(opts.GetArrayLength() == 5, "missing fields or fabricated custom option");
        var first = opts[1];
        Check(first.GetProperty("kind").GetString() == "int" && first.GetProperty("value").GetInt32() == 4,
            "poll returned stale GMCM editor cache");
        Check(slider.Value == 3 && log.Count == 0, "reading mutated an unsaved GMCM menu");
        Check(first.GetProperty("min").GetInt32() == 0 && first.GetProperty("max").GetInt32() == 10
              && first.GetProperty("interval").GetInt32() == 1, "numeric bounds");
        Check(opts[2].GetProperty("name").GetString() == "Attachments", "missing second page");
        Check(opts[4].GetProperty("allowedValues").GetArrayLength() == 3, "missing choices");
        var labels = opts[4].GetProperty("choiceLabels");
        Check(labels.GetProperty("hoe").GetString() == "Houe" && labels.GetProperty("axe").GetString() == "Hache"
            && labels.GetProperty("Auto").GetString() == "Auto", "choice formatter or raw fallback");
        try { Set("tool", "Hache"); throw new Exception("localized label was accepted as raw value"); }
        catch (ArgumentException) { Check(tool == "hoe", "localized text changed saved choice"); }
        Check(Set("distance", 25) == null && distance == 10, "set didn't apply clamped live value");
        Check(log.SequenceEqual(new[] { "set:10", "save", "after" }), "incorrect callback order");
        Check(Set("enabled", false) == null && !enabled, "boolean write");
        Check(Set("tool", "axe") == null && tool == "axe", "choice write");
        try { Set("tool", "invalid"); throw new Exception("invalid choice was acknowledged"); }
        catch (ArgumentException) { Check(tool == "axe", "invalid choice changed state"); }
        Check(Set("custom", 10) != null, "custom control was treated as editable");
        log.Clear();
        Check(Request(() => api.ResetMod(id)) == null && distance == 3, "reset did not apply");
        Check(log.SequenceEqual(new[] { "reset", "save" }), "reset must save once without reapplying cache");

        Menu.ActiveConfigMenu = new SpecificModConfigMenu();
        try { Set("distance", 5); throw new Exception("native edit conflict was not caught"); }
        catch (InvalidOperationException) { Check(distance == 3, "overwrote an open menu"); }
        Menu.ActiveConfigMenu = null;
        // Independently registered mods with overlapping IDs exercise global
        // identity, additional control types, late load and unsupported controls.
        var lighting = new IManifest("Fixture.Lighting", "Lighting");
        float brightness = 0.5f;
        string theme = "vanilla";
        var key = SButton.None;
        var combo = KeybindList.Parse("None");
        var lightingPage = new Page("");
        var lightingConfig = new Config(lighting, () => {}, () => log.Add("light-save"));
        lightingPage.Options.Add(new NumericModOption<float>("distance", () => brightness, v => brightness = v));
        lightingPage.Options.Add(new SimpleModOption<string>("theme", () => theme, v => theme = v));
        lightingPage.Options.Add(new SimpleModOption<SButton>("hotkey", () => key, v => key = v));
        lightingPage.Options.Add(new SimpleModOption<KeybindList>("combo", () => combo, v => combo = v));
        lightingPage.Options.Add(new NumericModOption<float>("unreadable", () => float.NaN, _ => {}) { Maximum = float.PositiveInfinity });
        lightingConfig.Pages.Add("", lightingPage);
        manager.Configs.Add(lightingConfig);
        var title = new IManifest("Fixture.Title", "Title-only mod");
        var titleConfig = new Config(title, () => {}, () => {});
        var titlePage = new Page("");
        titlePage.Options.Add(new SimpleModOption<bool>("world", () => false, _ => throw new Exception("title lock")) { IsTitleScreenOnly = true });
        titlePage.Options.Add(new ComplexModOption("custom"));
        titleConfig.Pages.Add("", titlePage);
        manager.Configs.Add(titleConfig);

        var custom = new IManifest("Fixture.Custom", "Custom-only mod");
        var customConfig = new Config(custom, () => {}, () => {});
        var customPage = new Page("");
        customPage.Options.Add(new ComplexModOption("custom"));
        customConfig.Pages.Add("", customPage);
        manager.Configs.Add(customConfig);
        JsonElement Schema(IManifest m) => JsonSerializer.SerializeToElement(Request(api.SnapshotAllMods))
            .EnumerateArray().Single(x => x.GetProperty("modId").GetString() == m.UniqueID);
        string? SetMod(IManifest m, string field, object value)
            => Request(() => api.SetOption(m.UniqueID, field, JsonSerializer.SerializeToElement(value)));
        var lightingOptions = Schema(lighting).GetProperty("options");
        Check(lightingOptions.GetArrayLength() == 5, "late mod not imported");
        Check(lightingOptions[4].GetProperty("value").ValueKind == JsonValueKind.Null &&
              lightingOptions[4].GetProperty("max").ValueKind == JsonValueKind.Null,
              "one non-finite option broke the full schema");
        Check(SetMod(lighting, "distance", 0.75f) == null && brightness == 0.75f && distance == 3, "mod identity/float write");
        Check(SetMod(lighting, "theme", "winter") == null && theme == "winter", "free text write");
        Check(SetMod(lighting, "hotkey", "F5") == null && key == SButton.F5, "single key write");
        Check(SetMod(lighting, "combo", "F5 + F5") == null && combo.Value == "F5 + F5", "key list write");
        Check(Schema(title).GetProperty("titleScreenOnly").GetBoolean(), "world state did not communicate title restriction");
        Check(SetMod(title, "world", true) != null, "game title restriction bypassed");
        Context.IsWorldReady = false;
        Check(!Schema(title).GetProperty("titleScreenOnly").GetBoolean() &&
            Schema(title).GetProperty("options").GetArrayLength() == 1, "title screen option not restored");
        Context.IsWorldReady = true;
        Check(Schema(custom).GetProperty("options").GetArrayLength() == 0 &&
            SetMod(custom, "custom", 1) != null, "custom-only misrepresented as live");

        // Remove a field from the same config, not merely the config object.
        lightingPage.Options.RemoveAt(0);
        Check(SetMod(lighting, "distance", 1) != null && brightness == 0.75f, "stale in-place field invoked");
        manager.Configs.Clear();
        Check(Set("distance", 6) != null && distance == 3, "stale mod callback was invoked");
        Check(JsonSerializer.SerializeToElement(Request(api.SnapshotAllMods)).GetArrayLength() == 0, "removed native registration was cached");

        api.LocateMenu = null; // Companion-owned standalone mode.
        api.Register(tractor, () => { }, () => throw new InvalidOperationException("save failed"));
        api.AddNumberOption(tractor, () => distance, n => distance = n, () => "distance", fieldId: "distance");
        api.AddTextOption(tractor, () => tool, v => tool = v, () => "Tool",
            allowedValues: new[] { "axe", "hoe", "Auto" }, formatAllowedValue: key => key == "axe" ? "Hache" : key,
            fieldId: "tool");
        Check(Options()[1].GetProperty("choiceLabels").GetProperty("axe").GetString() == "Hache",
            "standalone choice formatter not advertised");
        api.SetTitleScreenOnlyForNextOptions(tractor, true);
        api.AddBoolOption(tractor, () => enabled, v => enabled = v, () => "hidden", fieldId: "locked");
        Check(Options().GetArrayLength() == 2 && Set("locked", true) != null, "title-only guard");
        try { Set("distance", 7); throw new Exception("failed save was acknowledged"); }
        catch (InvalidOperationException ex) { Check(ex.Message == "save failed", "callback exception lost"); }
        bool ran = false;
        try { api.OnGameThread(() => ran = true, 1); throw new Exception("stalled game tick was acknowledged"); }
        catch (TimeoutException) { api.DrainMainThreadActions(); Check(!ran, "timed-out request applied later"); }
        Console.WriteLine($"GMCM contract: {_count} checks passed.");
        int gmcmChecks = _count;
        CheckLivePhotoCapture();
        Console.WriteLine($"Live Photo readback: {_count - gmcmChecks} checks passed.");
    }
}
