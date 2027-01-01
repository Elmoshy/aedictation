using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Windows.Input;

namespace AEDictation
{
    public enum ActionType { Record, Calculator, Open, Media }

    public class TranscriptEntry
    {
        public DateTime Time { get; set; } = DateTime.Now;
        public string Provider { get; set; } = "";
        public string Language { get; set; } = "";
        public string Text { get; set; } = "";
        public string TimeText => Time.ToString("HH:mm:ss");
        public string MetaText => $"{TimeText}  ·  {Provider}  ·  {Language}";
    }

    public class ActionItem : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler PropertyChanged;
        private void N(params string[] names)
        {
            foreach (var n in names) PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(n));
        }

        private ActionType _type;
        private string _name = "", _target = "", _status = "", _kind = "";
        private int _vk, _mods;
        private bool _cap;

        public string Id { get; set; } = Guid.NewGuid().ToString("N");
        public string Name { get => _name; set { _name = value; N(nameof(Name)); } }

        [JsonConverter(typeof(JsonStringEnumConverter))]
        public ActionType Type
        {
            get => _type;
            set
            {
                _type = value;
                if (_type == ActionType.Media && string.IsNullOrEmpty(_target)) _target = "PlayPause";
                N(nameof(Type), nameof(TypeIndex), nameof(IsOpen), nameof(IsMedia), nameof(NoTarget), nameof(Hint), nameof(Target));
            }
        }

        public string Target { get => _target; set { _target = value; N(nameof(Target)); } }
        public int Vk { get => _vk; set { _vk = value; N(nameof(Vk), nameof(ShortcutText)); } }
        public int Mods { get => _mods; set { _mods = value; N(nameof(Mods), nameof(ShortcutText)); } }

        [JsonIgnore] public int TypeIndex { get => (int)_type; set { if (value >= 0 && value <= 3) Type = (ActionType)value; } }
        [JsonIgnore] public bool IsOpen => _type == ActionType.Open;
        [JsonIgnore] public bool IsMedia => _type == ActionType.Media;
        [JsonIgnore] public bool NoTarget => !(IsOpen || IsMedia);
        [JsonIgnore] public string Hint => _type switch
        {
            ActionType.Record => "Press once to start dictation and again to stop. Silence also stops recording.",
            ActionType.Calculator => "Opens Windows Calculator.",
            ActionType.Open => "Opens the selected file, app, or URL.",
            _ => "Sends a media key such as play, next track, or volume."
        };
        [JsonIgnore] public bool IsCapturing { get => _cap; set { _cap = value; N(nameof(IsCapturing), nameof(ShortcutText)); } }
        [JsonIgnore] public string ShortcutText => _cap ? "Press shortcut now..." : KeyNames.Describe(_vk, _mods);
        [JsonIgnore] public string Status { get => _status; set { _status = value; N(nameof(Status)); } }
        [JsonIgnore] public string StatusKind { get => _kind; set { _kind = value; N(nameof(StatusKind)); } }
    }

    public static class KeyNames
    {
        public static string Describe(int vk, int mods)
        {
            var p = new List<string>();
            if ((mods & 2) != 0) p.Add("Ctrl");
            if ((mods & 1) != 0) p.Add("Alt");
            if ((mods & 4) != 0) p.Add("Shift");
            if ((mods & 8) != 0) p.Add("Win");
            p.Add(vk == 0 ? "(not set)" : Name(vk));
            return string.Join(" + ", p);
        }

        private static string Name(int vk)
        {
            switch (vk)
            {
                case 0xB7: return "Calculator";
                case 0xB6: return "Launch App 1";
                case 0xB4: return "Mail";
                case 0xAC: return "Browser Home";
                case 0xB3: return "Play/Pause";
                case 0xB0: return "Next Track";
                case 0xB1: return "Prev Track";
                case 0xB2: return "Stop";
                case 0xAD: return "Mute";
                case 0xAE: return "Volume Down";
                case 0xAF: return "Volume Up";
                default:
                    var k = KeyInterop.KeyFromVirtualKey(vk);
                    return k == Key.None ? "0x" + vk.ToString("X") : k.ToString();
            }
        }
    }

    public class AppSettings
    {
        public const string DefaultGeminiModel = "gemini-transcribe-1";
        public const string DefaultOpenAiModel = "gpt-transcribe";

        [JsonPropertyName("provider")] public string Provider { get; set; } = "";
        [JsonPropertyName("gemini_api_key")] public string GeminiApiKey { get; set; } = "";
        [JsonPropertyName("gemini_model")] public string GeminiModel { get; set; } = DefaultGeminiModel;
        [JsonPropertyName("groq_api_key")] public string GroqApiKey { get; set; } = "";
        [JsonPropertyName("deepgram_api_key")] public string DeepgramApiKey { get; set; } = "";
        [JsonPropertyName("openai_api_key")] public string OpenAiApiKey { get; set; } = "";
        [JsonPropertyName("openai_model")] public string OpenAiModel { get; set; } = DefaultOpenAiModel;
        [JsonPropertyName("language")] public string Language { get; set; } = "";
        [JsonPropertyName("theme")] public string Theme { get; set; } = "light";
        [JsonPropertyName("auto_fallback")] public bool AutoFallback { get; set; } = true;

        // recording behaviour
        [JsonPropertyName("silence_ms")] public int SilenceMs { get; set; } = 1200;  // 0 = never auto-stop
        [JsonPropertyName("mic_device")] public int MicDevice { get; set; } = -1;    // -1 = system default
        [JsonPropertyName("log_transcripts")] public bool LogTranscripts { get; set; }

        // Read settings written by the older single-provider builds without
        // reusing a Gemini key with another provider.
        [JsonPropertyName("api_key")] public string LegacyGeminiKey { get; set; } = "";
        [JsonPropertyName("model")] public string LegacyGeminiModel { get; set; } = "";
        [JsonPropertyName("gemini_language")] public string LegacyGeminiLanguage { get; set; } = "";

        [JsonPropertyName("start_with_windows")] public bool StartWithWindows { get; set; }
        [JsonPropertyName("hotkey_vk")] public int LegacyVk { get; set; } = 0xB7;
        [JsonPropertyName("actions")] public List<ActionItem> Actions { get; set; }

        [JsonIgnore] public bool KeyDecryptWarning { get; set; }

        [JsonIgnore] public string ActiveApiKey => KeyForProvider(Provider);

        [JsonIgnore] public string ProviderName => DisplayName(Provider);

        public string KeyForProvider(string provider)
        {
            return provider switch
            {
                "gemini" => GeminiApiKey,
                "deepgram" => DeepgramApiKey,
                "openai" => OpenAiApiKey,
                _ => GroqApiKey
            };
        }

        public static string DisplayName(string provider)
        {
            return provider switch
            {
                "gemini" => "Google Gemini",
                "deepgram" => "Deepgram Nova-3",
                "openai" => "OpenAI",
                _ => "Groq Whisper"
            };
        }

        public static string Dir => Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "AEDictation");
        public static string FilePath => Path.Combine(Dir, "settings.json");

        private static readonly JsonSerializerOptions Opt = new JsonSerializerOptions
        {
            WriteIndented = true,
            PropertyNameCaseInsensitive = true
        };

        public static AppSettings Load()
        {
            AppSettings s = null;
            try
            {
                if (File.Exists(FilePath))
                    s = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(FilePath), Opt);
            }
            catch (Exception e) { Log.Write("settings load failed: " + e.Message); }

            if (s == null) s = new AppSettings();

            // keys written by older builds are plain text; upgrade them on load
            bool plainKeys = Secret.NeedsProtection(s.GeminiApiKey)
                          || Secret.NeedsProtection(s.GroqApiKey)
                          || Secret.NeedsProtection(s.DeepgramApiKey)
                          || Secret.NeedsProtection(s.OpenAiApiKey);

            bool f1, f2, f3, f4;
            s.GeminiApiKey = Secret.Unprotect(s.GeminiApiKey, out f1);
            s.GroqApiKey = Secret.Unprotect(s.GroqApiKey, out f2);
            s.DeepgramApiKey = Secret.Unprotect(s.DeepgramApiKey, out f3);
            s.OpenAiApiKey = Secret.Unprotect(s.OpenAiApiKey, out f4);
            s.KeyDecryptWarning = f1 || f2 || f3 || f4;

            // Older builds stored the Gemini key/model at the root level.
            if (string.IsNullOrWhiteSpace(s.GeminiApiKey) && !string.IsNullOrWhiteSpace(s.LegacyGeminiKey))
                s.GeminiApiKey = s.LegacyGeminiKey.Trim();
            if (string.IsNullOrWhiteSpace(s.GeminiModel))
                s.GeminiModel = string.IsNullOrWhiteSpace(s.LegacyGeminiModel)
                    ? DefaultGeminiModel : s.LegacyGeminiModel.Trim();
            // Google retired these for new keys (the API answers 404)
            if (s.GeminiModel == "gemini-2.0-flash-lite" || s.GeminiModel == "gemini-2.0-flash"
                || s.GeminiModel == "gemini-2.5-flash-lite"
                || s.GeminiModel == "gemini-2.5-flash"
                || s.GeminiModel == "gemini-3.1-flash-lite")
                s.GeminiModel = DefaultGeminiModel;

            if (string.IsNullOrWhiteSpace(s.OpenAiModel))
                s.OpenAiModel = DefaultOpenAiModel;

            if (!string.IsNullOrWhiteSpace(s.Provider))
                s.Provider = s.Provider.Trim().ToLowerInvariant();
            if (s.Provider != "groq" && s.Provider != "deepgram" && s.Provider != "gemini" && s.Provider != "openai")
                s.Provider = "gemini";

            if (string.IsNullOrWhiteSpace(s.Language))
                s.Language = s.LegacyGeminiLanguage == "ar" ? "ar" : "ar-en";
            if (s.Language != "ar" && s.Language != "en" && s.Language != "ar-en")
                s.Language = "ar-en";

            if (s.Theme != "dark" && s.Theme != "light") s.Theme = "light";

            if (s.SilenceMs < 0 || s.SilenceMs > 10000) s.SilenceMs = 1200;
            if (s.MicDevice < -1) s.MicDevice = -1;

            if (s.Actions == null || s.Actions.Count == 0)
            {
                s.Actions = new List<ActionItem>
                {
                    new ActionItem { Name = "Voice dictation", Type = ActionType.Record,
                                     Vk = s.LegacyVk == 0 ? 0xB7 : (s.LegacyVk & 0xFFFF), Mods = 0 }
                };
            }

            // migrated: clear the legacy slots so the old key is not written twice
            s.LegacyGeminiKey = "";
            s.LegacyGeminiModel = "";
            s.LegacyGeminiLanguage = "";

            // rewrite once so a migrated or legacy plain-text key becomes
            // encrypted (and the file is written atomically from now on)
            if (plainKeys || Secret.NeedsProtection(s.GeminiApiKey)) s.Save();
            return s;
        }

        public void Save()
        {
            try
            {
                Directory.CreateDirectory(Dir);

                // API keys are never written in plain text: DPAPI encrypts them
                // for the current Windows user only
                var node = JsonSerializer.SerializeToNode(this, Opt).AsObject();
                node["gemini_api_key"] = Secret.Protect(GeminiApiKey);
                node["groq_api_key"] = Secret.Protect(GroqApiKey);
                node["deepgram_api_key"] = Secret.Protect(DeepgramApiKey);
                node["openai_api_key"] = Secret.Protect(OpenAiApiKey);
                string json = node.ToJsonString(new JsonSerializerOptions { WriteIndented = true });

                // write to a temp file first: a crash or power loss mid-write can
                // no longer leave a truncated settings.json (that wiped the keys)
                string tmp = FilePath + ".tmp";
                string bak = FilePath + ".bak";
                File.WriteAllText(tmp, json);
                if (File.Exists(FilePath))
                {
                    try { File.Replace(tmp, FilePath, bak, true); }
                    catch
                    {
                        File.Copy(tmp, FilePath, true);
                        try { File.Delete(tmp); } catch { }
                    }
                }
                else File.Move(tmp, FilePath);
            }
            catch (Exception e) { Log.Write("settings save failed: " + e.Message); }
        }
    }

    // The latest recording as a WAV file (16 kHz mono 16-bit), saved right after
    // recording stops and deleted once transcription succeeds. It survives network
    // failures, cancellations and app restarts so the tray menu can retry it
    // without asking the user to speak again.
    public static class LastRecording
    {
        private const int WavHeaderBytes = 44;

        public static string FilePath => Path.Combine(AppSettings.Dir, "last-recording.wav");

        public static bool Exists()
        {
            try { return File.Exists(FilePath) && new FileInfo(FilePath).Length > WavHeaderBytes + 2; }
            catch { return false; }
        }

        public static void Save(byte[] pcm)
        {
            if (pcm == null || pcm.Length == 0) return;
            try
            {
                Directory.CreateDirectory(AppSettings.Dir);
                byte[] wav = SpeechToTextService.BuildWav(pcm);
                string tmp = FilePath + ".tmp";
                File.WriteAllBytes(tmp, wav);
                if (File.Exists(FilePath))
                {
                    try { File.Replace(tmp, FilePath, null, true); }
                    catch
                    {
                        File.Copy(tmp, FilePath, true);
                        try { File.Delete(tmp); } catch { }
                    }
                }
                else File.Move(tmp, FilePath);
                Log.Write("last recording saved: " + (pcm.Length / 2 / AudioService.SampleRate)
                    + "s, " + (pcm.Length / 1024) + " KB pcm");
            }
            catch (Exception e) { Log.Write("last recording save failed: " + e.Message); }
        }

        public static bool TryLoad(out byte[] pcm)
        {
            pcm = null;
            try
            {
                if (!File.Exists(FilePath)) return false;
                byte[] wav = File.ReadAllBytes(FilePath);
                if (wav.Length <= WavHeaderBytes + 2) return false;
                if (wav[0] != 'R' || wav[1] != 'I' || wav[2] != 'F' || wav[3] != 'F'
                    || wav[8] != 'W' || wav[9] != 'A' || wav[10] != 'V' || wav[11] != 'E')
                {
                    Log.Write("last recording file is not a WAV; ignoring it");
                    return false;
                }
                int len = wav.Length - WavHeaderBytes;
                pcm = new byte[len];
                Buffer.BlockCopy(wav, WavHeaderBytes, pcm, 0, len);
                return true;
            }
            catch (Exception e)
            {
                Log.Write("last recording load failed: " + e.Message);
                pcm = null;
                return false;
            }
        }

        public static void Delete()
        {
            try { if (File.Exists(FilePath)) File.Delete(FilePath); }
            catch (Exception e) { Log.Write("last recording delete failed: " + e.Message); }
        }
    }

    // The app's own store of the latest transcripts, independent of the Windows
    // clipboard and of the current process: Copy Last and the History tab keep
    // working after a restart, and Clear History deletes the file.
    public static class HistoryStore
    {
        public const int MaxEntries = 10;
        private static readonly JsonSerializerOptions Opt = new JsonSerializerOptions { WriteIndented = true };

        public static string FilePath => Path.Combine(AppSettings.Dir, "history.json");

        public static List<TranscriptEntry> Load()
        {
            var list = new List<TranscriptEntry>();
            try
            {
                if (!File.Exists(FilePath)) return list;
                var loaded = JsonSerializer.Deserialize<List<TranscriptEntry>>(File.ReadAllText(FilePath), Opt);
                if (loaded != null)
                {
                    foreach (var e in loaded)
                    {
                        if (e == null || string.IsNullOrEmpty(e.Text)) continue;
                        list.Add(e);
                        if (list.Count >= MaxEntries) break;
                    }
                }
            }
            catch (Exception e) { Log.Write("history load failed: " + e.Message); }
            return list;
        }

        public static void Save(List<TranscriptEntry> history)
        {
            try
            {
                Directory.CreateDirectory(AppSettings.Dir);
                var take = new List<TranscriptEntry>();
                if (history != null)
                {
                    foreach (var e in history)
                    {
                        if (e == null) continue;
                        take.Add(e);
                        if (take.Count >= MaxEntries) break;
                    }
                }
                // Write to a temp file first, like settings.json, so a crash mid-write
                // cannot leave a truncated history behind.
                string tmp = FilePath + ".tmp";
                File.WriteAllText(tmp, JsonSerializer.Serialize(take, Opt));
                if (File.Exists(FilePath))
                {
                    try { File.Replace(tmp, FilePath, null, true); }
                    catch
                    {
                        File.Copy(tmp, FilePath, true);
                        try { File.Delete(tmp); } catch { }
                    }
                }
                else File.Move(tmp, FilePath);
            }
            catch (Exception e) { Log.Write("history save failed: " + e.Message); }
        }

        public static void Clear()
        {
            try { if (File.Exists(FilePath)) File.Delete(FilePath); }
            catch (Exception e) { Log.Write("history clear failed: " + e.Message); }
        }
    }

    /// <summary>
    /// Encrypts API keys with the Windows Data Protection API (crypt32), so a
    /// copied settings.json cannot be read on another PC or by another user.
    /// No third-party package: plain P/Invoke.
    /// </summary>
    internal static class Secret
    {
        private const string Prefix = "dpapi:";
        private const int UIForbidden = 0x1;

        [StructLayout(LayoutKind.Sequential)]
        private struct DataBlob
        {
            public int cbData;
            public IntPtr pbData;
        }

        [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern bool CryptProtectData(ref DataBlob pDataIn, string szDataDescr,
            IntPtr pOptionalEntropy, IntPtr pvReserved, IntPtr pPromptStruct, int dwFlags, out DataBlob pDataOut);

        [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
        private static extern bool CryptUnprotectData(ref DataBlob pDataIn, IntPtr ppszDataDescr,
            IntPtr pOptionalEntropy, IntPtr pvReserved, IntPtr pPromptStruct, int dwFlags, out DataBlob pDataOut);

        [DllImport("kernel32.dll")]
        private static extern IntPtr LocalFree(IntPtr hMem);

        public static bool IsProtected(string value) =>
            !string.IsNullOrEmpty(value) && value.StartsWith(Prefix, StringComparison.Ordinal);

        public static bool NeedsProtection(string value) =>
            !string.IsNullOrWhiteSpace(value) && !IsProtected(value);

        public static string Protect(string plain)
        {
            if (string.IsNullOrWhiteSpace(plain)) return "";
            if (IsProtected(plain)) return plain;
            try
            {
                byte[] data = Encoding.UTF8.GetBytes(plain);
                var input = new DataBlob { cbData = data.Length, pbData = Marshal.AllocHGlobal(data.Length) };
                try
                {
                    Marshal.Copy(data, 0, input.pbData, data.Length);
                    DataBlob output;
                    if (!CryptProtectData(ref input, "AEDictation API key", IntPtr.Zero,
                            IntPtr.Zero, IntPtr.Zero, UIForbidden, out output))
                        return plain;   // never lose the key because of an API failure
                    try
                    {
                        byte[] enc = new byte[output.cbData];
                        Marshal.Copy(output.pbData, enc, 0, enc.Length);
                        return Prefix + Convert.ToBase64String(enc);
                    }
                    finally { LocalFree(output.pbData); }
                }
                finally { Marshal.FreeHGlobal(input.pbData); }
            }
            catch (Exception e)
            {
                Log.Write("key protect failed: " + e.Message);
                return plain;
            }
        }

        public static string Unprotect(string stored, out bool failed)
        {
            failed = false;
            if (string.IsNullOrWhiteSpace(stored)) return "";
            if (!IsProtected(stored)) return stored.Trim();
            try
            {
                byte[] enc = Convert.FromBase64String(stored.Substring(Prefix.Length));
                if (enc.Length == 0) return "";
                var input = new DataBlob { cbData = enc.Length, pbData = Marshal.AllocHGlobal(enc.Length) };
                try
                {
                    Marshal.Copy(enc, 0, input.pbData, enc.Length);
                    DataBlob output;
                    if (!CryptUnprotectData(ref input, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero,
                            IntPtr.Zero, UIForbidden, out output))
                    {
                        Log.Write("key unprotect failed: Windows error " + Marshal.GetLastWin32Error());
                        failed = true;
                        return "";
                    }
                    try
                    {
                        byte[] plain = new byte[output.cbData];
                        Marshal.Copy(output.pbData, plain, 0, plain.Length);
                        return Encoding.UTF8.GetString(plain);
                    }
                    finally { LocalFree(output.pbData); }
                }
                finally { Marshal.FreeHGlobal(input.pbData); }
            }
            catch (Exception e)
            {
                Log.Write("key unprotect failed: " + e.Message);
                failed = true;
                return "";
            }
        }
    }
}