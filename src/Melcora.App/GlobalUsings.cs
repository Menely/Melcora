// Системные пространства имен
global using System;
global using System.Collections.Generic;
global using System.Collections.ObjectModel;
global using System.IO;
global using System.Threading;
global using System.Threading.Tasks;

// Графический фреймворк WinUI 3
global using Microsoft.UI.Xaml;
global using Microsoft.UI.Xaml.Controls;
global using Microsoft.UI.Xaml.Media;

// Архитектурный инструментарий CommunityToolkit MVVM
global using CommunityToolkit.Mvvm.ComponentModel;
global using CommunityToolkit.Mvvm.Input;

// Инфраструктурные домены приложения
global using global::Melcora.Infrastructure.Audio;
global using global::Melcora.Infrastructure.Video;
global using global::Melcora.Infrastructure.Images;
global using global::Melcora.Infrastructure.Documents;
global using global::Melcora.Infrastructure.Streaming;
global using global::Melcora.Infrastructure.Media;
global using global::Melcora.Infrastructure.Platform;
global using global::Melcora.Infrastructure.Process;
global using global::Melcora.Infrastructure.Process.Logging;
global using global::Melcora.Infrastructure.Security;
global using global::Melcora.Infrastructure.Common;

// Каркас и навигация приложения
global using Melcora.App.Common;
global using Melcora.App.Navigation;
global using Melcora.App.Shell;

// Функциональные срезы (Features)
global using Melcora.App.Features.Home;
global using Melcora.App.Features.Converter;
global using Melcora.App.Features.Converter.Components;
global using Melcora.App.Features.Extractor;
global using Melcora.App.Features.Downloader;
global using Melcora.App.Features.Video;
global using Melcora.App.Features.Audio;
global using Melcora.App.Features.Images;
global using Melcora.App.Features.Documents;
global using Melcora.App.Features.Metadata;
global using Melcora.App.Features.Logs;
global using Melcora.App.Features.Settings;
