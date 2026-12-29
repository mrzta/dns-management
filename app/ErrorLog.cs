namespace DnsManagement;

/// <summary>Records unexpected errors on this PC, so a crash can be explained afterwards. Never sent anywhere.</summary>
internal static class ErrorLog
{
    private const long Largest = 256 * 1024;
    private static readonly Lock Gate = new();

    public static string FilePath => Path.Combine(Session.DataFolder, "errors.log");

    public static void Write(string where, Exception? error)
    {
        try
        {
            lock (Gate)
            {
                Directory.CreateDirectory(Session.DataFolder);
                if (File.Exists(FilePath) && new FileInfo(FilePath).Length > Largest) File.Delete(FilePath);
                File.AppendAllText(FilePath, $"{DateTime.Now:yyyy-MM-dd HH:mm:ss} {typeof(ErrorLog).Assembly.GetName().Version} {where}\n{error}\n\n");
            }
        }
        catch (Exception) { } // logging must never cause another problem
    }
}
