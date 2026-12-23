using System.Text.Json;

namespace AjazzBatteryTray.Tests;

/// <summary>
/// Replays the shared corpus files in protocol/fixtures/ through the
/// Windows parsers. The Rust crate in rust/crates/ajazz-protocol replays
/// the same files, so any difference between the two shows up here.
/// The corpus is checked strictly: an empty case list or a missing or
/// malformed expected field fails instead of passing silently.
/// </summary>
internal static class ProtocolFixtureReplay
{
    /// <summary>APEX receiver corpus (feature report 05).</summary>
    internal const string ApexCorpus = "apex_feature_reports.v2.json";

    /// <summary>AULA L99 dongle corpus (battery query 0x20).</summary>
    internal const string AulaCorpus = "aula_l99_battery_replies.v1.json";

    /// <summary>One result line: case ID and an error text, or null when it matched.</summary>
    internal readonly record struct CaseResult(string Id, string? Error);

    /// <summary>
    /// What a parser returned for one reply. Reason is null when the
    /// parser gives no reason text, and then only the percent is compared.
    /// </summary>
    internal readonly record struct Decoded(int? Percent, string? Reason);

    /// <summary>Replay the APEX corpus through BatteryReportParser.</summary>
    internal static IReadOnlyList<CaseResult> RunApex()
        => Run(ApexCorpus, "ajazz-apex-feature-report-fixtures", 2, bytes => new Decoded(
            BatteryReportParser.ParseWindowsFeature(bytes),
            BatteryReportParser.DescribeWindowsFeature(bytes)));

    /// <summary>Replay the AULA corpus through AulaL99Protocol (percent only).</summary>
    internal static IReadOnlyList<CaseResult> RunAula()
        => Run(AulaCorpus, "ajazz-aula-l99-battery-fixtures", 1, bytes => new Decoded(
            AulaL99Protocol.ParseBatteryReply(bytes), null));

    /// <summary>Read one top-level hex field of a corpus, such as approved_request.</summary>
    internal static byte[] ReadHexField(string corpusFile, string field)
    {
        using JsonDocument corpus = Load(corpusFile);
        return ParseHex(corpus.RootElement.GetProperty(field).GetString() ?? "");
    }

    /// <summary>Run every case of one corpus and report each outcome.</summary>
    private static IReadOnlyList<CaseResult> Run(string corpusFile, string schema, int version,
        Func<byte[], Decoded> decode)
    {
        using JsonDocument corpus = Load(corpusFile);
        JsonElement root = corpus.RootElement;
        if (root.GetProperty("schema").GetString() != schema ||
            root.GetProperty("version").GetInt32() != version)
            return new[] { new CaseResult(corpusFile, "unexpected schema or version") };
        CaseResult[] results = root.GetProperty("cases").EnumerateArray()
            .Select(testCase => CheckCase(testCase, decode)).ToArray();
        return results.Length > 0
            ? results
            : new[] { new CaseResult(corpusFile, "corpus has no cases") };
    }

    /// <summary>Open a corpus file; the test project copies it next to the binary.</summary>
    private static JsonDocument Load(string corpusFile)
        => JsonDocument.Parse(File.ReadAllText(
            Path.Combine(AppContext.BaseDirectory, corpusFile)));

    /// <summary>Compare one case with the parser result.</summary>
    private static CaseResult CheckCase(JsonElement testCase, Func<byte[], Decoded> decode)
    {
        string id = testCase.GetProperty("id").GetString() ?? "<no id>";
        byte[] bytes = ParseHex(testCase.GetProperty("bytes").GetString() ?? "");
        string? invalid = ReadExpected(testCase, out int? expectedPercent,
            out string expectedReason);
        if (invalid is not null)
            return new CaseResult(id, invalid);
        Decoded actual = decode(bytes);
        bool reasonMatches = actual.Reason is null || actual.Reason == expectedReason;
        if (actual.Percent == expectedPercent && reasonMatches)
            return new CaseResult(id, null);
        return new CaseResult(id,
            $"got {actual.Percent?.ToString() ?? "null"} / '{actual.Reason}', " +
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

    /// <summary>
    /// Turn "05 00 0A" into bytes. An empty string means an empty reply.
    /// Every token must be exactly two ASCII hex digits, so a malformed
    /// corpus (signs, 0x, one or three digits) fails instead of loading.
    /// </summary>
    internal static byte[] ParseHex(string text)
        => text.Split(' ', StringSplitOptions.RemoveEmptyEntries)
            .Select(ParseHexPair).ToArray();

    /// <summary>Convert one two-digit token, refusing anything else.</summary>
    private static byte ParseHexPair(string pair)
        => pair.Length == 2 && pair.All(char.IsAsciiHexDigit)
            ? Convert.ToByte(pair, 16)
            : throw new FormatException($"bad hex byte '{pair}'");
}
