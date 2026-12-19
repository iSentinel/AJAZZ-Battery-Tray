using System.Text.Json;

namespace AjazzBatteryTray.Tests;

/// <summary>
/// Replays fixtures/protocol/apex_feature_reports.v1.json through the
/// Windows parser. The Rust crate in rust/crates/ajazz-protocol replays
/// the same file, so any difference between the two shows up here.
/// The corpus is checked strictly: an empty case list or a missing or
/// malformed expected field fails instead of passing silently.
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
        CaseResult[] results = root.GetProperty("cases").EnumerateArray()
            .Select(CheckCase).ToArray();
        return results.Length > 0
            ? results
            : new[] { new CaseResult("corpus cases", "corpus has no cases") };
    }

    /// <summary>Compare one case with ParseWindowsFeature and DescribeWindowsFeature.</summary>
    private static CaseResult CheckCase(JsonElement testCase)
    {
        string id = testCase.GetProperty("id").GetString() ?? "<no id>";
        byte[] bytes = ParseHex(testCase.GetProperty("bytes").GetString() ?? "");
        string? invalid = ReadExpected(testCase, out int? expectedPercent,
            out string expectedReason);
        if (invalid is not null)
            return new CaseResult(id, invalid);
        int? actualPercent = BatteryReportParser.ParseWindowsFeature(bytes);
        string actualReason = BatteryReportParser.DescribeWindowsFeature(bytes);
        if (actualPercent == expectedPercent && actualReason == expectedReason)
            return new CaseResult(id, null);
        return new CaseResult(id,
            $"got {actualPercent?.ToString() ?? "null"} / '{actualReason}', " +
            $"expected {expectedPercent?.ToString() ?? "null"} / '{expectedReason}'");
    }

    /// <summary>
    /// Read the expected result strictly. battery_percent must exist and be
    /// null or a whole number 1..100, reason must be non-empty, and outcome
    /// must agree with the percent. Returns an error text, or null when valid.
    /// The Windows parser has no trust level, so "trusted" and
    /// "baseline-only" both mean it returns the percent.
    /// </summary>
    internal static string? ReadExpected(JsonElement testCase, out int? percent,
        out string reason)
    {
        percent = null;
        reason = "";
        if (!testCase.TryGetProperty("expected", out JsonElement expected) ||
            !expected.TryGetProperty("battery_percent", out JsonElement value))
            return "missing expected.battery_percent";
        if (value.ValueKind == JsonValueKind.Number &&
            value.TryGetInt32(out int number) && number is >= 1 and <= 100)
            percent = number;
        else if (value.ValueKind != JsonValueKind.Null)
            return $"battery_percent must be null or 1..100, got {value}";
        reason = expected.TryGetProperty("reason", out JsonElement text)
            ? text.GetString() ?? "" : "";
        if (reason.Length == 0)
            return "missing expected.reason";
        string outcome = expected.TryGetProperty("outcome", out JsonElement kind)
            ? kind.GetString() ?? "" : "";
        bool consistent = outcome switch
        {
            "rejected" => percent is null,
            "trusted" or "baseline-only" => percent is not null,
            _ => false,
        };
        return consistent ? null : $"outcome '{outcome}' does not fit battery_percent";
    }

    /// <summary>Turn "05 00 0A" into bytes. An empty string means an empty reply.</summary>
    private static byte[] ParseHex(string text)
        => text.Split(' ', StringSplitOptions.RemoveEmptyEntries)
            .Select(pair => Convert.ToByte(pair, 16)).ToArray();
}
