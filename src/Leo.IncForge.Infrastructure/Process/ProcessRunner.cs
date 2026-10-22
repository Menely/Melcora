namespace Leo.IncForge.Infrastructure.Process;

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

using Leo.IncForge.Core.Abstractions;

using Microsoft.Extensions.Logging;

/// <summary>
/// Реализация запуска внешних процессов с поддержкой:
/// асинхронного ожидания, перенаправления ввода и вывода, отмены, таймаута
/// и потокобезопасного накопления вывода с ограничением по объёму.
/// Аргументы передаются через <see cref="ProcessStartInfo.ArgumentList"/>,
/// что исключает ошибки ручного экранирования и инъекцию аргументов.
/// </summary>
/// <param name="logger">Журнал выполнения процессов.</param>
public sealed class ProcessRunner(ILogger<ProcessRunner> logger) : IProcessRunner
{
    /// <summary>
    /// Максимальный объём накапливаемого вывода в байтах (для каждого потока отдельно).
    /// При превышении сохраняется «хвост» — именно он содержит сообщения об ошибках.
    /// </summary>
    private const int MaxCapturedBytes = 256 * 1024;

    /// <summary>
    /// Максимальная длина вывода, попадающего в журнал.
    /// </summary>
    private const int MaxLoggedErrorLength = 8000;

    /// <summary>
    /// Опции, значение которых нельзя выводить в журнал.
    /// </summary>
    private static readonly HashSet<string> SensitiveFlags = new(StringComparer.OrdinalIgnoreCase)
    {
        "--password", "-p", "--username", "-u", "--netrc", "--netrc-location",
        "--video-password", "--ap-mso", "--client-certificate-password",
        "--cookies", "--cookies-from-browser"
    };

    /// <inheritdoc />
    public async Task<ProcessRunResult> RunAsync(
        string executablePath,
        IReadOnlyList<string> arguments,
        CancellationToken cancellationToken,
        Action<string>? onOutputReceived = null,
        IDictionary<string, string>? environmentVariables = null,
        TimeSpan? timeout = null,
        Encoding? outputEncoding = null,
        bool captureOutput = true)
    {
        ArgumentNullException.ThrowIfNull(executablePath);
        ArgumentNullException.ThrowIfNull(arguments);

        logger.LogInformation(
            "Запуск внешнего процесса. Исполняемый файл: {Exe}, Аргументы: {Args}",
            executablePath,
            RedactArguments(arguments));

        using Process process = CreateProcess(
            executablePath,
            arguments,
            environmentVariables,
            outputEncoding);

        OutputBuffer stdout = new(captureOutput);
        OutputBuffer stderr = new(captureOutput);

        AttachOutputHandlers(process, onOutputReceived, stdout, stderr);

        if (!TryStart(process, executablePath))
        {
            return new ProcessRunResult(-1, string.Empty, $"Не удалось запустить '{executablePath}'.");
        }

        CloseStandardInput(process);

        process.BeginOutputReadLine();
        process.BeginErrorReadLine();

        logger.LogDebug("Процесс запущен. PID: {Pid}", SafeGetProcessId(process));

        await WaitForCompletionAsync(process, executablePath, timeout, cancellationToken)
            .ConfigureAwait(false);

        return BuildResult(process, stdout, stderr);
    }

    /// <summary>
    /// Создаёт описание процесса с перенаправлением потоков.
    /// </summary>
    private static Process CreateProcess(
        string executablePath,
        IReadOnlyList<string> arguments,
        IDictionary<string, string>? environmentVariables,
        Encoding? outputEncoding)
    {
        Encoding encoding = outputEncoding ?? Encoding.UTF8;

        var startInfo = new ProcessStartInfo
        {
            FileName = executablePath,
            UseShellExecute = false,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            CreateNoWindow = true,
            StandardOutputEncoding = encoding,
            StandardErrorEncoding = encoding
        };

        foreach (string argument in arguments)
        {
            startInfo.ArgumentList.Add(argument);
        }

        if (environmentVariables is not null)
        {
            foreach (KeyValuePair<string, string> variable in environmentVariables)
            {
                startInfo.Environment[variable.Key] = variable.Value;
            }
        }

        return new Process { StartInfo = startInfo };
    }

    /// <summary>
    /// Подписывает обработчики чтения вывода.
    /// Обработчики выполняются на потоках пула, поэтому их тела обязаны быть
    /// защищены: любое исключение привело бы к аварийному завершению процесса.
    /// </summary>
    private void AttachOutputHandlers(
        Process process,
        Action<string>? onOutputReceived,
        OutputBuffer stdout,
        OutputBuffer stderr)
    {
        process.OutputDataReceived += (_, e) =>
        {
            if (e.Data is not null)
            {
                stdout.Append(e.Data);
                SafeInvoke(onOutputReceived, e.Data);
            }
        };

        process.ErrorDataReceived += (_, e) =>
        {
            if (e.Data is not null)
            {
                stderr.Append(e.Data);

                // ffmpeg и yt-dlp пишут прогресс и часть ошибок в stderr —
                // перенаправляем их в тот же поток обратных вызовов.
                SafeInvoke(onOutputReceived, e.Data);
            }
        };
    }

    /// <summary>
    /// Запускает процесс, перехватывая ошибку отсутствующего исполняемого файла.
    /// </summary>
    private bool TryStart(Process process, string executablePath)
    {
        try
        {
            process.Start();
            return true;
        }
        catch (Win32Exception ex)
        {
            logger.LogError(ex, "Не удалось запустить процесс: {Exe}", executablePath);
            return false;
        }
    }

    /// <summary>
    /// Закрывает стандартный ввод: он перенаправлён, но не используется,
    /// и незакрытый канал приводит к зависанию дочернего процесса.
    /// </summary>
    private void CloseStandardInput(Process process)
    {
        try
        {
            process.StandardInput.Close();
        }
        catch (IOException ex)
        {
            // Процесс мог завершиться раньше времени — это не является ошибкой.
            logger.LogDebug(ex, "Стандартный ввод процесса уже закрыт.");
        }
    }

    /// <summary>
    /// Ожидает завершения процесса с учётом отмены и таймаута.
    /// При превышении таймаута процесс и всё его дерево принудительно завершаются.
    /// </summary>
    /// <exception cref="TimeoutException">Превышено время ожидания.</exception>
    /// <exception cref="OperationCanceledException">Получен запрос на отмену.</exception>
    private async Task WaitForCompletionAsync(
        Process process,
        string executablePath,
        TimeSpan? timeout,
        CancellationToken cancellationToken)
    {
        using CancellationTokenSource linkedCts = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);

        if (timeout is { } limit && limit > TimeSpan.Zero)
        {
            linkedCts.CancelAfter(limit);
        }

        try
        {
            await process.WaitForExitAsync(linkedCts.Token).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            bool isTimeout = !cancellationToken.IsCancellationRequested;

            logger.LogWarning(
                "{Reason} Процесс PID {Pid} будет принудительно завершён вместе с дочерними.",
                isTimeout ? "Превышено время ожидания процесса." : "Получен запрос на отмену.",
                SafeGetProcessId(process));

            KillProcessTree(process);

            if (isTimeout)
            {
                throw new TimeoutException(
                    $"Превышено время ожидания процесса '{Path.GetFileName(executablePath)}' " +
                    $"({timeout!.Value.TotalSeconds:F0} с).");
            }

            throw;
        }
    }

    /// <summary>
    /// Формирует результат выполнения и записывает его в журнал.
    /// </summary>
    private ProcessRunResult BuildResult(Process process, OutputBuffer stdout, OutputBuffer stderr)
    {
        int exitCode = SafeGetExitCode(process);

        if (exitCode != 0)
        {
            logger.LogWarning(
                "Процесс завершился с ненулевым кодом: {ExitCode}. Stderr: {Stderr}",
                exitCode,
                TruncateForLog(stderr.ToString()));
        }
        else
        {
            logger.LogInformation(
                "Процесс успешно завершён. ExitCode: {ExitCode}", exitCode);
        }

        return new ProcessRunResult(
            exitCode,
            stdout.ToString(),
            stderr.ToString(),
            stdout.IsTruncated || stderr.IsTruncated);
    }

    /// <summary>
    /// Вызывает пользовательский обработчик вывода, не позволяя исключению из него
    /// прервать чтение потока процесса.
    /// </summary>
    private void SafeInvoke(Action<string>? handler, string line)
    {
        if (handler is null)
        {
            return;
        }

        try
        {
            handler(line);
        }
        catch (Exception ex)
        {
            // Ошибка разбора одной строки не должна завершать процесс ffmpeg/yt-dlp
            // и тем более приводить к аварийному завершению всего приложения.
            logger.LogDebug(ex, "Ошибка в обработчике вывода процесса: {Line}", line);
        }
    }

    /// <summary>
    /// Принудительно завершает процесс и всё дерево дочерних процессов.
    /// </summary>
    private void KillProcessTree(Process process)
    {
        try
        {
            if (!process.HasExited)
            {
                process.Kill(entireProcessTree: true);
            }
        }
        catch (Exception ex)
        {
            logger.LogWarning(
                ex,
                "Не удалось принудительно завершить процесс: {Pid}",
                SafeGetProcessId(process));
        }
    }

    /// <summary>
    /// Безопасно получает идентификатор процесса.
    /// </summary>
    private int SafeGetProcessId(Process process)
    {
        try
        {
            return process.Id;
        }
        catch (InvalidOperationException ex)
        {
            logger.LogDebug(ex, "Идентификатор процесса недоступен.");
            return -1;
        }
    }

    /// <summary>
    /// Безопасно получает код завершения процесса.
    /// </summary>
    private int SafeGetExitCode(Process process)
    {
        try
        {
            return process.ExitCode;
        }
        catch (InvalidOperationException ex)
        {
            logger.LogDebug(ex, "Код завершения процесса недоступен.");
            return -1;
        }
    }

    /// <summary>
    /// Формирует безопасное для журнала представление аргументов:
    /// скрывает значения опций авторизации и отбрасывает query-строку URL,
    /// которая может содержать подписанные токены.
    /// </summary>
    private static string RedactArguments(IReadOnlyList<string> arguments)
    {
        if (arguments.Count == 0)
        {
            return "(без аргументов)";
        }

        StringBuilder builder = new();

        for (int i = 0; i < arguments.Count; i++)
        {
            if (i > 0)
            {
                builder.Append(' ');
            }

            // Значение опции авторизации идёт следующим элементом — скрываем его целиком.
            if (i > 0 && SensitiveFlags.Contains(arguments[i - 1]))
            {
                builder.Append("***");
                continue;
            }

            builder.Append(RedactUrl(arguments[i]));
        }

        return builder.ToString();
    }

    /// <summary>
    /// Убирает query-строку и фрагмент у URL, сохраняя только схему, хост и путь.
    /// Для остальных аргументов возвращает значение без изменений.
    /// </summary>
    private static string RedactUrl(string argument)
    {
        bool isHttp = argument.StartsWith("http://", StringComparison.OrdinalIgnoreCase)
            || argument.StartsWith("https://", StringComparison.OrdinalIgnoreCase);

        if (!isHttp)
        {
            return argument;
        }

        if (!Uri.TryCreate(argument, UriKind.Absolute, out Uri? uri))
        {
            return "<url>";
        }

        return $"{uri.Scheme}://{uri.Host}{uri.AbsolutePath}";
    }

    /// <summary>
    /// Обрезает строку для записи в журнал.
    /// </summary>
    private static string TruncateForLog(string text)
    {
        if (string.IsNullOrEmpty(text) || text.Length <= MaxLoggedErrorLength)
        {
            return text;
        }

        int half = MaxLoggedErrorLength / 2;

        return string.Concat(
            text.AsSpan(0, half),
            $"\n... [{text.Length - MaxLoggedErrorLength} символов пропущено] ...\n",
            text.AsSpan(text.Length - half));
    }

    /// <summary>
    /// Потокобезопасный накопитель вывода процесса с ограничением по объёму.
    /// При переполнении сохраняется «хвост» вывода, так как именно он содержит
    /// итоговое сообщение об ошибке.
    /// </summary>
    private sealed class OutputBuffer
    {
        private readonly object _gate = new();
        private readonly bool _enabled;
        private readonly StringBuilder _buffer = new();

        private int _totalLength;
        private bool _truncated;

        public OutputBuffer(bool enabled)
        {
            _enabled = enabled;
        }

        public bool IsTruncated
        {
            get
            {
                lock (_gate)
                {
                    return _truncated;
                }
            }
        }

        public void Append(string line)
        {
            if (!_enabled)
            {
                return;
            }

            lock (_gate)
            {
                _totalLength += line.Length + Environment.NewLine.Length;

                if (_buffer.Length >= MaxCapturedBytes)
                {
                    _truncated = true;
                    return;
                }

                // При переполнении оставляем только последнюю четверть лимита,
                // чтобы в остатке оказался конец вывода с сообщением об ошибке.
                if (_totalLength > MaxCapturedBytes && _buffer.Length > MaxCapturedBytes / 4)
                {
                    _buffer.Remove(0, _buffer.Length - (MaxCapturedBytes / 4));
                    _truncated = true;
                }

                _buffer.Append(line).Append(Environment.NewLine);
            }
        }

        public override string ToString()
        {
            lock (_gate)
            {
                if (!_truncated)
                {
                    return _buffer.ToString();
                }

                return string.Concat(
                    $"... [{_totalLength} символов вывода, показаны последние] ...\n",
                    _buffer.ToString());
            }
        }
    }
}