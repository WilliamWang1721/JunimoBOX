using System;
using JunimoBox.Companion;

static class Program
{
    private static void Check(bool result, string name)
    {
        if (!result) throw new InvalidOperationException(name);
    }

    private static int Main()
    {
        var firstSave = new LivePhotoSavedTokens();
        var firstGeneration = firstSave.Generation;
        string token = firstSave.Issue(firstGeneration) ?? throw new InvalidOperationException("missing token");
        Check(!new LivePhotoSavedTokens().Consume(token), "token must belong to the current game process");
        Check(!firstSave.Consume(null) && !firstSave.Consume("not a token"), "invalid completions must not render");
        Check(firstSave.Consume(token) && !firstSave.Consume(token), "one completion produces one notice");
        var pending = firstSave.Issue(firstGeneration);
        firstSave.Reset();
        Check(!firstSave.Consume(pending), "returning to title invalidates pending notices");
        Check(firstSave.Issue(firstGeneration) is null, "old worker must not publish into the next save");
        Check(firstSave.Issue(firstSave.Generation) is not null, "new save has fresh tokens");

        var firstOfMany = firstSave.Issue(firstSave.Generation);
        string? newest = null;
        for (int i = 0; i < 64; i++) newest = firstSave.Issue(firstSave.Generation);
        Check(!firstSave.Consume(firstOfMany) && firstSave.Consume(newest), "pending notices are bounded");

        Check(GameHudText.Saved("zh", false) == "实况照片已保存", "Chinese completion text");
        Check(GameHudText.Saved("zh", true) == "关键帧已保存", "do not present a still image as motion");
        Check(GameHudText.Saved("mod", false) == "Live Photo saved", "unknown languages fall back to English");
        var zh = GameHudText.Status("zh", 2, "Fall", 17, "06:20", 3, "GreenRain", 42, 9, 1, 2, 3);
        Check(zh.Item1 == "第2年秋季17日 06:20 | 运气 +3% | 明日: 绿雨", "Chinese date, luck, season and weather");
        Check(zh.Item2 == "42G (+9G) | 作物:1 机器:2 待抚摸:3", "Chinese farm counts");
        foreach (var language in new[] { "en", "ja", "ko", "de", "es", "fr", "hu", "it", "pt", "ru", "th", "tr" })
        {
            Check(GameHudText.Saved(language, true) != GameHudText.Saved(language, false), language);
            foreach (var weather in new[] { "Sun", "Rain", "Storm", "Debris", "Snow", "Festival", "GreenRain", "Wedding", "modded" })
                Check(GameHudText.Status(language, 2, "Spring", 17, "06:20", -3, weather, 42, 9, 1, 2, 3).Item1.Contains("-3%"), language);
        }
        Console.WriteLine("Live Photo game HUD fixtures passed.");
        return 0;
    }
}
