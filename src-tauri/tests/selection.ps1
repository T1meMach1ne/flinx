$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName PresentationFramework
$window = [Windows.Window]::new()
$window.ShowActivated = $false
$window.ShowInTaskbar = $false
$window.WindowStyle = 'None'
$window.Left = -20000
$window.Top = -20000
$window.Width = 320
$window.Height = 150
$stack = [Windows.Controls.StackPanel]::new()
$window.Content = $stack
$first = [Windows.Controls.TextBox]::new()
$first.Text = 'start 中文 Flinx end'
$second = [Windows.Controls.TextBox]::new()
$second.Text = 'nothing selected'
$password = [Windows.Controls.PasswordBox]::new()
$password.Password = 'fixture'
foreach ($control in @($first, $second, $password)) {
    [void]$stack.Children.Add($control)
}
$timer = [Windows.Threading.DispatcherTimer]::new()
$timer.Interval = [TimeSpan]::FromSeconds(20)
$timer.add_Tick({ $window.Close() })
$timer.Start()
$window.Show()
$first.Select(6, 8)
$window.add_Closed({ [Windows.Threading.Dispatcher]::CurrentDispatcher.InvokeShutdown() })
[Console]::WriteLine(([Windows.Interop.WindowInteropHelper]::new($window)).Handle.ToInt64())
[Windows.Threading.Dispatcher]::Run()
