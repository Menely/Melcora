//! Движок правил множественного отбора и фильтрации потоков
//! по категориям (`video`, `audio`, `subtitle`, `attachment`) и свойствам.

use super::formatter::normalize_language;
use super::tree::ExtractorTreeNode;
use crate::ExtractionFlags;
use std::collections::BTreeMap;

const CATEGORIES: &[&str] = &["video", "audio", "subtitle", "attachment"];
const PROPERTIES: &[&str] = &["Language", "Codec", "Title"];

/// Канонический набор доступных значений свойств фильтрации по категориям потоков.
pub type FilterRuleMap = BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>;

/// Движок правил множественного выбора и фильтрации потоков по категориям и свойствам.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractorFilterEngine {
    active_rules: FilterRuleMap,
}

impl Default for ExtractorFilterEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ExtractorFilterEngine {
    /// Создаёт движок фильтрации с пустыми правилами для всех категорий.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_rules: create_category_map(),
        }
    }

    /// Создаёт пустую карту категорий (`video`, `audio`, `subtitle`, `attachment`)
    /// и свойств (`Language`, `Codec`, `Title`).
    #[must_use]
    pub fn create_category_map() -> FilterRuleMap {
        create_category_map()
    }

    /// Добавляет или удаляет правило фильтрации без учёта регистра.
    pub fn set_rule(
        &mut self,
        track_type: &str,
        filter_property: &str,
        value: &str,
        is_selected: bool,
    ) {
        let Some(cat_key) = canonical_category(track_type) else {
            return;
        };
        let Some(prop_key) = canonical_property(filter_property) else {
            return;
        };

        let Some(prop_map) = self
            .active_rules
            .get_mut(cat_key)
            .and_then(|props| props.get_mut(prop_key))
        else {
            return;
        };

        let folded = value.to_lowercase();
        if is_selected {
            prop_map.insert(folded, value.to_string());
        } else {
            prop_map.remove(&folded);
        }
    }

    /// Возвращает набор активных значений для категории и свойства.
    #[must_use]
    pub fn active_values(&self, track_type: &str, filter_property: &str) -> Vec<String> {
        let Some(cat_key) = canonical_category(track_type) else {
            return Vec::new();
        };
        let Some(prop_key) = canonical_property(filter_property) else {
            return Vec::new();
        };

        self.active_rules
            .get(cat_key)
            .and_then(|props| props.get(prop_key))
            .map(|vals| vals.values().cloned().collect())
            .unwrap_or_default()
    }

    /// Возвращает количество выбранных правил для категории и свойства.
    #[must_use]
    pub fn selected_count(&self, track_type: &str, filter_property: &str) -> usize {
        let Some(cat_key) = canonical_category(track_type) else {
            return 0;
        };
        let Some(prop_key) = canonical_property(filter_property) else {
            return 0;
        };

        self.active_rules
            .get(cat_key)
            .and_then(|props| props.get(prop_key))
            .map_or(0, BTreeMap::len)
    }

    /// Проверяет, задано ли хотя бы одно правило для указанной категории потоков.
    #[must_use]
    pub fn has_any_active_rule(&self, track_type: &str) -> bool {
        let Some(cat_key) = canonical_category(track_type) else {
            return false;
        };

        self.active_rules
            .get(cat_key)
            .is_some_and(|props| props.values().any(|vals| !vals.is_empty()))
    }

    /// Проверяет, удовлетворяет ли дорожка хотя бы одному активному правилу своей категории.
    #[must_use]
    pub fn matches(&self, node: &ExtractorTreeNode) -> bool {
        let Some(cat_key) = canonical_category(&node.track_type) else {
            return false;
        };
        let Some(cat_rules) = self.active_rules.get(cat_key) else {
            return false;
        };

        if !cat_rules.values().any(|vals| !vals.is_empty()) {
            return false;
        }

        for (prop_key, selected_vals) in cat_rules {
            if selected_vals.is_empty() {
                continue;
            }

            let track_val = match prop_key.as_str() {
                "Language" => normalize_language(&node.language),
                "Codec" => node.codec.trim().to_uppercase(),
                "Title" => node.track_title.clone(),
                _ => String::new(),
            };

            if selected_vals.contains_key(&track_val.to_lowercase()) {
                return true;
            }
        }

        false
    }

    /// Удаляет правила, значения которых больше не встречаются в текущем дереве файлов.
    pub fn prune_obsolete_rules(&mut self, current_available: &FilterRuleMap) {
        for (category, cat_rules) in &mut self.active_rules {
            let Some(cat_available) = current_available.get(category) else {
                for prop_vals in cat_rules.values_mut() {
                    prop_vals.clear();
                }
                continue;
            };

            for (prop_key, selected_vals) in cat_rules {
                let Some(available_vals) = cat_available.get(prop_key) else {
                    selected_vals.clear();
                    continue;
                };

                if available_vals.is_empty() {
                    selected_vals.clear();
                } else {
                    selected_vals.retain(|folded, _| available_vals.contains_key(folded));
                }
            }
        }
    }

    /// Очищает все активные правила фильтрации.
    pub fn clear_all(&mut self) {
        for props in self.active_rules.values_mut() {
            for vals in props.values_mut() {
                vals.clear();
            }
        }
    }

    /// Применяет глобальную видимость типов потоков и активные правила фильтра к дереву файлов.
    pub fn apply_to_tree(
        &self,
        files: &mut [ExtractorTreeNode],
        flags: ExtractionFlags,
        target_category: Option<&str>,
    ) {
        let target_canonical = target_category.and_then(canonical_category);

        for file_node in files {
            for track_node in &mut file_node.children {
                track_node.is_visible = is_track_type_visible(&track_node.track_type, flags);

                if track_node.track_type.is_empty() || !track_node.is_visible {
                    continue;
                }

                if let Some(target) = target_canonical
                    && !track_node.track_type.eq_ignore_ascii_case(target)
                {
                    continue;
                }

                let is_matched =
                    self.has_any_active_rule(&track_node.track_type) && self.matches(track_node);
                track_node.check_state = Some(is_matched);
            }

            file_node.refresh_check_state();
        }
    }

    /// Собирает доступные значения свойств (`Language`, `Codec`, `Title`) по всем узлам файлов.
    #[must_use]
    pub fn collect_available_options(files: &[ExtractorTreeNode]) -> FilterRuleMap {
        let mut available = create_category_map();
        for file_node in files {
            for track_node in &file_node.children {
                let Some(cat_key) = canonical_category(&track_node.track_type) else {
                    continue;
                };
                if let Some(buckets) = available.get_mut(cat_key) {
                    collect_track_options(track_node, buckets);
                }
            }
        }
        available
    }
}

/// Собирает уникальные значения языка, кодека и заголовка одной дорожки.
pub fn collect_track_options(
    track_node: &ExtractorTreeNode,
    buckets: &mut BTreeMap<String, BTreeMap<String, String>>,
) {
    let lang = normalize_language(&track_node.language);
    if let Some(map) = buckets.get_mut("Language") {
        map.insert(lang.to_lowercase(), lang);
    }

    if !track_node.codec.trim().is_empty()
        && let Some(map) = buckets.get_mut("Codec")
    {
        let upper = track_node.codec.trim().to_uppercase();
        map.insert(upper.to_lowercase(), upper);
    }

    if !track_node.track_title.trim().is_empty()
        && let Some(map) = buckets.get_mut("Title")
    {
        map.insert(
            track_node.track_title.to_lowercase(),
            track_node.track_title.clone(),
        );
    }
}

fn create_category_map() -> FilterRuleMap {
    let mut map = BTreeMap::new();
    for &cat in CATEGORIES {
        let mut props = BTreeMap::new();
        for &prop in PROPERTIES {
            props.insert(prop.to_string(), BTreeMap::new());
        }
        map.insert(cat.to_string(), props);
    }
    map
}

fn canonical_category(track_type: &str) -> Option<&'static str> {
    CATEGORIES
        .iter()
        .copied()
        .find(|cat| cat.eq_ignore_ascii_case(track_type.trim()))
}

fn canonical_property(filter_property: &str) -> Option<&'static str> {
    PROPERTIES
        .iter()
        .copied()
        .find(|prop| prop.eq_ignore_ascii_case(filter_property.trim()))
}

fn is_track_type_visible(track_type: &str, flags: ExtractionFlags) -> bool {
    if track_type.eq_ignore_ascii_case("video") {
        flags.extract_video
    } else if track_type.eq_ignore_ascii_case("audio") {
        flags.extract_audio
    } else if track_type.eq_ignore_ascii_case("subtitle") {
        flags.extract_subtitles
    } else if track_type.eq_ignore_ascii_case("attachment") {
        flags.extract_fonts
    } else {
        true
    }
}
