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
global using global::Leo.IncForge.Infrastructure.Audio;
global using global::Leo.IncForge.Infrastructure.Video;
global using global::Leo.IncForge.Infrastructure.Images;
global using global::Leo.IncForge.Infrastructure.Documents;
global using global::Leo.IncForge.Infrastructure.Streaming;
global using global::Leo.IncForge.Infrastructure.Media;
global using global::Leo.IncForge.Infrastructure.Platform;
global using global::Leo.IncForge.Infrastructure.Process;
global using global::Leo.IncForge.Infrastructure.Process.Logging;
global using global::Leo.IncForge.Infrastructure.Security;
global using global::Leo.IncForge.Infrastructure.Common;

// Каркас и навигация приложения
global using Leo.IncForge.App.Common;
global using Leo.IncForge.App.Navigation;
global using Leo.IncForge.App.Shell;

// Функциональные срезы (Features)
global using Leo.IncForge.App.Features.Home;
global using Leo.IncForge.App.Features.Converter;
global using Leo.IncForge.App.Features.Converter.Components;
global using Leo.IncForge.App.Features.Extractor;
global using Leo.IncForge.App.Features.Downloader;
global using Leo.IncForge.App.Features.Video;
global using Leo.IncForge.App.Features.Audio;
global using Leo.IncForge.App.Features.Images;
global using Leo.IncForge.App.Features.Documents;
global using Leo.IncForge.App.Features.Metadata;
global using Leo.IncForge.App.Features.Logs;
global using Leo.IncForge.App.Features.Settings;
