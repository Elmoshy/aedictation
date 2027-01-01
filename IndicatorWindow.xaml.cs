using System;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;

namespace AEDictation
{
    public partial class IndicatorWindow : Window
    {
        private const int BARS = 18;
        private const double WAVE_W = 62.0;
        private const double WAVE_H = 16.0;
        private const double SHOW_FROM = 14.0;
        private const double HIDE_TO = 8.0;
        private readonly Rectangle[] _bars = new Rectangle[BARS];
        private readonly float[] _hist = new float[BARS];
        private readonly double[] _disp = new double[BARS];
        private readonly DispatcherTimer _t;
        private static readonly SolidColorBrush DarkAccent = Make(0x87, 0xD2, 0xE1);
        private static readonly SolidColorBrush LightAccent = Make(0x00, 0x51, 0x5C);
        private static readonly SolidColorBrush Red = Make(0xFF, 0x5A, 0x5C);
        private bool _dark = true;
        private float _peak;
        private DateTime _start;
        private int _gen, _tick;
        private UIElement _activePanel;

        private static SolidColorBrush Make(byte r, byte g, byte b)
        {
            var br = new SolidColorBrush(Color.FromRgb(r, g, b));
            br.Freeze();
            return br;
        }

        public IndicatorWindow()
        {
            InitializeComponent();
            SetTheme(true);
            _activePanel = RecPanel;
            double barW = 2.0;
            double gap = (WAVE_W - BARS * barW) / (BARS - 1);
            for (int i = 0; i < BARS; i++)
            {
                var r = new Rectangle
                {
                    Width = barW,
                    Height = 2,
                    RadiusX = 1,
                    RadiusY = 1,
                    Fill = new SolidColorBrush(Color.FromRgb(0x87, 0xD2, 0xE1))
                };
                Canvas.SetLeft(r, i * (barW + gap));
                Canvas.SetTop(r, (WAVE_H - 2) / 2);
                Wave.Children.Add(r);
                _bars[i] = r;
            }
            _t = new DispatcherTimer(DispatcherPriority.Background) { Interval = TimeSpan.FromMilliseconds(50) };
            _t.Tick += OnTick;
        }

        // Infinite animations keep the WPF media timer awake even while the pill is
        // hidden, so start them only while recording and clear every clock on hide.
        private void StartDotPulse()
        {
            var dotPulse = new DoubleAnimation(1.0, 0.25, TimeSpan.FromMilliseconds(700))
            {
                AutoReverse = true,
                RepeatBehavior = RepeatBehavior.Forever,
                EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut }
            };
            Dot.BeginAnimation(OpacityProperty, dotPulse);
            DotGlow.BeginAnimation(OpacityProperty, new DoubleAnimation(0.30, 0.08, TimeSpan.FromMilliseconds(700))
            {
                AutoReverse = true,
                RepeatBehavior = RepeatBehavior.Forever,
                EasingFunction = new SineEase { EasingMode = EasingMode.EaseInOut }
            });
        }

        private void StopDotPulse()
        {
            Dot.BeginAnimation(OpacityProperty, null);
            DotGlow.BeginAnimation(OpacityProperty, null);
        }

        // Clear every animation clock after the pill has faded out. A held animation
        // (FillBehavior.HoldEnd) or a forever animation otherwise keeps ticking at
        // 60 Hz for the whole idle lifetime of the tray app.
        private void StopAllAnimations()
        {
            StopDotPulse();
            Spin.BeginAnimation(RotateTransform.AngleProperty, null);
            Shift.BeginAnimation(TranslateTransform.XProperty, null);
            Shift.BeginAnimation(TranslateTransform.YProperty, null);
            PillScale.BeginAnimation(ScaleTransform.ScaleXProperty, null);
            PillScale.BeginAnimation(ScaleTransform.ScaleYProperty, null);
            Pill.BeginAnimation(WidthProperty, null);
            BeginAnimation(OpacityProperty, null);
            Shift.X = 0;
            Shift.Y = 0;
            PillScale.ScaleX = 1;
            PillScale.ScaleY = 1;
        }

        protected override void OnSourceInitialized(EventArgs e)
        {
            base.OnSourceInitialized(e);
            var h = new WindowInteropHelper(this).Handle;
            int ex = GetWindowLong(h, -20);
            // NOACTIVATE | TOOLWINDOW | TRANSPARENT (click-through) so focus never leaves the user's app
            SetWindowLong(h, -20, ex | 0x08000000 | 0x80 | 0x20);
        }

        public void SetTheme(bool dark)
        {
            _dark = dark;
            var r = Resources;
            if (dark)
            {
                r["PillBg"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#F0181C1D"));
                r["PillBorder"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#00FFFFFF"));
                r["PillFg"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#FFE0E3E4"));
                r["PillAccent"] = DarkAccent;
                r["PillAccentTint"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#2687D2E1"));
                r["PillTrack"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#3387D2E1"));
            }
            else
            {
                r["PillBg"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#F5F7FAFA"));
                r["PillBorder"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#66BEC8CB"));
                r["PillFg"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#FF181C1D"));
                r["PillAccent"] = LightAccent;
                r["PillAccentTint"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#1F00515C"));
                r["PillTrack"] = new SolidColorBrush((Color)ColorConverter.ConvertFromString("#3300515C"));
            }
            foreach (var b in _bars)
                if (b != null) b.Fill = dark ? DarkAccent : LightAccent;
        }

        public void SetLevel(float v) { if (v > _peak) _peak = v; }

        // ---------- states ----------
        public void ShowRecording()
        {
            _gen++;
            _tick = 0;
            Array.Clear(_hist, 0, BARS);
            Array.Clear(_disp, 0, BARS);
            _start = DateTime.Now;
            Timer.Text = "0:00";
            Panel(RecPanel);
            Spin.BeginAnimation(RotateTransform.AngleProperty, null);
            StartDotPulse();
            Appear(124);
            _t.Start();
        }

        public void ShowProcessing()
        {
            _gen++;
            _t.Stop();
            StopDotPulse();
            Panel(BusyPanel);
            Appear(110);
            Spin.BeginAnimation(RotateTransform.AngleProperty,
                new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(900))
                {
                    RepeatBehavior = RepeatBehavior.Forever,
                    EasingFunction = null
                });
        }

        public void ShowDone(string text)
        {
            Result("\uE73E", _dark ? DarkAccent : LightAccent, _dark ? "#2687D2E1" : "#1F00515C", text, 1400);
        }

        public void ShowError(string msg)
        {
            Result("\uE783", Red, "#30FF5A5C", msg, 2400);

            var k = new DoubleAnimationUsingKeyFrames { Duration = TimeSpan.FromMilliseconds(420) };
            k.KeyFrames.Add(new EasingDoubleKeyFrame(0, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(0))));
            k.KeyFrames.Add(new EasingDoubleKeyFrame(-5, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(60))) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
            k.KeyFrames.Add(new EasingDoubleKeyFrame(5, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(130))) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseInOut } });
            k.KeyFrames.Add(new EasingDoubleKeyFrame(-3, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(210))) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseInOut } });
            k.KeyFrames.Add(new EasingDoubleKeyFrame(3, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(290))) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseInOut } });
            k.KeyFrames.Add(new EasingDoubleKeyFrame(0, KeyTime.FromTimeSpan(TimeSpan.FromMilliseconds(420))) { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
            Shift.BeginAnimation(TranslateTransform.XProperty, k);
        }

        public void HideNow()
        {
            HideAnimated(++_gen);
        }

        private void Result(string icon, Brush color, string badgeColor, string text, int hideAfter)
        {
            _gen++;
            _t.Stop();
            StopDotPulse();
            Spin.BeginAnimation(RotateTransform.AngleProperty, null);
            if (text == null) text = "";
            text = text.Replace("\r", " ").Replace("\n", " ");
            if (text.Length > 34) text = text.Substring(0, 34) + "...";
            ResultIcon.Text = icon;
            ResultIcon.Foreground = color;
            ResultBadge.Fill = new SolidColorBrush((Color)ColorConverter.ConvertFromString(badgeColor));
            ResultText.Text = text;
            Panel(ResultPanel);
            double target = Math.Max(86, Math.Min(196, 44 + text.Length * 5.2));
            Appear(target);
            // subtle confirmation pop
            PillScale.BeginAnimation(ScaleTransform.ScaleXProperty, new DoubleAnimation(0.985, 1.0, TimeSpan.FromMilliseconds(260))
            { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
            PillScale.BeginAnimation(ScaleTransform.ScaleYProperty, new DoubleAnimation(0.985, 1.0, TimeSpan.FromMilliseconds(260))
            { EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut } });
            HideLater(hideAfter);
        }

        // ---------- helpers ----------
        private void Panel(UIElement p)
        {
            if (ReferenceEquals(_activePanel, p))
            {
                p.Visibility = Visibility.Visible;
                p.BeginAnimation(OpacityProperty, null);
                p.Opacity = 1;
                return;
            }

            var old = _activePanel;
            _activePanel = p;

            if (old != null)
            {
                var fadeOut = new DoubleAnimation(old.Opacity, 0, TimeSpan.FromMilliseconds(120))
                {
                    EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
                };
                fadeOut.Completed += (_, __) =>
                {
                    if (!ReferenceEquals(_activePanel, old))
                        old.Visibility = Visibility.Collapsed;
                };
                old.BeginAnimation(OpacityProperty, fadeOut);
            }

            p.Visibility = Visibility.Visible;
            p.Opacity = 0;
            p.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(180))
            {
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            });
        }

        private void Appear(double width)
        {
            bool firstShow = !IsVisible;
            if (firstShow)
            {
                var wa = SystemParameters.WorkArea;
                Left = wa.Left + (wa.Width - Width) / 2;
                Top = wa.Bottom - Height;
                Opacity = 0;
                Pill.Width = 30;
                PillScale.ScaleX = 0.96;
                PillScale.ScaleY = 0.96;
                Show();
                Shift.BeginAnimation(TranslateTransform.YProperty, Anim(SHOW_FROM, 0, 340));
            }

            BeginAnimation(OpacityProperty, Anim(Opacity, 1, 170));

            var widthAnim = new DoubleAnimation { To = width, Duration = TimeSpan.FromMilliseconds(400) };
            widthAnim.EasingFunction = new ExponentialEase { EasingMode = EasingMode.EaseOut, Exponent = 4 };
            Pill.BeginAnimation(WidthProperty, widthAnim);

            PillScale.BeginAnimation(ScaleTransform.ScaleXProperty, Anim(PillScale.ScaleX, 1.0, 260));
            PillScale.BeginAnimation(ScaleTransform.ScaleYProperty, Anim(PillScale.ScaleY, 1.0, 260));
        }

        private static DoubleAnimation Anim(double from, double to, int ms)
        {
            return new DoubleAnimation(from, to, TimeSpan.FromMilliseconds(ms))
            {
                EasingFunction = new CubicEase { EasingMode = EasingMode.EaseOut }
            };
        }

        private async void HideLater(int ms)
        {
            int g = _gen;
            await Task.Delay(ms);
            if (g == _gen) HideAnimated(g);
        }

        private async void HideAnimated(int g)
        {
            _t.Stop();
            BeginAnimation(OpacityProperty, Anim(Opacity, 0, 160));
            Shift.BeginAnimation(TranslateTransform.YProperty, Anim(0, HIDE_TO, 200));
            PillScale.BeginAnimation(ScaleTransform.ScaleXProperty, Anim(PillScale.ScaleX, 0.98, 180));
            PillScale.BeginAnimation(ScaleTransform.ScaleYProperty, Anim(PillScale.ScaleY, 0.98, 180));
            await Task.Delay(200);
            if (g == _gen)
            {
                Hide();
                StopAllAnimations();
            }
        }

        private void OnTick(object sender, EventArgs e)
        {
            if (RecPanel.Visibility != Visibility.Visible) return;

            float v = _peak;
            _peak *= 0.5f;
            if ((_tick++ & 1) == 0)
            {
                Array.Copy(_hist, 1, _hist, 0, BARS - 1);
                _hist[BARS - 1] = v;
            }
            for (int i = 0; i < BARS; i++)
            {
                _disp[i] += (_hist[i] - _disp[i]) * 0.38;
                double level = Math.Min(1.0, _disp[i]);
                double h = 2 + level * 12;
                _bars[i].Height = h;
                Canvas.SetTop(_bars[i], (WAVE_H - h) / 2);
                _bars[i].Opacity = 0.45 + 0.55 * level;
            }
            var el = DateTime.Now - _start;
            Timer.Text = (int)el.TotalMinutes + ":" + el.Seconds.ToString("00");
        }

        [DllImport("user32.dll")] private static extern int GetWindowLong(IntPtr hWnd, int nIndex);
        [DllImport("user32.dll")] private static extern int SetWindowLong(IntPtr hWnd, int nIndex, int dwNewLong);
    }
}
