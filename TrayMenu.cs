using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace AEDictation
{
    /// <summary>
    /// Glacial Frost tray popup: a WPF context menu rendered as a smoked/frosted-glass card
    /// with rounded pills, the app icon, Fluent icons and the same palette as SettingsWindow.
    /// </summary>
    internal sealed class TrayMenu : ContextMenu
    {
        private static TrayMenu _open;

        [DllImport("user32.dll")]
        private static extern bool SetForegroundWindow(IntPtr hWnd);

        private TrayMenu(bool dark, Action onCopyLast, Action onRetryLast, Action onSettings, Action onLog, Action onExit)
        {
            HasDropShadow = false;
            UseLayoutRounding = true;
            SnapsToDevicePixels = true;
            FlowDirection = FlowDirection.LeftToRight;
            Placement = PlacementMode.MousePoint;
            HorizontalOffset = -8;
            VerticalOffset = -8;

            var dict = new ResourceDictionary { Source = new Uri("pack://application:,,,/TrayMenu.xaml", UriKind.Absolute) };
            Resources.MergedDictionaries.Add(dict);
            ApplyPalette(dict, dark);
            Style = (Style)dict["TrayMenuHost"];

            Items.Add(new MenuItem { Header = BuildHeader(dict), Style = (Style)dict["TrayHeaderItem"] });
            Items.Add(new Separator { Style = (Style)dict["TraySeparator"] });
            bool hasHistoryActions = onCopyLast != null || onRetryLast != null;
            if (onCopyLast != null)
                Items.Add(BuildItem(dict, "\uE8C8", "Copy Last Transcript", onCopyLast, null));
            if (onRetryLast != null)
                Items.Add(BuildItem(dict, "\uE72C", "Retry Last Recording", onRetryLast, null));
            if (hasHistoryActions)
                Items.Add(new Separator { Style = (Style)dict["TraySeparator"] });
            Items.Add(BuildItem(dict, "\uE713", "Open Settings", onSettings, null));
            Items.Add(BuildItem(dict, "\uE8A5", "Open Log File", onLog, null));
            Items.Add(new Separator { Style = (Style)dict["TraySeparator"] });
            Items.Add(BuildItem(dict, "\uE7E8", "Exit AEDictation", onExit, "danger"));

            Opened += (s, e) =>
            {
                try
                {
                    if (PresentationSource.FromVisual(this) is HwndSource src && src.Handle != IntPtr.Zero)
                        SetForegroundWindow(src.Handle);
                }
                catch { }
            };
            Closed += (s, e) => { if (ReferenceEquals(_open, this)) _open = null; };
        }

        /// <summary>Opens the tray popup at the mouse cursor, or closes it if already open.</summary>
        public static void ShowAtCursor(bool dark, Action onCopyLast, Action onRetryLast, Action onSettings, Action onLog, Action onExit)
        {
            if (_open != null && _open.IsOpen) { _open.IsOpen = false; return; }
            _open = new TrayMenu(dark, onCopyLast, onRetryLast, onSettings, onLog, onExit);
            _open.IsOpen = true;
        }

        private MenuItem BuildItem(ResourceDictionary dict, string glyph, string header, Action action, string tag)
        {
            var item = new MenuItem
            {
                Header = header,
                Icon = glyph,
                Style = (Style)dict["TrayMenuItem"],
                Tag = tag
            };
            item.Click += (s, e) =>
            {
                IsOpen = false;
                Dispatcher.BeginInvoke(new Action(action), DispatcherPriority.Background);
            };
            return item;
        }

        private static FrameworkElement BuildHeader(ResourceDictionary dict)
        {
            string version = "";
            try
            {
                Version v = typeof(TrayMenu).Assembly.GetName().Version;
                if (v != null) version = v.Major + "." + v.Minor + "." + Math.Max(0, v.Build);
            }
            catch { }

            var grid = new Grid();
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            var tile = new Border
            {
                Width = 32,
                Height = 32,
                CornerRadius = new CornerRadius(9),
                ClipToBounds = true,
                Background = Brushes.Transparent
            };
            try
            {
                var img = new Image
                {
                    Source = new BitmapImage(new Uri("pack://application:,,,/Assets/icon_256.png", UriKind.Absolute)),
                    Stretch = Stretch.UniformToFill
                };
                RenderOptions.SetBitmapScalingMode(img, BitmapScalingMode.HighQuality);
                tile.Child = img;
            }
            catch
            {
                tile.Background = (Brush)dict["MenuIconTileBg"];
                tile.Child = new TextBlock
                {
                    Text = "\uE720",
                    FontFamily = (FontFamily)dict["TrayIconFont"],
                    FontSize = 15,
                    Foreground = (Brush)dict["MenuIcon"],
                    HorizontalAlignment = HorizontalAlignment.Center,
                    VerticalAlignment = VerticalAlignment.Center
                };
            }
            grid.Children.Add(tile);

            var title = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(11, 0, 0, 0) };
            title.Children.Add(new TextBlock
            {
                Text = "ÆDICTATION",
                FontFamily = (FontFamily)dict["TrayHeadFont"],
                FontSize = 14.5,
                FontWeight = FontWeights.SemiBold,
                Foreground = (Brush)dict["MenuFg"]
            });
            title.Children.Add(new TextBlock
            {
                Text = "Voice & dictation",
                FontSize = 11.5,
                Foreground = (Brush)dict["MenuMuted"],
                Margin = new Thickness(0, 1, 0, 0)
            });
            Grid.SetColumn(title, 1);
            grid.Children.Add(title);

            if (!string.IsNullOrEmpty(version))
            {
                var ver = new TextBlock
                {
                    Text = "v" + version,
                    FontFamily = (FontFamily)dict["TrayMonoFont"],
                    FontSize = 10.5,
                    Foreground = (Brush)dict["MenuMuted"],
                    VerticalAlignment = VerticalAlignment.Center,
                    Margin = new Thickness(16, 0, 2, 0)
                };
                Grid.SetColumn(ver, 2);
                grid.Children.Add(ver);
            }

            return new Border { Margin = new Thickness(2, 2, 2, 0), Padding = new Thickness(9, 6, 10, 8), Child = grid };
        }

        private static void ApplyPalette(ResourceDictionary d, bool dark)
        {
            if (dark)
            {
                d["MenuBg"] = B("#E8181C1D");
                d["MenuBorder"] = B("#00000000");
                d["MenuBorderThickness"] = new Thickness(0);
                d["MenuFg"] = B("#FFE0E3E4");
                d["MenuMuted"] = B("#FF889295");
                d["MenuIcon"] = B("#FF87D2E1");
                d["MenuIconHover"] = B("#FFA6E4F0");
                d["MenuIconTileBg"] = B("#2687D2E1");
                d["MenuHover"] = B("#2687D2E1");
                d["MenuDivider"] = B("#0EFFFFFF");
                d["MenuDangerHover"] = B("#4D93000A");
                d["MenuDangerFg"] = B("#FFFFDAD6");
            }
            else
            {
                d["MenuBg"] = B("#F2F7FAFA");
                d["MenuBorder"] = B("#66BEC8CB");
                d["MenuBorderThickness"] = new Thickness(1);
                d["MenuFg"] = B("#FF181C1D");
                d["MenuMuted"] = B("#FF6F797B");
                d["MenuIcon"] = B("#FF00515C");
                d["MenuIconHover"] = B("#FF0F6B78");
                d["MenuIconTileBg"] = B("#1F00515C");
                d["MenuHover"] = B("#1A00515C");
                d["MenuDivider"] = B("#33BEC8CB");
                d["MenuDangerHover"] = B("#26BA1A1A");
                d["MenuDangerFg"] = B("#FF6A1111");
            }
        }

        private static SolidColorBrush B(string hex)
        {
            var b = new SolidColorBrush((Color)ColorConverter.ConvertFromString(hex));
            b.Freeze();
            return b;
        }
    }
}
