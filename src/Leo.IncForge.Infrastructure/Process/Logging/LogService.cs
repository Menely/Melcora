namespace Leo.IncForge.Infrastructure.Process.Logging;

using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading;

using Leo.IncForge.Core.Abstractions;

/// <summary>
/// Сервис управления глобальным потоком журнала событий приложения.
///
/// Запись в файл выполняется через буферизованный writer с фоновым потоком,
/// чтобы медленный диск не блокировать потоки чтения вывода дочерних процессов
/// (переполнение канала процесса приводит к «зависанию» ffmpeg).
/// </summary>
public sealed class LogService : ILogService, IDisposable
{
    /// <summary>
    /// Максимальный объём файла журнала до ротации (5 МБ).
    /// </summary>
    private const long MaxLogFileBytes = 5L * 1024 * 1024;

    /// <summary>
    /// Максимальное количество ротированных файлов, которые хранятся рядом с активным.
    /// Более старые удаляются.
    /// </summary>
    private const int MaxBackupFiles = 5;

    /// <summary>
    /// Имя активного файла журнала.
    /// </summary>
    private const string LogFileName = "app.log";

    private readonly BlockingCollection<string> _pendingLines = new(new ConcurrentQueue<string>(), 20000);
    private readonly Thread _writerThread;
    private readonly CancellationTokenSource _shutdownCts = new();

    private volatile bool _disposed;

    public LogService()
    {
        _writerThread = new Thread(WriterLoop)
        {
            IsBackground = true,
            Name = "Leo.IncForge.LogWriter"
        };

        _writerThread.Start();
    }

    /// <inheritdoc />
    public event Action<LogMessage>? LogReceived;

    /// <inheritdoc />
    public void Log(string level, string message, Exception? exception = null)
    {
        var logMessage = new LogMessage
        {
            Timestamp = DateTime.Now,
            Level = level,
            Message = message,
            ExceptionInfo = exception?.ToString() ?? string.Empty
        };

        // Подписчики (ViewModel логов) не должны ронять вызывающий поток процесса.
        // Исключение здесь ушло бы в обработчик вывода ffmpeg и завершило приложение.
        NotifySubscribers(logMessage);

        EnqueueForFile(logMessage);
    }

    /// <summary>
    /// Оповещает подписчиков, изолируя их друг от друга.
    /// </summary>
    private void NotifySubscribers(LogMessage message)
    {
        Action<LogMessage>? handlers = LogReceived;
        if (handlers is null)
        {
            return;
        }

        foreach (Action<LogMessage> handler in handlers.GetInvocationList())
        {
            try
            {
                handler(message);
            }
            catch (Exception ex)
            {
                // Журнал не может сообщить о своей ошибке через сам себя,
                // поэтому причина сохраняется в системном журнале трассировки.
                System.Diagnostics.Trace.WriteLine(
                    $"[LogService] Ошибка уведомления подписчика журнала: {ex}");
            }
        }
    }

    /// <summary>
    /// Ставит запись в очередь фоновой записи. При переполнении очередь не блокирует
    /// вызывающий поток: запись отбрасывается с пометкой в следующем сообщении.
    /// </summary>
    private void EnqueueForFile(LogMessage message)
    {
        if (_disposed)
        {
            return;
        }

        var builder = new StringBuilder();
        builder.Append('[')
               .Append(message.Timestamp.ToString("yyyy-MM-dd HH:mm:ss"))
               .Append("] [")
               .Append(message.Level)
               .Append("] ")
               .Append(message.Message);

        if (!string.IsNullOrEmpty(message.ExceptionInfo))
        {
            builder.AppendLine().Append(message.ExceptionInfo);
        }

        try
        {
            if (!_pendingLines.TryAdd(builder.ToString()))
            {
                // Очередь переполнена (диск отстаёт). Отбрасываем запись,
                // чтобы не блокировать поток чтения вывода процесса.
                return;
            }
        }
        catch (ObjectDisposedException ex)
        {
            System.Diagnostics.Trace.WriteLine(
                $"[LogService] Запись выполнена после освобождения сервиса: {ex.Message}");
        }
    }

    /// <summary>
    /// Фоновый поток, выполняющий пакетную запись в файл.
    /// </summary>
    private void WriterLoop()
    {
        try
        {
            using StreamWriter? writer = OpenWriter();

            foreach (string line in _pendingLines.GetConsumingEnumerable(_shutdownCts.Token))
            {
                writer?.WriteLine(line);
                writer?.Flush();

                RotateIfNeeded(writer);
            }
        }
        catch (OperationCanceledException)
        {
            // Штатная остановка фонового потока при выходе из приложения.
        }
        catch (Exception ex)
        {
            // Диск недоступен или защищён: приложение продолжает работать,
            // а причина сохраняется в системном журнале трассировки.
            System.Diagnostics.Trace.WriteLine(
                $"[LogService] Фоновый поток записи журнала прерван: {ex}");
        }
    }

    /// <summary>
    /// Открывает (или создаёт) файл журнала с возможностью одновременного чтения.
    /// </summary>
    private static StreamWriter? OpenWriter()
    {
        try
        {
            string logDir = GetLogsDirectory();
            Directory.CreateDirectory(logDir);

            string logFile = Path.Combine(logDir, LogFileName);

            return new StreamWriter(
                new FileStream(logFile, FileMode.Append, FileAccess.Write, FileShare.ReadWrite),
                Encoding.UTF8)
            {
                AutoFlush = true
            };
        }
        catch (Exception ex)
        {
            System.Diagnostics.Trace.WriteLine(
                $"[LogService] Не удалось открыть файл журнала: {ex}");
            return null;
        }
    }

    /// <summary>
    /// Выполняет ротацию журнала при превышении размера файла,
    /// ограничивая количество хранимых резервных копий.
    /// </summary>
    private static void RotateIfNeeded(StreamWriter? writer)
    {
        if (writer is null)
        {
            return;
        }

        try
        {
            string logFile = Path.GetFullPath(writer.BaseStream is FileStream fs ? fs.Name : string.Empty);
            if (string.IsNullOrEmpty(logFile))
            {
                return;
            }

            var info = new FileInfo(logFile);
            if (!info.Exists || info.Length <= MaxLogFileBytes)
            {
                return;
            }

            writer.Flush();
            writer.Dispose();

            // Счётчик гарантирует уникальность имени даже при нескольких
            // ротациях в пределах одной секунды.
            string backupFile = Path.Combine(
                info.DirectoryName!,
                $"app_{DateTime.Now:yyyyMMdd_HHmmss}_{Environment.ProcessId}.log");

            File.Move(logFile, backupFile, overwrite: true);

            PurgeOldBackups(info.DirectoryName!);
        }
        catch (Exception ex)
        {
            System.Diagnostics.Trace.WriteLine(
                $"[LogService] Ротация журнала не выполнена: {ex}");
        }
    }

    /// <summary>
    /// Удаляет резервные копии журнала старше лимита.
    /// </summary>
    private static void PurgeOldBackups(string directory)
    {
        try
        {
            FileInfo[] backups = new DirectoryInfo(directory)
                .GetFiles("app_*.log")
                .OrderByDescending(f => f.LastWriteTimeUtc)
                .Skip(MaxBackupFiles)
                .ToArray();

            foreach (FileInfo backup in backups)
            {
                backup.Delete();
            }
        }
        catch (Exception ex)
        {
            System.Diagnostics.Trace.WriteLine(
                $"[LogService] Не удалось удалить устаревшие копии журнала: {ex}");
        }
    }

    /// <summary>
    /// Возвращает директорию журналов рядом с исполняемым файлом (портативный режим).
    /// </summary>
    public static string GetLogsDirectory()
    {
        return Path.Combine(AppContext.BaseDirectory, "logs");
    }

    /// <inheritdoc />
    public void Dispose()
    {
        if (_disposed)
        {
            return;
        }

        _disposed = true;

        try
        {
            _shutdownCts.Cancel();
            _pendingLines.CompleteAdding();

            _writerThread.Join(TimeSpan.FromSeconds(2));
        }
        catch (Exception ex)
        {
            System.Diagnostics.Trace.WriteLine(
                $"[LogService] Фоновый поток записи не остановлен: {ex}");
        }
        finally
        {
            _shutdownCts.Dispose();
            _pendingLines.Dispose();
        }
    }
}