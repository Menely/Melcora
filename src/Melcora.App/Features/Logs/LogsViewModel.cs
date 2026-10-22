using System;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Melcora.App.Services;
using Melcora.Core.Abstractions;
using Melcora.Core.Models;
using Microsoft.Extensions.Logging;
using Microsoft.UI.Dispatching;

namespace Melcora.App.Features.Logs;

/// <summary>
    /// Модель представления для страницы общих логов приложения.
/// Отвечает за загрузку логов из файла и подписку на новые события.
/// </summary>
public partial class LogsViewModel : ObservableObject, IDisposable
{
    private readonly ILogService _logService;
    private readonly ILogger<LogsViewModel> _logger;
    private readonly DispatcherQueue _dispatcherQueue;
    private bool _disposed;
    
    [ObservableProperty]
    private ObservableCollection<UiLogMessage> _logMessages = [];
    
    public LogsViewModel(ILogService logService, ILogger<LogsViewModel> logger)
    {
        _logService = logService;
        _logger = logger;
        _dispatcherQueue = DispatcherQueue.GetForCurrentThread();
        
        LoadHistoricalLogs();
        
        _logService.LogReceived += OnLogReceived;
        _logger.LogInformation("Инициализирована модель представления общих логов.");
    }
    
    /// <summary>
    /// Создает UI-модель лога на основе базового сообщения.
    /// </summary>
    private UiLogMessage CreateUiLogMessage(LogMessage msg)
    {
        return new UiLogMessage
        {
            FormattedTimestamp = msg.Timestamp.ToString("yyyy-MM-dd HH:mm:ss"),
            Level = msg.Level,
            Message = msg.Message,
            ExceptionInfo = msg.ExceptionInfo,
            ExceptionVisibility = string.IsNullOrEmpty(msg.ExceptionInfo) ? "Collapsed" : "Visible",
            LevelColor = GetLevelHexColor(msg.Level),
            MsgColor = GetMsgHexColor(msg.Level)
        };
    }

    private static string GetLevelHexColor(string level)
    {
        return level switch
        {
            "TRC" or "DBG" => "#FF8BE9FD", // Dracula Cyan
            "INF" => "#FF50FA7B",          // Dracula Green
            "WRN" => "#FFF1FA8C",          // Dracula Yellow
            "ERR" or "CRT" => "#FFFF5555",          // Dracula Red
            _ => "#FFF8F8F2"               // Dracula White
        };
    }

    private static string GetMsgHexColor(string level)
    {
        return level switch
        {
            "TRC" or "DBG" => "#FFA0A0A0", // Dim gray
            "ERR" or "CRT" => "#FFFF79C6", // Dracula Pink / light red for error messages
            _ => "#FFF8F8F2"               // Dracula White
        };
    }

    /// <summary>
    /// Загружает исторические логи из файла app.log.
    /// </summary>
    private void LoadHistoricalLogs()
    {
        try
        {
            string logDir = LogService.GetLogsDirectory();
            string logFile = Path.Combine(logDir, "app.log");
            
            if (File.Exists(logFile))
            {
                using var fs = new FileStream(logFile, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
                using var reader = new StreamReader(fs, System.Text.Encoding.UTF8);
                
                string? line;
                System.Collections.Generic.List<LogMessage> tempLogs = [];

                while ((line = reader.ReadLine()) != null)
                {
                    // Простейший парсинг строки лога вида: [2026-07-20 05:35:30] [Info] Сообщение
                    if (line.StartsWith("[") && line.Length > 21)
                    {
                        string timestampStr = line.Substring(1, 19);
                        if (DateTime.TryParse(timestampStr, out DateTime timestamp))
                        {
                            int levelStart = line.IndexOf('[', 21);
                            int levelEnd = line.IndexOf(']', levelStart);
                            
                            if (levelStart != -1 && levelEnd != -1)
                            {
                                string level = line.Substring(levelStart + 1, levelEnd - levelStart - 1);
                                string message = line.Substring(levelEnd + 2);
                                
                                tempLogs.Add(new LogMessage
                                {
                                    Timestamp = timestamp,
                                    Level = level,
                                    Message = message
                                });
                                continue;
                            }
                        }
                    }
                    
                    // Если строка не распарсилась (например, это стек исключения), добавляем к последнему сообщению
                    if (tempLogs.Any())
                    {
                        var lastMsg = tempLogs.Last();
                        lastMsg.ExceptionInfo += (string.IsNullOrEmpty(lastMsg.ExceptionInfo) ? "" : Environment.NewLine) + line;
                    }
                }

                foreach (var log in tempLogs)
                {
                    LogMessages.Add(CreateUiLogMessage(log));
                }
            }
        }
        catch (Exception ex)
        {
            _logger.LogError(ex, "Ошибка при загрузке исторических логов в LogsViewModel.");
        }
    }
    
    private void OnLogReceived(LogMessage message)
    {
        // Коллекция ограничена: журнал пополняется каждой записью
        // приложения и без ограничения расходовал бы память при долгой работе.
        if (LogMessages.Count >= MaxLogMessages)
        {
            return;
        }

        _dispatcherQueue?.TryEnqueue(() =>
        {
            LogMessages.Add(CreateUiLogMessage(message));

            if (LogMessages.Count > MaxLogMessages)
            {
                LogMessages.RemoveAt(0);
            }
        });
    }

    /// <summary>
    /// Максимальное количество сообщений, отображаемых в списке.
    /// </summary>
    private const int MaxLogMessages = 2000;
    
    [RelayCommand]
    private void ClearLogs()
    {
        LogMessages.Clear();
        _logger.LogInformation("Логи были очищены пользователем в UI.");
    }

    [RelayCommand]
    private void OpenLogsDirectory()
    {
        string logDir = LogService.GetLogsDirectory();
        if (!Directory.Exists(logDir))
        {
            Directory.CreateDirectory(logDir);
        }

        if (FileLauncher.OpenDirectory(logDir, _logger))
        {
            _logger.LogInformation("Пользователь открыл папку с логами: {LogDir}", logDir);
        }
    }
    
    /// <summary>
    /// Отписывается от события журнала. Вызывается при выгрузке страницы:
    /// иначе подписка накапливалась при каждом открытии вкладки с логами.
    /// </summary>
    public void Dispose()
    {
        Dispose(true);
        GC.SuppressFinalize(this);
    }

    /// <summary>
    /// Освобождает ресурсы модели представления.
    /// </summary>
    /// <param name="disposing">Признак явного вызова из управляемого кода.</param>
    protected virtual void Dispose(bool disposing)
    {
        if (_disposed)
        {
            return;
        }

        _disposed = true;

        if (disposing)
        {
            _logService.LogReceived -= OnLogReceived;
        }
    }
}
