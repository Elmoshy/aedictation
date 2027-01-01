using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Threading;
using Drawing = System.Drawing;
using Forms = System.Windows.Forms;

namespace AEDictation
{
    public partial class App : Application
    {
        private AppSettings _s;
        private AudioService _audio;
        private HotkeyService _hk;
        private IndicatorWindow _ind;
        private Forms.NotifyIcon _tray;
        private Drawing.Icon _icon;
        private Mutex _mutex;
        private SettingsWindow _settingsWin;
        private readonly List<TranscriptEntry> _history = new List<TranscriptEntry>();
        private CancellationTokenSource _cts;
        private bool _busy;
        private bool _stopping;
        private Stopwatch _recSw;
        private IntPtr _retryFocus;
        private DispatcherTimer _focusTimer;

        protected override void OnStartup(StartupEventArgs e)
        {
            bool created;
            _mutex = new Mutex(true, "AEDictation_SingleInstance", out created);
            if (!created) { Shutdown(); return; }

            base.OnStartup(e);
            ShutdownMode = ShutdownMode.OnExplicitShutdown;
            DispatcherUnhandledException += (s, ex) => { Log.Write("unhandled: " + ex.Exception); ex.Handled = true; };

            _s = AppSettings.Load();
            _history.AddRange(HistoryStore.Load());
            _audio = new AudioService();
            _ind = new IndicatorWindow();
            _ind.SetTheme(_s.Theme != "light");
            _audio.Level += v => _ind.SetLevel(v);
            _audio.SilenceTimeout += OnSilenceTimeout;

            _hk = new HotkeyService();
            _hk.Triggered += OnTriggered;
            _hk.EscapePressed += OnEscapeCancel;
            _hk.RegisterAll(_s.Actions);

            BuildTray();
            WinFocus.Track();
            _focusTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(400) };
            _focusTimer.Tick += (s, ev) => WinFocus.Track();
            _focusTimer.Start();
            Version appVer = typeof(App).Assembly.GetName().Version;
            Log.Write("started v" + (appVer != null
                ? appVer.Major + "." + appVer.Minor + "." + Math.Max(0, appVer.Build)
                : "?"));

            if (_s.KeyDecryptWarning)
                _ind.ShowError("Some saved API keys could not be decrypted. Re-enter them in Settings.");

            foreach (string arg in e.Args)
            {
                if (arg.Equals("--settings", StringComparison.OrdinalIgnoreCase) ||
                    arg.Equals("/settings", StringComparison.OrdinalIgnoreCase))
                {
                    OpenSettings();
                    break;
                }
            }
        }

        // ---------- actions ----------
        private void OnTriggered(ActionItem a)
        {
            try
            {
                switch (a.Type)
                {
                    case ActionType.Record: ToggleRecord(); break;
                    case ActionType.Calculator:
                        Process.Start(new ProcessStartInfo("calc.exe") { UseShellExecute = true });
                        break;
                    case ActionType.Open:
                        if (!string.IsNullOrWhiteSpace(a.Target))
                            Process.Start(new ProcessStartInfo(a.Target) { UseShellExecute = true });
                        break;
                    case ActionType.Media: Keys.Media(a.Target); break;
                }
            }
            catch (Exception ex)
            {
                Log.Write("action failed: " + ex.Message);
                _ind.ShowError("Failed: " + ex.Message);
            }
        }

        private void OnEscapeCancel()
        {
            if (_audio.IsRecording && !_stopping)
            {
                _stopping = true;
                try
                {
                    _audio.Stop();
                    if (_recSw != null) _recSw.Stop();
                }
                catch { }
                finally
                {
                    _stopping = false;
                    _hk.UnregisterEscapeCancel();
                }
                _ind.ShowError("Cancelled");
                Log.Write("recording cancelled by Escape");
                return;
            }
            if (_busy && _cts != null && !_cts.IsCancellationRequested)
            {
                _cts.Cancel();
                Log.Write("transcription cancel requested by Escape");
            }
        }

        private void ToggleRecord()
        {
            if (_busy) return;
            if (_audio.IsRecording) StopAndTranscribe();
            else StartRecording();
        }

        private void OnSilenceTimeout()
        {
            if (Dispatcher.CheckAccess()) OnSilenceAutoStop();
            else Dispatcher.BeginInvoke(new Action(OnSilenceAutoStop));
        }

        private void OnSilenceAutoStop()
        {
            if (_busy || _stopping) return;
            if (_audio.IsRecording)
            {
                Log.Write("auto-stop: silence after speech");
                StopAndTranscribe();
            }
        }

        private void StartRecording()
        {
            if (string.IsNullOrWhiteSpace(_s.ActiveApiKey))
            {
                _ind.ShowError("Set your provider API key in Settings");
                OpenSettings();
                return;
            }
            try
            {
                _audio.DeviceId = _s.MicDevice;
                _audio.SilenceMs = _s.SilenceMs;
                _audio.Start();
                _recSw = Stopwatch.StartNew();
                _hk.RegisterEscapeCancel();
                _ind.ShowRecording();
            }
            catch (Exception ex)
            {
                _hk.UnregisterEscapeCancel();
                Log.Write("mic failed: " + ex.Message);
                _ind.ShowError("Could not open microphone");
            }
        }

        private async void StopAndTranscribe()
        {
            if (_busy || _stopping) return;
            _stopping = true;
            try
            {
                byte[] pcm = _audio.Stop();
                long recordedMs = _recSw != null ? _recSw.ElapsedMilliseconds : -1;
                if (_recSw != null) _recSw.Stop();
                if (pcm.Length < AudioService.SampleRate)   // under 0.5 second
                {
                    _hk.UnregisterEscapeCancel();
                    _ind.HideNow();
                    return;
                }

                // Keep the WAV on disk before the network call so a failed or
                // cancelled transcription can be retried from the tray menu.
                LastRecording.Save(pcm);

                await TranscribeAndPasteAsync(pcm, recordedMs, "", IntPtr.Zero);
            }
            finally
            {
                _stopping = false;
            }
        }

        // Re-transcribes the last saved recording without recording again and
        // pastes the result into the window that was focused before the tray menu.
        private async void RetryLastRecording()
        {
            if (_busy || _stopping || _audio.IsRecording) return;
            byte[] pcm;
            if (!LastRecording.TryLoad(out pcm) || pcm.Length < AudioService.SampleRate)
            {
                Log.Write("retry: no usable saved recording");
                _ind.ShowError("No saved recording to retry");
                return;
            }
            Log.Write("retry: last recording (" + (pcm.Length / 2 / AudioService.SampleRate)
                + "s, " + (pcm.Length / 1024) + " KB)");
            await TranscribeAndPasteAsync(pcm, -1, "retry: ", _retryFocus);
        }

        private async Task TranscribeAndPasteAsync(byte[] pcm, long recordedMs, string logPrefix, IntPtr focusTarget)
        {
            if (_busy) return;
            _busy = true;
            _cts = new CancellationTokenSource();
            var token = _cts.Token;
            try
            {
                _ind.ShowProcessing();
                var swAll = Stopwatch.StartNew();
                TranscriptionResult result = await Task.Run(
                    () => SpeechToTextService.TranscribeWithFallbackAsync(_s, pcm, token), token);
                long transcribeMs = swAll.ElapsedMilliseconds;
                string text = result?.Text ?? "";
                if (string.IsNullOrWhiteSpace(text))
                {
                    _ind.ShowError("No text detected. Try again.");
                }
                else
                {
                    // Transcription worked: the saved recording is no longer needed for retry.
                    LastRecording.Delete();

                    if (focusTarget != IntPtr.Zero)
                    {
                        WinFocus.Restore(focusTarget);
                        await Task.Delay(120);
                    }

                    var swPaste = Stopwatch.StartNew();
                    Paster.PasteResult pasted = await Paster.PasteAsync(text);
                    swPaste.Stop();

                    _history.Insert(0, new TranscriptEntry
                    {
                        Time = DateTime.Now,
                        Provider = AppSettings.DisplayName(result.ProviderUsed),
                        Language = _s.Language,
                        Text = text
                    });
                    if (_history.Count > 10) _history.RemoveAt(_history.Count - 1);
                    HistoryStore.Save(_history);

                    if (!pasted.Pasted)
                    {
                        string why = string.IsNullOrEmpty(pasted.Error) ? "unknown" : pasted.Error;
                        Log.Write(logPrefix + "paste failed: " + why + " (transcript saved to history for Copy Last)");
                        _ind.ShowError("Paste failed - use Copy Last");
                    }
                    else
                    {
                        string display = string.IsNullOrEmpty(result.Notice) ? text : result.Notice + " — " + text;
                        _ind.ShowDone(display);
                    }

                    if (_s.LogTranscripts) Log.Write(logPrefix + "text: " + text);
                    else Log.Write(logPrefix + "text: " + text.Length + " chars (transcript not logged)");
                    Log.Write(logPrefix + "timing total: recorded=" + recordedMs + "ms"
                        + " audioSec=" + (pcm.Length / 2 / AudioService.SampleRate)
                        + " audioKB=" + (pcm.Length / 1024)
                        + " engine=" + AppSettings.DisplayName(result.ProviderUsed) + " lang=" + _s.Language
                        + " transcribe=" + transcribeMs + "ms"
                        + " paste=" + swPaste.ElapsedMilliseconds + "ms"
                        + (pasted.Pasted ? "" : " clipboard=FAILED"));
                }
            }
            catch (OperationCanceledException)
            {
                _ind.ShowError("Cancelled");
            }
            catch (Exception ex)
            {
                Log.Write(logPrefix + "transcribe failed: " + ex.Message);
                _ind.ShowError(ex.Message);
            }
            finally
            {
                _hk.UnregisterEscapeCancel();
                if (_cts != null) { _cts.Dispose(); _cts = null; }
                _busy = false;
            }
        }

        // ---------- tray ----------
        private void BuildTray()
        {
            _icon = LoadAppIcon(32) ?? MakeIcon(32);
            _tray = new Forms.NotifyIcon
            {
                Icon = _icon,
                Text = "ÆDICTATION",
                Visible = true
            };
            _tray.MouseUp += (s, e) =>
            {
                if (e.Button == Forms.MouseButtons.Right)
                {
                    Action copyLast = _history.Count > 0 ? (Action)CopyLastTranscript : null;
                    Action retryLast = LastRecording.Exists() && !_busy && !_stopping && !_audio.IsRecording
                        ? (Action)RetryLastRecording : null;
                    _retryFocus = WinFocus.LastExternal;
                    if (_retryFocus == IntPtr.Zero) _retryFocus = WinFocus.GetExternalForeground();
                    TrayMenu.ShowAtCursor(_s.Theme != "light", copyLast, retryLast, OpenSettings, OpenLog, ExitApp);
                }
            };
            _tray.DoubleClick += (s, e) => OpenSettings();
        }

        private async void CopyLastTranscript()
        {
            if (_history.Count == 0) return;
            string text = _history[0].Text;
            var sw = Stopwatch.StartNew();
            try
            {
                bool ok = await Paster.CopyTextAsync(text);
                sw.Stop();
                if (ok)
                {
                    Log.Write("copy last: ok (" + sw.ElapsedMilliseconds + "ms)");
                    _ind.ShowDone("Copied last transcript");
                }
                else
                {
                    Log.Write("copy last failed: clipboard busy after " + sw.ElapsedMilliseconds + "ms");
                    _ind.ShowError("Could not copy transcript");
                }
            }
            catch (Exception ex)
            {
                Log.Write("copy last failed: " + ex.Message);
                _ind.ShowError("Could not copy transcript");
            }
        }

        private void OpenLog()
        {
            try
            {
                string log = System.IO.Path.Combine(AppSettings.Dir, "dictate.log");
                if (!System.IO.File.Exists(log)) System.IO.File.WriteAllText(log, "");
                Process.Start(new ProcessStartInfo(log) { UseShellExecute = true });
            }
            catch (Exception ex) { Log.Write("open log failed: " + ex.Message); }
        }

        private void OpenSettings()
        {
            if (_settingsWin != null) { _settingsWin.Activate(); return; }
            _settingsWin = new SettingsWindow(_s, _hk, _history);
            _settingsWin.Closed += (s, e) =>
            {
                _settingsWin = null;
                _hk.RegisterAll(_s.Actions);
                _ind.SetTheme(_s.Theme != "light");
            };
            _settingsWin.Show();
            _settingsWin.Activate();
        }

        private void ExitApp()
        {
            if (_focusTimer != null) _focusTimer.Stop();
            if (_cts != null) { try { _cts.Cancel(); _cts.Dispose(); } catch { } }
            if (_tray != null) { _tray.Visible = false; _tray.Dispose(); }
            if (_hk != null) _hk.Dispose();
            if (_audio != null) _audio.Dispose();
            if (_icon != null) _icon.Dispose();
            if (_mutex != null)
            {
                try { _mutex.ReleaseMutex(); } catch { }
                _mutex.Dispose();
            }
            Shutdown();
        }

        private static Drawing.Icon LoadAppIcon(int size)
        {
            try
            {
                var res = Application.GetResourceStream(
                    new Uri("pack://application:,,,/Assets/app.ico"));
                if (res == null) return null;
                using (res.Stream)
                    return new Drawing.Icon(res.Stream, new Drawing.Size(size, size));
            }
            catch (Exception ex)
            {
                Log.Write("app icon load failed: " + ex.Message);
                return null;
            }
        }

        private static Drawing.Icon MakeIcon(int size)
        {
            using (var bmp = new Drawing.Bitmap(size, size))
            using (var g = Drawing.Graphics.FromImage(bmp))
            {
                g.SmoothingMode = Drawing.Drawing2D.SmoothingMode.AntiAlias;
                g.Clear(Drawing.Color.Transparent);
                using (var bg = new Drawing.SolidBrush(Drawing.Color.FromArgb(0x1F, 0x24, 0x30)))
                    g.FillEllipse(bg, 1, 1, size - 2, size - 2);

                int bars = 5, bw = Math.Max(2, size / 12);
                int total = bars * bw + (bars - 1) * 2;
                int x0 = (size - total) / 2;
                float[] hs = { 0.35f, 0.7f, 1.0f, 0.6f, 0.3f };
                using (var br = new Drawing.SolidBrush(Drawing.Color.FromArgb(0x2E, 0xCC, 0x71)))
                {
                    for (int i = 0; i < bars; i++)
                    {
                        int h = (int)(hs[i] * (size * 0.55f));
                        g.FillRectangle(br, x0 + i * (bw + 2), (size - h) / 2, bw, h);
                    }
                }
                IntPtr hIcon = bmp.GetHicon();
                try
                {
                    using (var tmp = Drawing.Icon.FromHandle(hIcon)) return (Drawing.Icon)tmp.Clone();
                }
                finally { DestroyIcon(hIcon); }
            }
        }

        [System.Runtime.InteropServices.DllImport("user32.dll")]
        private static extern bool DestroyIcon(IntPtr h);
    }
}