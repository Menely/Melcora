namespace Leo.IncForge.Core.Abstractions;

using System;
using System.Collections.Generic;
using System.Text;
using System.Threading;
using System.Threading.Tasks;

/// <summary>
/// Представляет результат выполнения внешнего процесса.
/// </summary>
/// <param name="ExitCode">Код завершения процесса (0 = успех).</param>
/// <param name="StandardOutput">Накопленный стандартный вывод процесса (с обрезкой при большом объёме).</param>
/// <param name="StandardError">Накопленный поток ошибок процесса (с обрезкой при большом объёме).</param>
/// <param name="IsOutputTruncated">Признак того, что вывод был обрезан из-за превышения лимита.</param>
public sealed record ProcessRunResult(
    int ExitCode,
    string StandardOutput,
    string StandardError,
    bool IsOutputTruncated = false)
{
    /// <summary>
    /// Возвращает true, если процесс завершился с кодом 0.
    /// </summary>
    public bool IsSuccess => ExitCode == 0;
}

/// <summary>
/// Определяет контракт для запуска внешних исполняемых процессов.
/// Аргументы передаются списком, а не строкой, чтобы исключить ошибки экранирования
/// и инъекцию аргументов через пользовательские данные (пути, URL, учётные данные).
/// </summary>
public interface IProcessRunner
{
    /// <summary>
    /// Асинхронно запускает внешний исполняемый файл и ожидает его завершения.
    /// </summary>
    /// <param name="executablePath">Абсолютный путь к исполняемому файлу.</param>
    /// <param name="arguments">
    /// Аргументы командной строки. Каждый элемент передаётся процессу как отдельный
    /// аргумент; экранирование выполняется средствами операционной системы.
    /// Значения, начинающиеся с «-», считаются опциями — чтобы пользовательские данные
    /// не были интерпретированы как опция, используйте <c>--</c> в качестве разделителя.
    /// </param>
    /// <param name="cancellationToken">Токен для отмены операции (убивает процесс).</param>
    /// <param name="onOutputReceived">
    /// Обратный вызов для обработки строк вывода в реальном времени (для прогресса).
    /// Исключения внутри обратного вызова перехватываются и не влияют на процесс.
    /// </param>
    /// <param name="environmentVariables">
    /// Опциональный словарь переменных окружения, добавляемых к процессу.
    /// </param>
    /// <param name="timeout">
    /// Максимальное время выполнения процесса. При превышении процесс и всё его дерево
    /// принудительно завершаются, а метод завершается с <see cref="TimeoutException"/>.
    /// Если не задан или равен <see cref="TimeSpan.Zero"/>, ожидание не ограничено по времени.
    /// </param>
    /// <param name="outputEncoding">
    /// Кодировка вывода процесса. Если не задана, используется UTF-8.
    /// </param>
    /// <param name="captureOutput">
    /// Если <c>false</c>, вывод процесса не накапливается в памяти (экономия ОЗУ при
    /// длительных операциях, где важен только прогресс и код возврата).
    /// </param>
    /// <returns>Результат выполнения процесса.</returns>
    Task<ProcessRunResult> RunAsync(
        string executablePath,
        IReadOnlyList<string> arguments,
        CancellationToken cancellationToken,
        Action<string>? onOutputReceived = null,
        IDictionary<string, string>? environmentVariables = null,
        TimeSpan? timeout = null,
        Encoding? outputEncoding = null,
        bool captureOutput = true);
}