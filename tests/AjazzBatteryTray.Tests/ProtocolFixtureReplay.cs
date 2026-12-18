using System.Text.Json;

namespace AjazzBatteryTray.Tests;

/// <summary>
/// Replays fixtures/protocol/apex_feature_reports.v1.json through the
/// Windows parser. The Rust crate in rust/crates/ajazz-protocol replays
/// the same file, so any difference between the two shows up here.
/// </summary>
internal static class ProtocolFixtureReplay
{
    /// <summary>Corpus file name; the test project copies it next to the binary.</summary>
    private const string CorpusFile = "apex_feature_reports.v1.json";

    /// <summary>One result line: case ID and an error text, or null when it matched.</summary>
    internal readonly record struct CaseResult(string Id, string? Error);

    /// <summary>Run every corpus case and report each outcome.</summary>
    internal static IReadOnlyList<CaseResult> Run()
    {
        string path = Path.Combine(AppContext.BaseDirectory, CorpusFile);
        using JsonDocument corpus = JsonDocument.Parse(File.ReadAllText(path));
        JsonElement root = corpus.RootElement;
        if (root.GetProperty("schema").GetString() != "ajazz-apex-feature-report-fixtures" ||
            root.GetProperty("version").GetInt32() != 1)
            return new[] { new CaseResult("corpus header", "unexpected schema or version") };
        return root.GetProperty("cases").EnumerateArray().Select(CheckCase).ToArray();
    }

    /// <summary>Compare one case with ParseWindowsFeature and DescribeWindowsFeature.</summary>
    private static CaseResult CheckCase(JsonElement testCase)
    {
        string id = testCase.GetProperty("id").GetString() ?? "<no id>";
        byte[] bytes = ParseHex(testCase.GetProperty("bytes").GetString() ?? "");
        JsonElement expected = testCase.GetProperty("expected");
        JsonElement percent = expected.GetProperty("battery_percent");
        int? expectedPercent = percent.ValueKind == JsonValueKind.Null ? null : percent.GetInt32();
        string expectedReason = expected.GetProperty("reason").GetString() ?? "";
        int? actualPercent = BatteryReportParser.ParseWindowsFeature(bytes);
        string actualReason = BatteryReportParser.DescribeWindowsFeature(bytes);
        if (actualPercent == expectedPercent && actualReason == expectedReason)
            return new CaseResult(id, null);
        return new CaseResult(id,
            $"got {actualPercent?.ToString() ?? "null"} / '{actualReason}', " +
            $"expected {expectedPercent?.ToString() ?? "null"} / '{expectedReason}'");
    }

    /// <summary>Turn "05 00 0A" into bytes. An empty string means an empty reply.</summary>
    private static byte[] ParseHex(string text)
        => text.Split(' ', StringSplitOptions.RemoveEmptyEntries)
            .Select(pair => Convert.ToByte(pair, 16)).ToArray();
}
