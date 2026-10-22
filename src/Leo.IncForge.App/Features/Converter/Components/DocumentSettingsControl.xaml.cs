using Microsoft.Extensions.DependencyInjection;
using Microsoft.UI.Xaml.Controls;

namespace Leo.IncForge.App.Features.Converter.Components;

/// <summary>
/// Представляет панель настроек для конвертации документов.
/// </summary>
public sealed partial class DocumentSettingsControl : UserControl
{
    public ConverterViewModel ViewModel { get; }

    public DocumentSettingsControl()
    {
        ViewModel = App.Current.Services.GetRequiredService<ConverterViewModel>();
        this.InitializeComponent();
    }
}
