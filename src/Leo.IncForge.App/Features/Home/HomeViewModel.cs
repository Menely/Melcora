using System;
using System.Collections.Generic;
using System.Linq;

using CommunityToolkit.Mvvm.ComponentModel;

using Leo.IncForge.App.Services;

namespace Leo.IncForge.App.Features.Home;

/// <summary>
/// ViewModel главной страницы.
/// Формирует секции категорий инструментов и предоставляет данные статистики.
/// </summary>
/// <remarks>
/// Раньше страница показывала по одной категории, переключаемой селектором.
/// Переключатель оказался лишним звеном: инструменты всё равно перечислены
/// в боковом меню, а половина секций при этом была скрыта. Теперь все
/// категории выведены сразу, поэтому фильтрации в модели нет вовсе.
/// </remarks>
public partial class HomeViewModel : ViewModelBase
{
    /// <summary>
    /// Идентификатор категории общего назначения.
    /// </summary>
    public const string CategoryGeneral = "General";

    /// <summary>
    /// Идентификатор категории видеоинструментов.
    /// </summary>
    public const string CategoryVideo = "Video";

    /// <summary>
    /// Идентификатор категории аудиоинструментов.
    /// </summary>
    public const string CategoryAudio = "Audio";

    /// <summary>
    /// Идентификатор категории работы с метаданными.
    /// </summary>
    public const string CategoryMetadata = "Metadata";

    /// <summary>
    /// Идентификатор категории изображений.
    /// </summary>
    public const string CategoryImages = "Images";

    /// <summary>
    /// Идентификатор категории документов.
    /// </summary>
    public const string CategoryDocuments = "Documents";

    /// <summary>
    /// Количество категорий в одной строке.
    /// </summary>
    /// <remarks>
    /// Категории выводятся рядами, а не колонками: иначе заголовки второй
    /// категории в соседних колонках оказываются на разной высоте, и ряд
    /// выглядит разобранным. Цена решения — высота строки задаётся самой
    /// высокой категорией в ней, поэтому низкие категории оставляют пустое
    /// место. При трёх колонках на карточку приходится около 350 пикселей:
    /// четырёх было мало, описание инструментов приходилось обрезать.
    /// </remarks>
    private const int CategoriesPerRow = 3;

    private readonly IStatisticsService _statisticsService;
    private readonly ISettingsService _settingsService;

    /// <summary>
    /// Инициализирует новый экземпляр <see cref="HomeViewModel"/>.
    /// </summary>
    /// <param name="statisticsService">Сервис для работы со статистикой.</param>
    /// <param name="settingsService">Сервис доступа к настройкам.</param>
    public HomeViewModel(IStatisticsService statisticsService, ISettingsService settingsService)
    {
        _statisticsService = statisticsService;
        _settingsService = settingsService;

        IReadOnlyList<ToolCategory> categories =
        [
            new ToolCategory
            {
                Tag = CategoryGeneral,
                Title = "Общее",
                Glyph = "\uE8AB",
                Tools =
                [
                    CreateTool(
                        "Конвертер",
                        "Смена контейнера видео, кодирование аудио, изображений и документов",
                        "\uE8AB",
                        CategoryGeneral,
                        "Converter",
                        isAvailable: true),

                    CreateTool(
                        "Экстрактор",
                        "Извлечение отдельных видео- и аудиодорожек, субтитров и шрифтов",
                        "\uE8C6",
                        CategoryGeneral,
                        "Extractor",
                        isAvailable: true),

                    CreateTool(
                        "Загрузчик",
                        "Скачивание роликов и списков воспроизведения по ссылке",
                        "\uE896",
                        CategoryGeneral,
                        "Downloader",
                        isAvailable: true)
                ]
            },

            new ToolCategory
            {
                Tag = CategoryVideo,
                Title = "Видео",
                Glyph = "\uE714",
                Tools =
                [
                    CreateTool(
                        "Транскодер",
                        "Перекодирование видео с изменением кодека и параметров качества",
                        "\uE9F5",
                        CategoryVideo,
                        "Transcoder",
                        isAvailable: false),

                    CreateTool(
                        "Муксинг",
                        "Объединение видео и аудиодорожек в готовый файл без перекодирования",
                        "\uE729",
                        CategoryVideo,
                        "Muxing",
                        isAvailable: false)
                ]
            },

            new ToolCategory
            {
                Tag = CategoryAudio,
                Title = "Аудио",
                Glyph = "\uE189",
                Tools =
                [
                    CreateTool(
                        "Даунмикс",
                        "Сведение многоканального звука в стерео",
                        "\uE767",
                        CategoryAudio,
                        "Downmix",
                        isAvailable: false),

                    CreateTool(
                        "Нарезка аудио",
                        "Вырезание фрагментов по времени или по границам тишины",
                        "\uE78A",
                        CategoryAudio,
                        "AudioTrim",
                        isAvailable: false)
                ]
            },

            new ToolCategory
            {
                Tag = CategoryMetadata,
                Title = "Метаданные",
                Glyph = "\uE8EC",
                Tools =
                [
                    CreateTool(
                        "Редактор метаданных",
                        "Просмотр и изменение тегов, названий и обложки",
                        "\uE8EC",
                        CategoryMetadata,
                        "MetadataEditor",
                        isAvailable: false),

                    CreateTool(
                        "Очистка метаданных",
                        "Полное удаление тегов и служебной информации из файла",
                        "\uE894",
                        CategoryMetadata,
                        "MetadataClear",
                        isAvailable: false)
                ]
            },

            new ToolCategory
            {
                Tag = CategoryImages,
                Title = "Изображения",
                Glyph = "\uEB9F",
                Tools =
                [
                    CreateTool(
                        "Удаление полос",
                        "Устранение чересстрочных помех видеопотока",
                        "\uE7A8",
                        CategoryImages,
                        "Deband",
                        isAvailable: false),

                    CreateTool(
                        "Ресайз",
                        "Изменение разрешения и частоты кадров с перекодированием",
                        "\uE744",
                        CategoryImages,
                        "Resize",
                        isAvailable: false)
                ]
            },

            new ToolCategory
            {
                Tag = CategoryDocuments,
                Title = "Документы",
                Glyph = "\uE7C3",
                Tools =
                [
                    CreateTool(
                        "PDF мастер",
                        "Объединение, разделение и сортировка страниц документов",
                        "\uEA90",
                        CategoryDocuments,
                        "PdfMaster",
                        isAvailable: false)
                ]
            }
        ];

        Rows = SplitIntoRows(categories);

        AvailableToolsCount = categories.Sum(category => category.AvailableCount);
        TotalToolsCount = categories.Sum(category => category.TotalCount);
    }

/// <summary>
    /// Ряды секций, заполненные слева направо.
    /// </summary>
/// <remarks>
    /// Каждый ряд дополнен пустыми ячейками до <see cref="CategoriesPerRow"/>,
    /// поэтому разметка может обращаться к любой ячейке, не проверяя границы.
    /// Порядок категорий не меняется.
    /// </remarks>
    public IReadOnlyList<IReadOnlyList<ToolCategory?>> Rows { get; }

    /// <summary>
    /// Категория в верхнем ряду, первая слева.
    /// </summary>
    public ToolCategory? TopFirst => Get(0, 0);

    /// <summary>
    /// Категория в верхнем ряду, вторая слева.
    /// </summary>
    public ToolCategory? TopSecond => Get(0, 1);

    /// <summary>
    /// Категория в верхнем ряду, третья слева.
    /// </summary>
    public ToolCategory? TopThird => Get(0, 2);

    /// <summary>
    /// Категория в нижнем ряду, первая слева.
    /// </summary>
    public ToolCategory? BottomFirst => Get(1, 0);

    /// <summary>
    /// Категория в нижнем ряду, вторая слева.
    /// </summary>
    public ToolCategory? BottomSecond => Get(1, 1);

    /// <summary>
    /// Категория в нижнем ряду, третья слева.
    /// </summary>
    public ToolCategory? BottomThird => Get(1, 2);

    /// <summary>
    /// Возвращает категорию по координатам ячейки.
    /// </summary>
    /// <param name="row">Номер ряда.</param>
    /// <param name="column">Номер колонки.</param>
    /// <returns>Категория или <see langword="null"/>, если ячейка пуста.</returns>
    /// <remarks>
    /// Свойства ячеек объявлены явно, потому что вложенные индексы в пути
    /// привязки не принимает XAML-компилятор WinUI 3, а обычный
    /// <c>{Binding}</c> в таком случае разрешается уже во время работы
    /// приложения: ошибка проявилась бы пустыми секциями, а не сборкой.
    /// </remarks>
    private ToolCategory? Get(int row, int column)
    {
        return row < Rows.Count ? Rows[row][column] : null;
    }

    /// <summary>
    /// Количество реализованных инструментов во всём приложении.
    /// </summary>
    public int AvailableToolsCount { get; }

    /// <summary>
    /// Общее количество инструментов, включая незавершённые.
    /// </summary>
    public int TotalToolsCount { get; }

    /// <summary>
    /// Название программы для блока на главной странице.
    /// </summary>
    public string AppName => _settingsService.AppName;

    /// <summary>
    /// Версия приложения.
    /// </summary>
    public string AppVersion => "v0.0.1";

    /// <summary>
    /// Персонализированное приветствие с учётом текущего времени суток и имени пользователя.
    /// </summary>
    public string Greeting => GetGreeting();

    /// <summary>
    /// Формирует строку приветствия на основе текущего времени суток и имени пользователя.
    /// </summary>
    private static string GetGreeting()
    {
        int hour = DateTime.Now.Hour;
        string timeGreeting = hour switch
        {
            >= 5 and < 12 => "Доброе утро",
            >= 12 and < 18 => "Добрый день",
            >= 18 and < 23 => "Добрый вечер",
            _ => "Доброй ночи"
        };

        string userName = Environment.UserName;
        return string.IsNullOrWhiteSpace(userName)
            ? $"{timeGreeting}!"
            : $"{timeGreeting}, {userName}!";
    }

    /// <summary>
    /// Общее количество запусков инструментов.
    /// </summary>
    public int TotalToolLaunches => _statisticsService.TotalToolLaunches;

    /// <summary>
    /// Общее количество обработанных файлов.
    /// </summary>
    public int TotalProcessedFiles => _statisticsService.TotalProcessedFiles;

    /// <summary>
    /// Время работы в приложении в часах.
    /// </summary>
    public int TotalTimeInAppHours => (int)_statisticsService.TotalTimeInApp.TotalHours;

    /// <summary>
    /// Возвращает цвет категории для оформления иконки инструмента.
    /// </summary>
    /// <param name="categoryTag">Идентификатор категории.</param>
    /// <returns>Цвет в виде <c>#RRGGBB</c>.</returns>
    /// <remarks>
    /// Палитра повторяет соглашения о цвете категорий в операционных
    /// системах Windows: синий — видео, янтарный — аудио, фиолетовый —
    /// метаданные, зелёный — изображения. Инструменты общего назначения
    /// получают бирюзовый, чтобы не совпадать ни с одной из групп.
    /// </remarks>
    private static string AccentFor(string categoryTag)
    {
        return categoryTag switch
        {
            CategoryVideo => "#4CC2FF",
            CategoryAudio => "#FFB900",
            CategoryMetadata => "#C77DFF",
            CategoryImages => "#6CCB5F",
            CategoryDocuments => "#FF8C8C",
            _ => "#64D2FF"
        };
    }

    /// <summary>
    /// Создаёт описание инструмента.
    /// </summary>
    /// <param name="title">Название инструмента.</param>
    /// <param name="description">Краткое пояснение назначения.</param>
    /// <param name="glyph">Глиф иконки Segoe Fluent Icons.</param>
    /// <param name="categoryTag">Идентификатор категории.</param>
    /// <param name="menuTag">
    /// Тег элемента бокового меню. Обязан совпадать с ним: <c>MainPage</c>
    /// разрешает тип страницы навигации именно по этому тегу.
    /// </param>
    /// <param name="isAvailable">Признак реализованного инструмента.</param>
    private static ToolCardItem CreateTool(
        string title,
        string description,
        string glyph,
        string categoryTag,
        string menuTag,
        bool isAvailable)
    {
        return new ToolCardItem
        {
            Title = title,
            Description = description,
            Glyph = glyph,
            CategoryTag = categoryTag,
            MenuTag = menuTag,
            AccentColor = AccentFor(categoryTag),
            IsAvailable = isAvailable
        };
    }

    /// <summary>
    /// Раскладывает категории по рядам, сохраняя их порядок.
    /// </summary>
    /// <param name="categories">Категории в порядке отображения.</param>
    /// <remarks>
    /// Неполный последний ряд дополняется пустыми ячейками: без этого
    /// разметке пришлось бы отдельно обрабатывать неполный ряд.
    /// </remarks>
    private static IReadOnlyList<IReadOnlyList<ToolCategory?>> SplitIntoRows(
        IReadOnlyList<ToolCategory> categories)
    {
        List<IReadOnlyList<ToolCategory?>> rows = [];

        for (int start = 0; start < categories.Count; start += CategoriesPerRow)
        {
            ToolCategory?[] row = new ToolCategory?[CategoriesPerRow];

            for (int offset = 0; offset < CategoriesPerRow; offset++)
            {
                int index = start + offset;
                row[offset] = index < categories.Count ? categories[index] : null;
            }

            rows.Add(row);
        }

        return rows;
    }

    /// <summary>
    /// Обновляет показатели статистики при возврате на страницу.
    /// </summary>
    public void RefreshStatistics()
    {
        OnPropertyChanged(nameof(TotalToolLaunches));
        OnPropertyChanged(nameof(TotalProcessedFiles));
        OnPropertyChanged(nameof(TotalTimeInAppHours));
        OnPropertyChanged(nameof(AppName));
        OnPropertyChanged(nameof(Greeting));
    }
}