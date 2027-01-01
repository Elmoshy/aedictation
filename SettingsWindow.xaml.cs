using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Diagnostics;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Media;

namespace AEDictation
{
    public partial class SettingsWindow : Window
    {
        private static readonly string[] GeminiModels =
        {
            "gemini-transcribe-1",
            "gemini-3.5-transcribe",
            "gemini-3.5-flash-lite",
            "gemini-3.6-flash",
            "gemini-flash-lite-latest",
            "gemini-3.5-flash"
        };

        private static readonly string[] OpenAiModels =
        {
            "gpt-transcribe",
            "gpt-4o-mini-transcribe",
            "gpt-4o-transcribe",
            "whisper-1"
        };

        private readonly AppSettings _s;
        private readonly HotkeyService _hk;
        private readonly List<TranscriptEntry> _history;
        private readonly ObservableCollection<ActionItem> _items;
        private readonly ObservableCollection<TranscriptEntry> _historyView;
        private ActionItem _capturing;
        private bool _loading;
        private bool _dark;
        private bool _masked = true;
        private bool _skipSave;
        private bool _syncingNav;
        private bool _micsLoaded;
        private bool _sidebarCompact;
        private bool _syncingModel;
        private string _loadedProvider;
        private string _geminiModelDraft;
        private string _openAiModelDraft;
        private string _updateUrl = "https://github.com/Elmoshy/aedictation/releases";
        private Snapshot _snap;

        private sealed class Snapshot
        {
            public string Provider, GeminiApiKey, GroqApiKey, DeepgramApiKey, OpenAiApiKey;
            public string GeminiModel, OpenAiModel, Language, Theme;
            public bool StartWithWindows, LogTranscripts, AutoFallback;
            public int SilenceMs, MicDevice;
            public List<ActionItem> Actions;
        }

        public SettingsWindow(AppSettings s, HotkeyService hk, List<TranscriptEntry> history = null)
        {
            InitializeComponent();
            _s = s;
            _hk = hk;
            _history = history ?? new List<TranscriptEntry>();

            _loading = true;
            _dark = s.Theme != "light";
            ApplyTheme(_dark);
            ThemeDark.IsChecked = _dark;
            ThemeLight.IsChecked = !_dark;
            Loaded += (_, __) => LoadMicsAsync();

            _items = new ObservableCollection<ActionItem>(s.Actions);
            _items.CollectionChanged += (_, __) => UpdateEmptyState();
            List.ItemsSource = _items;

            _historyView = new ObservableCollection<TranscriptEntry>(_history);
            HistoryList.ItemsSource = _historyView;
            UpdateHistoryEmptyState();

            DecryptWarnBanner.Visibility = s.KeyDecryptWarning ? Visibility.Visible : Visibility.Collapsed;

            _geminiModelDraft = string.IsNullOrWhiteSpace(s.GeminiModel) ? AppSettings.DefaultGeminiModel : s.GeminiModel;
            _openAiModelDraft = string.IsNullOrWhiteSpace(s.OpenAiModel) ? AppSettings.DefaultOpenAiModel : s.OpenAiModel;

            string prov = s.Provider == "groq" || s.Provider == "deepgram" || s.Provider == "openai"
                ? s.Provider
                : "gemini";
            _loadedProvider = prov;
            ProviderGemini.IsChecked = prov == "gemini";
            ProviderGroq.IsChecked = prov == "groq";
            ProviderDeepgram.IsChecked = prov == "deepgram";
            ProviderOpenAI.IsChecked = prov == "openai";
            ApiBox.Text = KeyFor(prov);
            AutoFallbackChk.IsChecked = s.AutoFallback;

            string lang = s.Language == "ar" || s.Language == "en" ? s.Language : "ar-en";
            LangAr.IsChecked = lang == "ar";
            LangEn.IsChecked = lang == "en";
            LangArEn.IsChecked = lang == "ar-en";

            StartupChk.IsChecked = Startup.IsEnabled();

            SilenceBox.SelectedValue = s.SilenceMs.ToString();
            if (SilenceBox.SelectedIndex < 0) SilenceBox.SelectedValue = "1200";

            MicBox.Items.Add(new ComboBoxItem { Content = "System default", Tag = "-1" });
            MicBox.SelectedIndex = 0;

            LogChk.IsChecked = s.LogTranscripts;
            ApplyApiMask();
            UpdateProviderHelp();
            UpdateKeyChip();
            _loading = false;

            UpdateEmptyState();
            ShowPage("provider");
            _hk.RegisterAll(_s.Actions);
            _snap = CaptureSnapshot();
        }

        private Snapshot CaptureSnapshot() => new Snapshot
        {
            Provider = _s.Provider,
            GeminiApiKey = _s.GeminiApiKey,
            GroqApiKey = _s.GroqApiKey,
            DeepgramApiKey = _s.DeepgramApiKey,
            OpenAiApiKey = _s.OpenAiApiKey,
            GeminiModel = _s.GeminiModel,
            OpenAiModel = _s.OpenAiModel,
            Language = _s.Language,
            Theme = _s.Theme,
            StartWithWindows = Startup.IsEnabled(),
            LogTranscripts = _s.LogTranscripts,
            AutoFallback = _s.AutoFallback,
            SilenceMs = _s.SilenceMs,
            MicDevice = _s.MicDevice,
            Actions = _s.Actions.Select(CloneAction).ToList()
        };

        private static ActionItem CloneAction(ActionItem a) => new ActionItem
        {
            Id = a.Id, Name = a.Name, Type = a.Type, Target = a.Target, Vk = a.Vk, Mods = a.Mods
        };

        // ---------- theme (exact settings.html Glacial Frost palette) ----------
        private static Color C(string hex) => (Color)ColorConverter.ConvertFromString(hex);
        private static SolidColorBrush SB(string hex) { var b = new SolidColorBrush(C(hex)); b.Freeze(); return b; }

        private void OnThemeChecked(object sender, RoutedEventArgs e)
        {
            if (_loading) return;
            bool dark = ThemeDark.IsChecked == true;
            if (dark == _dark) return;
            _dark = dark;
            ApplyTheme(dark);
        }

        private void ApplyTheme(bool dark)
        {
            var r = Resources;
            if (dark)
            {
                r["ShellBg"] = SB("#F0101415");
                r["ShellBorder"] = SB("#1AFFFFFF");
                r["TopBarBg"] = SB("#B8181C1D");
                r["SidebarBg"] = SB("#A6181C1D");
                r["Divider"] = SB("#14FFFFFF");

                r["CardBg"] = SB("#CC1C2021");
                r["CardBorder"] = SB("#12FFFFFF");
                r["SurfaceLow"] = SB("#FF181C1D");
                r["SurfaceHigh"] = SB("#FF272B2B");
                r["SurfaceHighest"] = SB("#FF323536");
                r["FieldBg"] = SB("#FF141819");
                r["TrackBg"] = SB("#FF202425");
                r["SegActiveBg"] = SB("#FF0B0F10");
                r["PopupBg"] = SB("#F51C2021");
                r["TileSelectedBg"] = SB("#FF272B2B");
                r["BtnBg"] = SB("#FF272B2B");
                r["IconBtnBg"] = SB("#99272B2B");
                r["NavHover"] = SB("#99272B2B");

                r["Primary"] = SB("#FF87D2E1");
                r["OnPrimary"] = SB("#FF00363E");
                r["PrimaryTint"] = SB("#2687D2E1");
                r["OnSurface"] = SB("#FFE0E3E4");
                r["OnSurfaceVar"] = SB("#FFBEC8CB");
                r["TextMuted"] = SB("#FF889295");
                r["OutlineVar"] = SB("#1EFFFFFF");

                r["OkFg"] = SB("#FF5ED7A8");
                r["WarnFg"] = SB("#FFFFB77E");
                r["WarnChipBg"] = SB("#26FFB77E");
                r["ErrorFg"] = SB("#FFFFB4AB");
                r["ErrorContainer"] = SB("#FF93000A");
                r["OnErrorContainer"] = SB("#FFFFDAD6");
            }
            else
            {
                r["ShellBg"] = SB("#F5F7FAFA");
                r["ShellBorder"] = SB("#80BEC8CB");
                r["TopBarBg"] = SB("#CCFFFFFF");
                r["SidebarBg"] = SB("#CCF1F4F5");
                r["Divider"] = SB("#4DBEC8CB");

                r["CardBg"] = SB("#EEFFFFFF");
                r["CardBorder"] = SB("#66BEC8CB");
                r["SurfaceLow"] = SB("#FFF1F4F5");
                r["SurfaceHigh"] = SB("#FFE6E9E9");
                r["SurfaceHighest"] = SB("#FFE0E3E4");
                r["FieldBg"] = SB("#FFFFFFFF");
                r["TrackBg"] = SB("#FFDCE3E5");
                r["SegActiveBg"] = SB("#FFFFFFFF");
                r["PopupBg"] = SB("#FCFFFFFF");
                r["TileSelectedBg"] = SB("#FFFFFFFF");
                r["BtnBg"] = SB("#FFFFFFFF");
                r["IconBtnBg"] = SB("#CCFFFFFF");
                r["NavHover"] = SB("#99E6E9E9");

                r["Primary"] = SB("#FF00515C");
                r["OnPrimary"] = SB("#FFFFFFFF");
                r["PrimaryTint"] = SB("#1F00515C");
                r["OnSurface"] = SB("#FF181C1D");
                r["OnSurfaceVar"] = SB("#FF3F484A");
                r["TextMuted"] = SB("#FF6F797B");
                r["OutlineVar"] = SB("#80BEC8CB");

                r["OkFg"] = SB("#FF16805B");
                r["WarnFg"] = SB("#FFB45309");
                r["WarnChipBg"] = SB("#1AB45309");
                r["ErrorFg"] = SB("#FFBA1A1A");
                r["ErrorContainer"] = SB("#FFFFDAD6");
                r["OnErrorContainer"] = SB("#FF93000A");
            }

            if (ApiMask != null)
            {
                ApplyApiMask();
                UpdateKeyChip();
            }
        }

        // ---------- window chrome ----------
        private void OnTitleBarMouseDown(object sender, MouseButtonEventArgs e)
        {
            if (e.ChangedButton == MouseButton.Left)
            {
                try { DragMove(); } catch { }
            }
        }

        private void OnMinimize(object sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;
        private void OnCloseWindow(object sender, RoutedEventArgs e) => Close();

        private void OnToggleSidebar(object sender, RoutedEventArgs e)
        {
            _sidebarCompact = !_sidebarCompact;
            SidebarCol.Width = new GridLength(_sidebarCompact ? 76 : 272);
            SidebarDock.Margin = _sidebarCompact ? new Thickness(12, 18, 12, 18) : new Thickness(16, 18, 16, 18);
            var vis = _sidebarCompact ? Visibility.Collapsed : Visibility.Visible;
            NavTextProvider.Visibility = vis;
            NavTextLanguage.Visibility = vis;
            NavTextMic.Visibility = vis;
            NavTextActions.Visibility = vis;
            NavTextAbout.Visibility = vis;
            AppearanceLabel.Visibility = vis;
            ThemePanel.Visibility = vis;
            StartupRow.Visibility = vis;
            SaveText.Visibility = vis;
            CancelBtn.Visibility = vis;
            VersionLabel.Visibility = vis;
        }

        // ---------- navigation ----------
        private void OnNav(object sender, RoutedEventArgs e)
        {
            if (_syncingNav) return;
            ShowPage((string)((FrameworkElement)sender).Tag ?? "provider");
        }

        private void ShowPage(string page)
        {
            if (PanelProvider == null) return;
            if (string.IsNullOrEmpty(page)) page = "provider";

            PanelProvider.Visibility = page == "provider" ? Visibility.Visible : Visibility.Collapsed;
            PanelLanguage.Visibility = page == "language" ? Visibility.Visible : Visibility.Collapsed;
            PanelMicrophone.Visibility = page == "microphone" ? Visibility.Visible : Visibility.Collapsed;
            PanelActions.Visibility = page == "actions" ? Visibility.Visible : Visibility.Collapsed;
            PanelAbout.Visibility = page == "about" ? Visibility.Visible : Visibility.Collapsed;

            _syncingNav = true;
            NavProvider.IsChecked = page == "provider";
            NavLanguage.IsChecked = page == "language";
            NavMic.IsChecked = page == "microphone";
            NavActions.IsChecked = page == "actions";
            NavAbout.IsChecked = page == "about";
            _syncingNav = false;
        }

        // ---------- microphones ----------
        private void LoadMicsAsync(int? preferredMic = null)
        {
            int savedMic = preferredMic ?? _s.MicDevice;
            System.Threading.Tasks.Task.Run(() => AudioRecorder.GetDevices()).ContinueWith(t =>
            {
                if (t.IsFaulted || t.Result == null) return;
                Dispatcher.BeginInvoke(new Action(() =>
                {
                    if (!IsLoaded) return;
                    MicBox.Items.Clear();
                    MicBox.Items.Add(new ComboBoxItem { Content = "System default", Tag = "-1" });
                    foreach (var d in t.Result)
                        MicBox.Items.Add(new ComboBoxItem { Content = d.Name, Tag = d.Index.ToString() });
                    MicBox.SelectedValue = savedMic.ToString();
                    if (MicBox.SelectedIndex < 0) MicBox.SelectedIndex = 0;
                    _micsLoaded = true;
                }));
            });
        }

        private void OnRefreshMics(object sender, RoutedEventArgs e)
        {
            int current = -1;
            if (MicBox.SelectedValue != null) int.TryParse(MicBox.SelectedValue.ToString(), out current);
            LoadMicsAsync(current);
        }

        // ---------- api key ----------
        private void OnApiTextChanged(object sender, TextChangedEventArgs e)
        {
            if (ApiMask == null) return;
            string txt = ApiBox.Text ?? "";
            ApiMask.Text = txt.Length == 0 ? "" : new string('•', Math.Min(txt.Length, 80));
            if (TestStatus != null && !_loading) TestStatus.Text = "";
            UpdateKeyChip();
        }

        private void OnToggleKey(object sender, RoutedEventArgs e)
        {
            _masked = !_masked;
            ApplyApiMask();
            if (!_masked) { ApiBox.Focus(); ApiBox.CaretIndex = ApiBox.Text.Length; }
        }

        private void ApplyApiMask()
        {
            if (ApiMask == null || ApiBox == null || EyeBtn == null) return;
            ApiMask.Visibility = _masked ? Visibility.Visible : Visibility.Collapsed;
            ApiBox.Foreground = _masked ? Brushes.Transparent : (Brush)Resources["OnSurface"];
            ApiBox.CaretBrush = _masked ? Brushes.Transparent : (Brush)Resources["Primary"];
            EyeBtn.Content = _masked ? "\uE890" : "\uED1A";
            EyeBtn.ToolTip = _masked ? "Show API key" : "Hide API key";
        }

        private void UpdateKeyChip()
        {
            if (KeyChip == null || KeyChipText == null || KeyChipDot == null || ApiBox == null) return;
            bool has = !string.IsNullOrWhiteSpace(ApiBox.Text);
            KeyChipText.Text = has ? "Key saved" : "No API key";
            KeyChip.Background = (Brush)Resources[has ? "PrimaryTint" : "WarnChipBg"];
            KeyChipDot.Fill = (Brush)Resources[has ? "OkFg" : "WarnFg"];
            KeyChipText.Foreground = (Brush)Resources[has ? "Primary" : "WarnFg"];
        }

        private async void OnTestKey(object sender, RoutedEventArgs e)
        {
            string p = _loadedProvider ?? "gemini";
            string key = ApiBox.Text ?? "";
            TestKeyBtn.IsEnabled = false;
            TestStatus.Foreground = (Brush)Resources["TextMuted"];
            TestStatus.Text = "Testing connection...";
            try
            {
                var (ok, msg) = await SpeechToTextService.TestConnectionAsync(p, key);
                TestStatus.Foreground = (Brush)Resources[ok ? "OkFg" : "ErrorFg"];
                TestStatus.Text = msg;
                if (ok)
                {
                    KeyChipText.Text = "Connected";
                    KeyChip.Background = (Brush)Resources["PrimaryTint"];
                    KeyChipDot.Fill = (Brush)Resources["OkFg"];
                    KeyChipText.Foreground = (Brush)Resources["Primary"];
                }
            }
            catch (Exception ex)
            {
                TestStatus.Foreground = (Brush)Resources["ErrorFg"];
                TestStatus.Text = ex.Message;
            }
            finally
            {
                TestKeyBtn.IsEnabled = true;
            }
        }

        // ---------- providers ----------
        private void OnProviderChecked(object sender, RoutedEventArgs e)
        {
            if (_loading) return;
            string p = ((FrameworkElement)sender).Tag as string ?? "gemini";
            if (p == _loadedProvider) return;
            SaveCurrentModelDraft();
            SaveKeyFor(_loadedProvider, ApiBox.Text);
            _loadedProvider = p;
            ApiBox.Text = KeyFor(p);
            if (TestStatus != null) TestStatus.Text = "";
            UpdateProviderHelp();
            UpdateKeyChip();
        }

        private void SaveCurrentModelDraft()
        {
            if (_syncingModel || ModelBox == null) return;
            string t = ModelBox.Text?.Trim();
            if (_loadedProvider == "gemini" && !string.IsNullOrWhiteSpace(t))
                _geminiModelDraft = t;
            else if (_loadedProvider == "openai" && !string.IsNullOrWhiteSpace(t))
                _openAiModelDraft = t;
        }

        private string KeyFor(string provider)
        {
            if (provider == "gemini") return _s.GeminiApiKey;
            if (provider == "deepgram") return _s.DeepgramApiKey;
            if (provider == "openai") return _s.OpenAiApiKey;
            return _s.GroqApiKey;
        }

        private void SaveKeyFor(string provider, string value)
        {
            string v = value?.Trim() ?? "";
            if (provider == "gemini") _s.GeminiApiKey = v;
            else if (provider == "deepgram") _s.DeepgramApiKey = v;
            else if (provider == "openai") _s.OpenAiApiKey = v;
            else _s.GroqApiKey = v;
        }

        private string SelectedLanguage()
        {
            if (LangAr.IsChecked == true) return "ar";
            if (LangEn.IsChecked == true) return "en";
            return "ar-en";
        }

        private void UpdateProviderHelp()
        {
            if (ProviderHelp == null || GetKeyButton == null || ModelPanel == null) return;
            string p = _loadedProvider ?? "gemini";
            bool hasModel = p == "gemini" || p == "openai";
            ModelPanel.Visibility = hasModel ? Visibility.Visible : Visibility.Collapsed;
            Grid.SetColumn(ApiKeyPanel, hasModel ? 2 : 0);
            Grid.SetColumnSpan(ApiKeyPanel, hasModel ? 1 : 3);

            if (hasModel)
            {
                _syncingModel = true;
                ModelBox.Items.Clear();
                string[] list = p == "openai" ? OpenAiModels : GeminiModels;
                foreach (var m in list) ModelBox.Items.Add(new ComboBoxItem { Content = m });
                ModelBox.Text = p == "openai"
                    ? (string.IsNullOrWhiteSpace(_openAiModelDraft) ? AppSettings.DefaultOpenAiModel : _openAiModelDraft)
                    : (string.IsNullOrWhiteSpace(_geminiModelDraft) ? AppSettings.DefaultGeminiModel : _geminiModelDraft);
                _syncingModel = false;

                ModelHint.Text = p == "openai"
                    ? "gpt-transcribe is the default ($0.0045/min). Pick another model or type any model your key supports."
                    : "gemini-transcribe-1 is the default. Pick another model or type any model your key supports.";
            }

            if (p == "gemini")
            {
                ProviderHelp.Text = "Google Gemini | Strict Arabic, English, or mixed. Free key from Google AI Studio.";
                GetKeyButton.Tag = "https://aistudio.google.com/apikey";
            }
            else if (p == "deepgram")
            {
                ProviderHelp.Text = "Deepgram Nova-3 | Egyptian Arabic (ar-EG), English, or mixed.";
                GetKeyButton.Tag = "https://console.deepgram.com/";
            }
            else if (p == "openai")
            {
                ProviderHelp.Text = "OpenAI | gpt-transcribe with strict language lock for Arabic and English.";
                GetKeyButton.Tag = "https://platform.openai.com/api-keys";
            }
            else
            {
                ProviderHelp.Text = "Groq Whisper Large v3 Turbo | Ultra-fast strict-language transcription.";
                GetKeyButton.Tag = "https://console.groq.com/keys";
            }
        }

        // ---------- history ----------
        private void UpdateHistoryEmptyState()
        {
            if (HistoryEmpty == null) return;
            HistoryEmpty.Visibility = _historyView.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            ClearHistoryBtn.IsEnabled = _historyView.Count > 0;
        }

        private async void OnCopyHistory(object sender, RoutedEventArgs e)
        {
            var entry = ((FrameworkElement)sender).Tag as TranscriptEntry;
            if (entry == null || string.IsNullOrEmpty(entry.Text)) return;
            try
            {
                if (!await Paster.CopyTextAsync(entry.Text))
                    Log.Write("copy history failed: clipboard busy");
            }
            catch (Exception ex) { Log.Write("copy history failed: " + ex.Message); }
        }

        private void OnClearHistory(object sender, RoutedEventArgs e)
        {
            _history.Clear();
            _historyView.Clear();
            HistoryStore.Clear();
            UpdateHistoryEmptyState();
        }

        // ---------- updates ----------
        private async void OnCheckUpdates(object sender, RoutedEventArgs e)
        {
            CheckUpdateBtn.IsEnabled = false;
            OpenReleaseBtn.Visibility = Visibility.Collapsed;
            UpdateStatus.Foreground = (Brush)Resources["TextMuted"];
            UpdateStatus.Text = "Checking GitHub releases...";
            try
            {
                Version v = typeof(SettingsWindow).Assembly.GetName().Version;
                string cur = v != null ? $"{v.Major}.{v.Minor}.{Math.Max(0, v.Build)}" : "2.3.0";
                var (hasUpdate, latest, url, msg) = await UpdateChecker.CheckLatestAsync(cur);
                _updateUrl = url;
                UpdateStatus.Foreground = (Brush)Resources[hasUpdate ? "Primary" : "OkFg"];
                UpdateStatus.Text = msg;
                if (hasUpdate) OpenReleaseBtn.Visibility = Visibility.Visible;
            }
            catch (Exception ex)
            {
                UpdateStatus.Foreground = (Brush)Resources["ErrorFg"];
                UpdateStatus.Text = "Check failed: " + ex.Message;
            }
            finally
            {
                CheckUpdateBtn.IsEnabled = true;
            }
        }

        private void OnOpenRelease(object sender, RoutedEventArgs e)
        {
            try { Process.Start(new ProcessStartInfo(_updateUrl) { UseShellExecute = true }); }
            catch (Exception ex) { Log.Write("open release failed: " + ex.Message); }
        }

        // ---------- actions ----------
        private void UpdateEmptyState()
        {
            if (EmptyState == null) return;
            EmptyState.Visibility = _items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        }

        private void OnAdd(object sender, RoutedEventArgs e)
        {
            var a = new ActionItem { Name = "New action", Type = ActionType.Open };
            _items.Insert(0, a);
            _s.Actions.Insert(0, a);
            _hk.RegisterAll(_s.Actions);
            ShowPage("actions");
        }

        private void OnDelete(object sender, RoutedEventArgs e)
        {
            var a = (ActionItem)((FrameworkElement)sender).Tag;
            _items.Remove(a);
            _s.Actions.Remove(a);
            _hk.RegisterAll(_s.Actions);
        }

        private void OnOpenSettingsFolder(object sender, RoutedEventArgs e)
        {
            try { Process.Start(new ProcessStartInfo(AppSettings.Dir) { UseShellExecute = true }); }
            catch (Exception ex) { Log.Write("open settings folder failed: " + ex.Message); }
        }

        private void OnOpenLog(object sender, RoutedEventArgs e)
        {
            try
            {
                string log = System.IO.Path.Combine(AppSettings.Dir, "dictate.log");
                if (!System.IO.File.Exists(log)) System.IO.File.WriteAllText(log, "");
                Process.Start(new ProcessStartInfo(log) { UseShellExecute = true });
            }
            catch (Exception ex) { Log.Write("open log failed: " + ex.Message); }
        }

        private void OnBrowse(object sender, RoutedEventArgs e)
        {
            var a = (ActionItem)((FrameworkElement)sender).Tag;
            var d = new Microsoft.Win32.OpenFileDialog { Title = "Choose a file or application" };
            if (d.ShowDialog() == true) a.Target = d.FileName;
        }

        private void OnCapture(object sender, RoutedEventArgs e)
        {
            if (_capturing != null) EndCapture();
            _hk.UnregisterAll();
            _capturing = (ActionItem)((FrameworkElement)sender).Tag;
            _capturing.IsCapturing = true;
            Focus();
        }

        private void EndCapture()
        {
            if (_capturing != null) _capturing.IsCapturing = false;
            _capturing = null;
            _hk.RegisterAll(_s.Actions);
        }

        protected override void OnPreviewKeyDown(KeyEventArgs e)
        {
            if (_capturing == null) { base.OnPreviewKeyDown(e); return; }
            e.Handled = true;

            Key key = e.Key == Key.System ? e.SystemKey : e.Key;
            if (key == Key.ImeProcessed) key = e.ImeProcessedKey;
            if (key == Key.LeftCtrl || key == Key.RightCtrl || key == Key.LeftAlt || key == Key.RightAlt ||
                key == Key.LeftShift || key == Key.RightShift || key == Key.LWin || key == Key.RWin ||
                key == Key.None) return;
            if (key == Key.Escape) { EndCapture(); return; }

            int mods = 0;
            var m = Keyboard.Modifiers;
            if ((m & ModifierKeys.Alt) != 0) mods |= 1;
            if ((m & ModifierKeys.Control) != 0) mods |= 2;
            if ((m & ModifierKeys.Shift) != 0) mods |= 4;
            if ((m & ModifierKeys.Windows) != 0) mods |= 8;

            _capturing.Vk = KeyInterop.VirtualKeyFromKey(key);
            _capturing.Mods = mods;
            EndCapture();
        }

        private void OnGetKey(object sender, RoutedEventArgs e)
        {
            string url = ((FrameworkElement)sender).Tag as string;
            if (string.IsNullOrWhiteSpace(url)) return;
            try { Process.Start(new ProcessStartInfo(url) { UseShellExecute = true }); }
            catch (Exception ex) { Log.Write("open API key page failed: " + ex.Message); }
        }

        private void OnDone(object sender, RoutedEventArgs e) => Close();

        private void OnCancel(object sender, RoutedEventArgs e)
        {
            if (_snap == null) { _skipSave = true; Close(); return; }
            if (_capturing != null) EndCapture();

            _s.Provider = _snap.Provider;
            _s.GeminiApiKey = _snap.GeminiApiKey;
            _s.GroqApiKey = _snap.GroqApiKey;
            _s.DeepgramApiKey = _snap.DeepgramApiKey;
            _s.OpenAiApiKey = _snap.OpenAiApiKey;
            _s.GeminiModel = _snap.GeminiModel;
            _s.OpenAiModel = _snap.OpenAiModel;
            _s.Language = _snap.Language;
            _s.Theme = _snap.Theme;
            _s.StartWithWindows = _snap.StartWithWindows;
            _s.LogTranscripts = _snap.LogTranscripts;
            _s.AutoFallback = _snap.AutoFallback;
            _s.SilenceMs = _snap.SilenceMs;
            _s.MicDevice = _snap.MicDevice;

            _s.Actions.Clear();
            foreach (var a in _snap.Actions) _s.Actions.Add(CloneAction(a));
            _items.Clear();
            foreach (var a in _s.Actions) _items.Add(a);

            if (Startup.IsEnabled() != _s.StartWithWindows) Startup.Set(_s.StartWithWindows);
            _hk.RegisterAll(_s.Actions);

            _skipSave = true;
            Close();
        }

        protected override void OnClosing(System.ComponentModel.CancelEventArgs e)
        {
            if (_capturing != null) EndCapture();
            if (!_skipSave)
            {
                SaveCurrentModelDraft();
                _s.Provider = _loadedProvider ?? "gemini";
                SaveKeyFor(_s.Provider, ApiBox.Text);
                _s.GeminiModel = string.IsNullOrWhiteSpace(_geminiModelDraft) ? AppSettings.DefaultGeminiModel : _geminiModelDraft;
                _s.OpenAiModel = string.IsNullOrWhiteSpace(_openAiModelDraft) ? AppSettings.DefaultOpenAiModel : _openAiModelDraft;
                _s.AutoFallback = AutoFallbackChk.IsChecked == true;
                _s.Language = SelectedLanguage();
                _s.StartWithWindows = StartupChk.IsChecked == true;
                Startup.Set(_s.StartWithWindows);

                int silence;
                if (!int.TryParse(SilenceBox.SelectedValue as string, out silence)) silence = 1200;
                _s.SilenceMs = silence;

                int mic;
                if (_micsLoaded)
                {
                    if (!int.TryParse(MicBox.SelectedValue as string, out mic)) mic = -1;
                    _s.MicDevice = mic;
                }

                _s.LogTranscripts = LogChk.IsChecked == true;
                _s.Theme = _dark ? "dark" : "light";
                _s.Save();
            }
            base.OnClosing(e);
        }
    }
}
