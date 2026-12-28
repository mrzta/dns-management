using System.Runtime.InteropServices;
using System.Text.Json.Nodes;

namespace DnsManagement;

/// <summary>An error whose message is written for the person using the app.</summary>
public sealed class CoreException(string kind, string message) : Exception(message)
{
    public string Kind { get; } = kind;
}

/// <summary>Calls the Rust core: JSON in, JSON out.</summary>
internal static partial class Core
{
    [LibraryImport("dnscore", StringMarshalling = StringMarshalling.Utf8)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.AssemblyDirectory)]
    private static partial nint core_call(ulong session, string input);

    [LibraryImport("dnscore")]
    [DefaultDllImportSearchPaths(DllImportSearchPath.AssemblyDirectory)]
    private static partial void core_free(nint text);

    public static JsonNode? Call(ulong session, string op, params (string Name, JsonNode? Value)[] args)
    {
        var input = new JsonObject { ["op"] = op };
        foreach (var (name, value) in args) input[name] = value;
        var pointer = core_call(session, input.ToJsonString());
        JsonNode reply;
        try { reply = JsonNode.Parse(Marshal.PtrToStringUTF8(pointer)!)!; }
        finally { core_free(pointer); }
        if (!(bool)reply["ok"]!) throw new CoreException((string)reply["kind"]!, (string)reply["message"]!);
        var result = reply["result"];
        reply.AsObject().Remove("result");
        return result;
    }
}
