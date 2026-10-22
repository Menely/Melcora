using CommunityToolkit.Mvvm.ComponentModel;

namespace Leo.IncForge.App.Common;

/// <summary>
/// Базовый класс для всех ViewModels приложения.
/// Наследуется от <see cref="ObservableObject"/> из CommunityToolkit.Mvvm,
/// предоставляя поддержку <see cref="System.ComponentModel.INotifyPropertyChanged"/>
/// и <see cref="System.ComponentModel.INotifyPropertyChanging"/>.
/// </summary>
public abstract partial class ViewModelBase : ObservableObject
{
}
