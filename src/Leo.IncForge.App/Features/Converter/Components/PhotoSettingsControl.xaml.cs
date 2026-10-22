using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml.Controls;

namespace Leo.IncForge.App.Features.Converter.Components;

public sealed partial class PhotoSettingsControl : UserControl
{
    public ConverterViewModel ViewModel { get; }

    public PhotoSettingsControl()
    {
        ViewModel = App.Current.Services.GetRequiredService<ConverterViewModel>();
        this.InitializeComponent();
    }
}
