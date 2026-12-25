use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub theme: ThemeSettings,
    pub header: DdHeader,
    pub footer: DdFooter,
    pub pages: Vec<Page>,
    /// Persisted export output directory, relative to the site JSON file.
    /// `None` triggers a first-time prompt; user-confirmed value is written back.
    #[serde(default)]
    pub export_dir: Option<String>,
    /// Origin used for canonical URLs, Open Graph, and sitemap `<loc>`.
    /// Example: `https://example.com`. Empty/None skips absolute URL generation.
    #[serde(default)]
    pub base_url: Option<String>,
    /// `<html lang>` value. Defaults to `en` for legacy JSON.
    #[serde(default = "default_lang")]
    pub lang: String,
    /// GA4 measurement id (`G-` plus letters and digits). Empty omits the consent tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ga_measurement_id: Option<String>,
    /// Person name written on Article and BlogPosting pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    /// Person `url` on Article and BlogPosting pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_url: Option<String>,
    /// Person `@id` on Article and BlogPosting pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<String>,
    /// Publisher `@id`. When set, Article and BlogPosting pages reference it
    /// instead of emitting a new Organization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher_id: Option<String>,
    /// When true, non-home pages export to `{slug}/index.html` (pretty URLs).
    /// Nested slugs like `blog/entry` always create folders.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pretty_urls: bool,
    /// Share image used when a page has no OG image and no hero image.
    #[serde(
        default = "default_og_image_path",
        skip_serializing_if = "is_default_og_image_path"
    )]
    pub default_og_image: String,
    /// Alt text used when a page and its hero leave the share-image alt empty.
    #[serde(
        default = "default_og_image_alt_text",
        skip_serializing_if = "is_default_og_image_alt"
    )]
    pub default_og_image_alt: String,
    /// Pixel width used when the share image file cannot be read and the page has no width.
    #[serde(
        default = "default_og_image_width",
        skip_serializing_if = "is_default_og_image_width"
    )]
    pub default_og_image_width: u32,
    /// Pixel height used when the share image file cannot be read and the page has no height.
    #[serde(
        default = "default_og_image_height",
        skip_serializing_if = "is_default_og_image_height"
    )]
    pub default_og_image_height: u32,
    /// `twitter:card` when a page does not override it.
    #[serde(
        default = "default_twitter_card",
        skip_serializing_if = "is_default_twitter_card"
    )]
    pub default_twitter_card: TwitterCard,
    /// Sections saved so a page can insert an independent copy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section_library: Vec<SavedSection>,
}

/// A section snapshot. Inserting it clones the section onto a page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSection {
    pub name: String,
    pub section: DdSection,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn default_lang() -> String {
    "en".to_string()
}

/// Path stored for the site share image when a page has nothing of its own.
pub const DEFAULT_OG_IMAGE: &str = "/assets/images/og-default.png";
/// Sentence used when no page, hero, or site alt is set.
pub const DEFAULT_OG_IMAGE_ALT: &str = "Preview of this website.";
pub const DEFAULT_OG_IMAGE_WIDTH: u32 = 1200;
pub const DEFAULT_OG_IMAGE_HEIGHT: u32 = 630;

fn default_og_image_path() -> String {
    DEFAULT_OG_IMAGE.to_string()
}

fn is_default_og_image_path(value: &str) -> bool {
    value.trim().is_empty() || value.trim() == DEFAULT_OG_IMAGE
}

fn default_og_image_alt_text() -> String {
    DEFAULT_OG_IMAGE_ALT.to_string()
}

fn is_default_og_image_alt(value: &str) -> bool {
    value.trim().is_empty() || value.trim() == DEFAULT_OG_IMAGE_ALT
}

fn default_og_image_width() -> u32 {
    DEFAULT_OG_IMAGE_WIDTH
}

fn is_default_og_image_width(value: &u32) -> bool {
    *value == DEFAULT_OG_IMAGE_WIDTH
}

fn default_og_image_height() -> u32 {
    DEFAULT_OG_IMAGE_HEIGHT
}

fn is_default_og_image_height(value: &u32) -> bool {
    *value == DEFAULT_OG_IMAGE_HEIGHT
}

fn default_twitter_card() -> TwitterCard {
    TwitterCard::SummaryLargeImage
}

fn is_default_twitter_card(value: &TwitterCard) -> bool {
    *value == TwitterCard::SummaryLargeImage
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// First hero whose resolved media is an image. Video and oEmbed do not count.
fn page_hero_image(page: &Page) -> Option<(String, String)> {
    for node in &page.nodes {
        let PageNode::Hero(hero) = node else {
            continue;
        };
        let Media::Image { url, alt } = hero.resolved_media() else {
            continue;
        };
        let url = url.trim();
        if url.is_empty() {
            continue;
        }
        return Some((url.to_string(), alt.trim().to_string()));
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeSettings {
    pub primary_color: String,
    pub secondary_color: String,
    pub tertiary_color: String,
    pub support_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub id: String,
    pub slug: String,
    #[serde(default)]
    pub slug_locked: bool,
    pub head: DdHead,
    pub nodes: Vec<PageNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "node_type", rename_all = "snake_case")]
pub enum PageNode {
    Hero(DdHero),
    Section(DdSection),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdHero {
    pub parent_image_url: String,
    pub parent_image_alt: Option<String>,
    pub parent_class: Option<HeroImageClass>,
    #[serde(default, alias = "parent_data_aos")]
    pub sal: Option<SalAnimation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_custom_css: Option<String>,
    pub parent_title: String,
    pub parent_subtitle: String,
    pub parent_copy: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DdLink>,
    /// Legacy hero slot 1. Used when `links` is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_1_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_1_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_1_target: Option<CtaTarget>,
    /// Legacy hero slot 2. Used when `links` is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_2_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_2_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_2_target: Option<CtaTarget>,
    pub parent_image_mobile: Option<String>,
    pub parent_image_tablet: Option<String>,
    pub parent_image_desktop: Option<String>,
    pub parent_image_class: Option<HeroImageClass>,
    #[serde(default, skip_serializing_if = "Media::is_none")]
    pub media: Media,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<HeroOverlay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_position: Option<HeroCopyPosition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aria_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdSection {
    pub id: String,
    #[serde(default)]
    pub section_title: Option<String>,
    pub section_class: Option<SectionClass>,
    pub item_box_class: Option<SectionItemBoxClass>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bg: Option<SectionBg>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<SectionPadding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_css: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aria_label: Option<String>,
    #[serde(default = "default_section_sal")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    #[serde(default)]
    pub columns: Vec<SectionColumn>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionColumn {
    pub id: String,
    pub width_class: String,
    pub components: Vec<SectionComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "component_type", rename_all = "snake_case")]
pub enum SectionComponent {
    Alternating(DdAlternating),
    Card(DdCard),
    Cta(DdCta),
    Filmstrip(DdFilmstrip),
    Milestones(DdMilestones),
    Slider(DdSlider),
    Modal(DdModal),
    Banner(DdBanner),
    Accordion(DdAccordion),
    Blockquote(DdBlockquote),
    Alert(DdAlert),
    Image(DdImage),
    RichText(DdRichText),
    Navigation(DdNavigation),
    HeaderSearch(DdHeaderSearch),
    HeaderMenu(DdHeaderMenu),
    Spacer(DdSpacer),
    Tabs(DdTabs),
    Timeline(DdTimeline),
    DataTable(DdDataTable),
    SearchResults(DdSearchResults),
    Headline(DdHeadline),
    Oembed(DdOembed),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdAlternating {
    #[serde(default = "default_alternating_parent_type")]
    pub parent_type: AlternatingType,
    #[serde(default = "default_alternating_parent_class")]
    pub parent_class: String,
    #[serde(default = "default_alternating_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub items: Vec<AlternatingItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlternatingItem {
    pub child_image_url: String,
    pub child_image_alt: String,
    pub child_title: String,
    #[serde(default)]
    pub child_subtitle: String,
    pub child_copy: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DdLink>,
    #[serde(default, skip_serializing_if = "Media::is_none")]
    pub media: Media,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdCard {
    #[serde(default = "default_card_parent_type")]
    pub parent_type: CardType,
    #[serde(default = "default_card_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    #[serde(default = "default_card_parent_width")]
    pub parent_width: String,
    pub items: Vec<CardItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardItem {
    pub child_image_url: String,
    pub child_image_alt: String,
    pub child_title: String,
    pub child_subtitle: String,
    pub child_copy: String,
    pub child_link_url: Option<String>,
    pub child_link_target: Option<CardLinkTarget>,
    pub child_link_label: Option<String>,
    #[serde(default)]
    pub child_link_style: ButtonStyle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdBanner {
    #[serde(default = "default_banner_parent_class")]
    pub parent_class: BannerClass,
    #[serde(default = "default_banner_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_image_url: String,
    pub parent_image_alt: String,
    #[serde(default, skip_serializing_if = "Media::is_none")]
    pub media: Media,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdCta {
    #[serde(default = "default_cta_parent_class")]
    pub parent_class: CtaClass,
    pub parent_image_url: String,
    pub parent_image_alt: String,
    #[serde(default = "default_cta_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_title: String,
    pub parent_subtitle: String,
    pub parent_copy: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DdLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_link_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_link_target: Option<CardLinkTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_link_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdFilmstrip {
    #[serde(default = "default_filmstrip_parent_type")]
    pub parent_type: FilmstripType,
    #[serde(default = "default_filmstrip_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub items: Vec<FilmstripItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilmstripItem {
    pub child_image_url: String,
    pub child_image_alt: String,
    pub child_title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdMilestones {
    #[serde(default = "default_milestones_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    #[serde(default = "default_milestones_parent_width")]
    pub parent_width: String,
    pub items: Vec<MilestonesItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MilestonesItem {
    pub child_percentage: String,
    pub child_title: String,
    pub child_subtitle: String,
    pub child_copy: String,
    pub child_link_url: Option<String>,
    pub child_link_target: Option<CardLinkTarget>,
    pub child_link_label: Option<String>,
    #[serde(default)]
    pub child_link_style: ButtonStyle,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdModal {
    pub parent_title: String,
    pub parent_copy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdSlider {
    #[serde(default)]
    pub parent_title: String,
    pub items: Vec<SliderItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SliderItem {
    pub child_title: String,
    pub child_copy: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<DdLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_link_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_link_target: Option<CardLinkTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_link_label: Option<String>,
    pub child_image_url: String,
    pub child_image_alt: String,
    #[serde(default, skip_serializing_if = "Media::is_none")]
    pub media: Media,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdAccordion {
    #[serde(default = "default_accordion_parent_type")]
    pub parent_type: AccordionType,
    #[serde(default = "default_accordion_parent_class")]
    pub parent_class: AccordionClass,
    #[serde(default = "default_accordion_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    #[serde(default = "default_accordion_parent_group_name")]
    pub parent_group_name: String,
    pub items: Vec<AccordionItem>,
    pub multiple: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccordionItem {
    pub child_title: String,
    pub child_copy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdAlert {
    #[serde(default = "default_alert_parent_type")]
    pub parent_type: AlertType,
    #[serde(default = "default_alert_parent_class")]
    pub parent_class: AlertClass,
    #[serde(default = "default_alert_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_title: Option<String>,
    pub parent_copy: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpacerSize {
    #[serde(rename = "-sm")]
    Sm,
    #[serde(rename = "-md")]
    Md,
    #[serde(rename = "-lg")]
    Lg,
    #[serde(rename = "-xl")]
    Xl,
    #[serde(rename = "-xxl")]
    Xxl,
    #[serde(rename = "-xxxl")]
    Xxxl,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdSpacer {
    #[serde(default = "default_spacer_size")]
    pub size: SpacerSize,
    #[serde(default)]
    pub divider: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabsOrientation {
    #[serde(rename = "-horizontal")]
    Horizontal,
    #[serde(rename = "-vertical")]
    Vertical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdTabs {
    pub parent_id: String,
    #[serde(default = "default_tabs_orientation")]
    pub parent_class: TabsOrientation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aria_label: Option<String>,
    #[serde(default = "default_tabs_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub items: Vec<TabsItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabsItem {
    pub child_title: String,
    pub child_copy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdTimeline {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aria_label: Option<String>,
    #[serde(default = "default_timeline_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub items: Vec<TimelineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineItem {
    pub child_year: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_datetime: Option<String>,
    pub child_title: String,
    #[serde(default = "default_heading_level")]
    pub heading_level: u8,
    pub child_copy: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_image_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub child_image_alt: Option<String>,
}

pub const DATA_TABLE_MAX_COLUMNS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DataTableAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DataTableCellType {
    #[default]
    Text,
    Badge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DataTableBadge {
    #[serde(rename = "-critical")]
    Critical,
    #[serde(rename = "-warning")]
    Warning,
    #[default]
    #[serde(rename = "-info")]
    Info,
    #[serde(rename = "-pass")]
    Pass,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataTableColumn {
    pub label: String,
    #[serde(default)]
    pub align: DataTableAlign,
    #[serde(default)]
    pub sortable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DataTableCell {
    #[serde(rename = "type", default)]
    pub kind: DataTableCellType,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub badge: DataTableBadge,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DataTableRow {
    #[serde(default)]
    pub cells: Vec<DataTableCell>,
}

impl DataTableRow {
    pub fn pad_to(&mut self, n: usize) {
        let n = n.min(DATA_TABLE_MAX_COLUMNS);
        if self.cells.len() > n {
            self.cells.truncate(n);
        }
        while self.cells.len() < n {
            self.cells.push(DataTableCell::default());
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdDataTable {
    pub caption: String,
    #[serde(default)]
    pub dense: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scroll_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_message: Option<String>,
    pub columns: Vec<DataTableColumn>,
    #[serde(default)]
    pub rows: Vec<DataTableRow>,
}

impl DdDataTable {
    pub fn pad_rows_to_columns(&mut self) {
        let n = self.columns.len().min(DATA_TABLE_MAX_COLUMNS);
        for row in &mut self.rows {
            row.pad_to(n);
        }
    }

    pub fn seed() -> Self {
        Self {
            caption: "Data table".to_string(),
            dense: false,
            scroll_label: None,
            empty_message: None,
            columns: vec![
                DataTableColumn {
                    label: "ID".to_string(),
                    align: DataTableAlign::Start,
                    sortable: false,
                },
                DataTableColumn {
                    label: "Status".to_string(),
                    align: DataTableAlign::Start,
                    sortable: false,
                },
            ],
            rows: vec![DataTableRow {
                cells: vec![
                    DataTableCell {
                        kind: DataTableCellType::Text,
                        text: "ROW-001".to_string(),
                        badge: DataTableBadge::Info,
                    },
                    DataTableCell {
                        kind: DataTableCellType::Badge,
                        text: "Info".to_string(),
                        badge: DataTableBadge::Info,
                    },
                ],
            }],
        }
    }

    pub fn new_row(&self) -> DataTableRow {
        let n = self.columns.len().clamp(1, DATA_TABLE_MAX_COLUMNS);
        let next = self.rows.len() + 1;
        let mut cells = Vec::with_capacity(n);
        for i in 0..n {
            cells.push(if i == 0 {
                DataTableCell {
                    kind: DataTableCellType::Text,
                    text: format!("ROW-{next:03}"),
                    badge: DataTableBadge::Info,
                }
            } else {
                DataTableCell::default()
            });
        }
        DataTableRow { cells }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdBlockquote {
    #[serde(default = "default_blockquote_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_image_url: String,
    pub parent_image_alt: String,
    pub parent_name: String,
    pub parent_role: String,
    pub parent_copy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdImage {
    #[serde(default = "default_image_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_image_url: String,
    #[serde(default)]
    pub parent_image_url_dark: Option<String>,
    pub parent_image_alt: String,
    pub parent_link_url: Option<String>,
    pub parent_link_target: Option<CardLinkTarget>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdRichText {
    #[serde(default)]
    pub parent_class: Option<String>,
    #[serde(default = "default_rich_text_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub parent_copy: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdNavigation {
    #[serde(default = "default_navigation_parent_type")]
    pub parent_type: NavigationType,
    #[serde(default = "default_navigation_parent_class")]
    pub parent_class: NavigationClass,
    #[serde(default = "default_navigation_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
    pub items: Vec<NavigationItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigationItem {
    #[serde(default = "default_navigation_child_kind")]
    pub child_kind: NavigationKind,
    pub child_link_label: String,
    pub child_link_url: Option<String>,
    pub child_link_target: Option<CardLinkTarget>,
    pub child_link_css: Option<String>,
    #[serde(default)]
    pub items: Vec<NavigationItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdHeaderSearch {
    #[serde(default = "default_header_search_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdHeaderMenu {
    #[serde(default = "default_header_menu_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HeadingLevel {
    #[default]
    #[serde(rename = "h2")]
    H2,
    #[serde(rename = "h3")]
    H3,
    #[serde(rename = "h4")]
    H4,
    #[serde(rename = "h5")]
    H5,
    #[serde(rename = "h6")]
    H6,
}

impl HeadingLevel {
    pub fn tag(self) -> &'static str {
        match self {
            Self::H2 => "h2",
            Self::H3 => "h3",
            Self::H4 => "h4",
            Self::H5 => "h5",
            Self::H6 => "h6",
        }
    }

    pub fn level(self) -> u8 {
        match self {
            Self::H2 => 2,
            Self::H3 => 3,
            Self::H4 => 4,
            Self::H5 => 5,
            Self::H6 => 6,
        }
    }
}

/// YouTube or Vimeo player. The iframe is the only child of `.dd-oembed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdOembed {
    pub url: String,
}

/// Page-section heading. The heading element is the root; text is plain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdHeadline {
    pub text: String,
    #[serde(default)]
    pub heading_level: HeadingLevel,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_css: Option<String>,
    #[serde(default = "default_headline_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdSearchResults {
    #[serde(default = "default_search_results_sal", alias = "parent_data_aos")]
    pub sal: SalAnimation,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_duration: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sal_delay: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdHeader {
    pub id: String,
    pub custom_css: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cta_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cta_url: Option<String>,
    /// Thin site-wide notice above `.dd-header__top`. Separate from optional `alert`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner: Option<String>,
    #[serde(default)]
    pub alert: Option<DdAlert>,
    #[serde(default)]
    pub sections: Vec<DdSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdFooter {
    pub id: String,
    pub custom_css: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blurb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copyright: Option<String>,
    #[serde(default)]
    pub sections: Vec<DdSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdHead {
    /// TUI / Pages-panel label. Not the HTML `<title>` unless `meta_title` is empty.
    pub title: String,
    /// Document `<title>`. When empty/None, export falls back to `title`.
    #[serde(default)]
    pub meta_title: Option<String>,
    pub meta_description: Option<String>,
    pub canonical_url: Option<String>,
    #[serde(default = "default_head_robots")]
    pub robots: RobotsDirective,
    #[serde(default = "default_head_schema_type")]
    pub schema_type: SchemaType,
    /// `YYYY-MM-DD`. Required when `schema_type` is Article or BlogPosting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish_date: Option<String>,
    /// `YYYY-MM-DD`. Export uses `publish_date` when this is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_date: Option<String>,
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub og_image: Option<String>,
    /// Overrides the hero alt and the site default. Empty keeps the fallback live.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image_alt: Option<String>,
    /// Used only when the share image file cannot be read at export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image_width: Option<u32>,
    /// Used only when the share image file cannot be read at export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image_height: Option<u32>,
    /// Overrides the site Twitter card. Empty uses `Site::default_twitter_card`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twitter_card: Option<TwitterCard>,
}

impl DdHead {
    /// Value written to `<title>` (and OG/schema name fallbacks).
    pub fn html_title(&self) -> &str {
        self.meta_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.title.trim())
    }

    /// Updated date when it is a real day, otherwise the publish date.
    pub fn dated_lastmod(&self) -> Option<String> {
        self.modified_date
            .as_deref()
            .and_then(parse_calendar_date)
            .or_else(|| self.publish_date.as_deref().and_then(parse_calendar_date))
    }
}

fn default_alert_parent_type() -> AlertType {
    AlertType::Default
}

fn default_alert_parent_class() -> AlertClass {
    AlertClass::Default
}

fn default_alert_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_spacer_size() -> SpacerSize {
    SpacerSize::Md
}

fn default_tabs_orientation() -> TabsOrientation {
    TabsOrientation::Horizontal
}

fn default_tabs_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_timeline_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_heading_level() -> u8 {
    3
}

fn default_accordion_parent_group_name() -> String {
    "group1".to_string()
}

fn default_accordion_parent_type() -> AccordionType {
    AccordionType::Default
}

fn default_accordion_parent_class() -> AccordionClass {
    AccordionClass::Primary
}

fn default_accordion_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_alternating_parent_type() -> AlternatingType {
    AlternatingType::Default
}

fn default_alternating_parent_class() -> String {
    "-default".to_string()
}

fn default_alternating_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_card_parent_type() -> CardType {
    CardType::Default
}

fn default_card_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_section_sal() -> SalAnimation {
    SalAnimation::NoAnimation
}

fn default_card_parent_width() -> String {
    "dd-u-1-1 dd-u-md-12-24 dd-u-lg-8-24".to_string()
}

fn default_banner_parent_class() -> BannerClass {
    BannerClass::BgCenterCenter
}

fn default_banner_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_cta_parent_class() -> CtaClass {
    CtaClass::TopLeft
}

fn default_cta_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_filmstrip_parent_type() -> FilmstripType {
    FilmstripType::Default
}

fn default_filmstrip_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_milestones_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_milestones_parent_width() -> String {
    "dd-u-1-1 dd-u-md-12-24".to_string()
}

fn default_blockquote_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_image_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_rich_text_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_navigation_parent_type() -> NavigationType {
    NavigationType::HeaderNav
}

fn default_navigation_parent_class() -> NavigationClass {
    NavigationClass::MainMenu
}

fn default_navigation_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_navigation_child_kind() -> NavigationKind {
    NavigationKind::Link
}

fn default_header_search_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_header_menu_sal() -> SalAnimation {
    SalAnimation::Fade
}

fn default_search_results_sal() -> SalAnimation {
    SalAnimation::NoAnimation
}

fn default_headline_sal() -> SalAnimation {
    SalAnimation::NoAnimation
}

fn default_head_robots() -> RobotsDirective {
    RobotsDirective::IndexFollow
}

fn default_head_schema_type() -> SchemaType {
    SchemaType::WebPage
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CtaTarget {
    #[serde(rename = "_self")]
    SelfTarget,
    #[serde(rename = "_blank")]
    Blank,
    #[serde(rename = "_parent")]
    Parent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroImageClass {
    #[serde(rename = "-contained")]
    Contained,
    #[serde(rename = "-contained-md")]
    ContainedMd,
    #[serde(rename = "-contained-lg")]
    ContainedLg,
    #[serde(rename = "-contained-xl")]
    ContainedXl,
    #[serde(rename = "-contained-xxl")]
    ContainedXxl,
    #[serde(rename = "-full-full")]
    FullFull,
    #[serde(rename = "-full-contained")]
    FullContained,
    #[serde(rename = "-full-contained-md")]
    FullContainedMd,
    #[serde(rename = "-full-contained-lg")]
    FullContainedLg,
    #[serde(rename = "-full-contained-xl")]
    FullContainedXl,
    #[serde(rename = "-full-contained-xxl")]
    FullContainedXxl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroOverlay {
    #[serde(rename = "-overlay-light")]
    Light,
    #[serde(rename = "-overlay-dark")]
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroCopyPosition {
    #[serde(rename = "-left")]
    Left,
    #[serde(rename = "-center")]
    Center,
    #[serde(rename = "-right")]
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SalAnimation {
    #[serde(rename = "no-animation")]
    NoAnimation,
    #[serde(rename = "fade", alias = "fade-in")]
    Fade,
    #[serde(rename = "slide-up", alias = "fade-up")]
    SlideUp,
    #[serde(rename = "slide-down", alias = "fade-down")]
    SlideDown,
    #[serde(rename = "slide-left", alias = "fade-left")]
    SlideLeft,
    #[serde(rename = "slide-right", alias = "fade-right")]
    SlideRight,
    #[serde(rename = "zoom-in", alias = "zoom-in-up", alias = "zoom-in-down")]
    ZoomIn,
    #[serde(rename = "zoom-out")]
    ZoomOut,
    #[serde(rename = "flip-up")]
    FlipUp,
    #[serde(rename = "flip-down")]
    FlipDown,
    #[serde(rename = "flip-left")]
    FlipLeft,
    #[serde(rename = "flip-right")]
    FlipRight,
}

impl SalAnimation {
    pub fn is_animated(self) -> bool {
        !matches!(self, SalAnimation::NoAnimation)
    }
}

/// CSS honors `data-sal-duration` at 200–2000 ms in 50 ms steps.
pub fn is_valid_sal_duration(ms: u16) -> bool {
    (200..=2000).contains(&ms) && ms % 50 == 0
}

/// CSS honors `data-sal-delay` at 0–1000 ms in 50 ms steps.
pub fn is_valid_sal_delay(ms: u16) -> bool {
    ms <= 1000 && ms % 50 == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionClass {
    #[serde(rename = "-full-full")]
    FullFull,
    #[serde(rename = "-full-contained")]
    FullContained,
    #[serde(rename = "-full-xxl")]
    FullXxl,
    #[serde(rename = "-full-xl")]
    FullXl,
    #[serde(rename = "-full-lg")]
    FullLg,
    #[serde(rename = "-full-md")]
    FullMd,
    #[serde(rename = "-xxl")]
    Xxl,
    #[serde(rename = "-xl")]
    Xl,
    #[serde(rename = "-lg")]
    Lg,
    #[serde(rename = "-md")]
    Md,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionBg {
    #[serde(rename = "-bg-muted")]
    Muted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionPadding {
    #[serde(rename = "-no-padding")]
    NoPadding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SectionItemBoxClass {
    #[serde(rename = "no-box")]
    NoBox,
    #[serde(rename = "l-box")]
    LBox,
    #[serde(rename = "ll-box")]
    LlBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlternatingType {
    #[serde(rename = "-default")]
    Default,
    #[serde(rename = "-reverse")]
    Reverse,
    #[serde(rename = "-no-alternate")]
    NoAlternate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardType {
    #[serde(rename = "-default")]
    Default,
    #[serde(rename = "-horizontal")]
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardLinkTarget {
    #[serde(rename = "_self")]
    SelfTarget,
    #[serde(rename = "_blank")]
    Blank,
}

impl Default for CardLinkTarget {
    fn default() -> Self {
        Self::SelfTarget
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ButtonStyle {
    #[default]
    #[serde(rename = "-primary")]
    Primary,
    #[serde(rename = "-secondary")]
    Secondary,
    #[serde(rename = "-tertiary")]
    Tertiary,
    #[serde(rename = "-ghost")]
    Ghost,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DdLink {
    pub url: String,
    pub label: String,
    #[serde(default)]
    pub target: CardLinkTarget,
    #[serde(default)]
    pub style: ButtonStyle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Media {
    #[default]
    None,
    Image {
        url: String,
        #[serde(default)]
        alt: String,
    },
    Oembed {
        url: String,
    },
    LocalVideo {
        lg_mp4: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sm_mp4: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poster: Option<String>,
        #[serde(default)]
        name: String,
        #[serde(default, rename = "loop")]
        loop_playback: bool,
        #[serde(default)]
        autoplay: bool,
    },
}

impl Media {
    pub fn is_none(&self) -> bool {
        matches!(self, Media::None)
    }

    pub fn from_legacy_image(url: &str, alt: &str) -> Self {
        let url = url.trim();
        if url.is_empty() {
            Media::None
        } else {
            Media::Image {
                url: url.to_string(),
                alt: alt.trim().to_string(),
            }
        }
    }

    pub fn kind_str(&self) -> &'static str {
        match self {
            Media::None => "none",
            Media::Image { .. } => "image",
            Media::Oembed { .. } => "oembed",
            Media::LocalVideo { .. } => "local-video",
        }
    }

    pub fn local_asset_urls(&self) -> Vec<String> {
        match self {
            Media::None | Media::Oembed { .. } => Vec::new(),
            Media::Image { url, .. } => vec![url.clone()],
            Media::LocalVideo {
                lg_mp4,
                sm_mp4,
                poster,
                ..
            } => {
                let mut v = vec![lg_mp4.clone()];
                if let Some(s) = sm_mp4 {
                    v.push(s.clone());
                }
                if let Some(p) = poster {
                    v.push(p.clone());
                }
                v
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OembedProvider {
    Youtube { id: String },
    Vimeo { id: String },
}

/// Parse a YouTube or Vimeo watch/share URL into a provider + id.
pub fn parse_oembed_url(raw: &str) -> Option<OembedProvider> {
    let url = raw.trim();
    if url.is_empty() {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains("youtu") {
        youtube_id(url).map(|id| OembedProvider::Youtube { id })
    } else if lower.contains("vimeo.com") {
        vimeo_id(url).map(|id| OembedProvider::Vimeo { id })
    } else {
        None
    }
}

fn youtube_id(url: &str) -> Option<String> {
    // youtu.be/ID, youtube.com/watch?v=ID, /embed/ID, /shorts/ID
    let after = |needle: &str| {
        url.split(needle)
            .nth(1)
            .map(|rest| {
                rest.split(|c| c == '&' || c == '?' || c == '#' || c == '/')
                    .next()
                    .unwrap_or("")
            })
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
    };
    let id = after("youtu.be/")
        .or_else(|| after("youtube.com/embed/"))
        .or_else(|| after("youtube-nocookie.com/embed/"))
        .or_else(|| after("youtube.com/shorts/"))
        .or_else(|| after("youtube.com/watch?v="))
        .or_else(|| after("youtube.com/watch?si=").and_then(|_| after("v=")))
        .or_else(|| after("v="))?;
    is_youtube_video_id(&id).then_some(id)
}

/// YouTube video ids are 11 characters from this alphabet. Anything else is
/// not interpolated into an iframe `src`.
fn is_youtube_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn vimeo_id(url: &str) -> Option<String> {
    let rest = url.split("vimeo.com/").nth(1)?;
    let id = rest
        .split(|c: char| !c.is_ascii_digit())
        .find(|s| !s.is_empty())?;
    Some(id.to_string())
}

impl DdLink {
    pub fn from_parts(
        url: Option<&str>,
        label: Option<&str>,
        target: CardLinkTarget,
        style: ButtonStyle,
    ) -> Option<Self> {
        let url = url.map(str::trim).filter(|s| !s.is_empty())?.to_string();
        let label = label.map(str::trim).filter(|s| !s.is_empty())?.to_string();
        Some(Self {
            url,
            label,
            target,
            style,
        })
    }
}

pub fn cta_target_to_link_target(target: Option<CtaTarget>) -> CardLinkTarget {
    match target {
        Some(CtaTarget::Blank) => CardLinkTarget::Blank,
        Some(CtaTarget::SelfTarget | CtaTarget::Parent) | None => CardLinkTarget::SelfTarget,
    }
}

impl DdHero {
    pub fn resolved_links(&self) -> Vec<DdLink> {
        if !self.links.is_empty() {
            return self.links.clone();
        }
        [
            DdLink::from_parts(
                self.link_1_url.as_deref(),
                self.link_1_label.as_deref(),
                cta_target_to_link_target(self.link_1_target),
                ButtonStyle::Primary,
            ),
            DdLink::from_parts(
                self.link_2_url.as_deref(),
                self.link_2_label.as_deref(),
                cta_target_to_link_target(self.link_2_target),
                ButtonStyle::Ghost,
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

impl DdHero {
    pub fn resolved_media(&self) -> Media {
        if !self.media.is_none() {
            return self.media.clone();
        }
        Media::from_legacy_image(
            &self.parent_image_url,
            self.parent_image_alt.as_deref().unwrap_or(""),
        )
    }
}

impl DdBanner {
    pub fn resolved_media(&self) -> Media {
        if !self.media.is_none() {
            return self.media.clone();
        }
        Media::from_legacy_image(&self.parent_image_url, &self.parent_image_alt)
    }
}

impl AlternatingItem {
    pub fn resolved_media(&self) -> Media {
        if !self.media.is_none() {
            return self.media.clone();
        }
        Media::from_legacy_image(&self.child_image_url, &self.child_image_alt)
    }
}

impl SliderItem {
    pub fn resolved_media(&self) -> Media {
        if !self.media.is_none() {
            return self.media.clone();
        }
        Media::from_legacy_image(&self.child_image_url, &self.child_image_alt)
    }
}

impl DdCta {
    pub fn resolved_links(&self) -> Vec<DdLink> {
        if !self.links.is_empty() {
            return self.links.clone();
        }
        DdLink::from_parts(
            self.parent_link_url.as_deref(),
            self.parent_link_label.as_deref(),
            self.parent_link_target.unwrap_or_default(),
            ButtonStyle::Primary,
        )
        .into_iter()
        .collect()
    }
}

impl SliderItem {
    pub fn resolved_links(&self) -> Vec<DdLink> {
        if !self.links.is_empty() {
            return self.links.clone();
        }
        DdLink::from_parts(
            self.child_link_url.as_deref(),
            self.child_link_label.as_deref(),
            self.child_link_target.unwrap_or_default(),
            ButtonStyle::Primary,
        )
        .into_iter()
        .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BannerClass {
    #[serde(rename = "-bg-top-left")]
    BgTopLeft,
    #[serde(rename = "-bg-top-center")]
    BgTopCenter,
    #[serde(rename = "-bg-top-right")]
    BgTopRight,
    #[serde(rename = "-bg-center-left")]
    BgCenterLeft,
    #[serde(rename = "-bg-center-center")]
    BgCenterCenter,
    #[serde(rename = "-bg-center-right")]
    BgCenterRight,
    #[serde(rename = "-bg-bottom-left")]
    BgBottomLeft,
    #[serde(rename = "-bg-bottom-center")]
    BgBottomCenter,
    #[serde(rename = "-bg-bottom-right")]
    BgBottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CtaClass {
    #[serde(rename = "-top-left")]
    TopLeft,
    #[serde(rename = "-top-center")]
    TopCenter,
    #[serde(rename = "-top-right")]
    TopRight,
    #[serde(rename = "-center-left")]
    CenterLeft,
    #[serde(rename = "-center-center")]
    CenterCenter,
    #[serde(rename = "-center-right")]
    CenterRight,
    #[serde(rename = "-bottom-left")]
    BottomLeft,
    #[serde(rename = "-bottom-center")]
    BottomCenter,
    #[serde(rename = "-bottom-right")]
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilmstripType {
    #[serde(rename = "-default")]
    Default,
    #[serde(rename = "-reverse")]
    Reverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccordionType {
    #[serde(rename = "-default")]
    Default,
    #[serde(rename = "-faq")]
    Faq,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccordionClass {
    #[serde(rename = "-borderless")]
    Borderless,
    #[serde(rename = "-compact")]
    Compact,
    #[serde(rename = "-primary")]
    Primary,
    #[serde(rename = "-secondary")]
    Secondary,
    #[serde(rename = "-tertiary")]
    Tertiary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertType {
    #[serde(rename = "-default")]
    Default,
    #[serde(rename = "-info")]
    Info,
    #[serde(rename = "-warning")]
    Warning,
    #[serde(rename = "-error")]
    Error,
    #[serde(rename = "-success")]
    Success,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AlertClass {
    #[serde(rename = "-default")]
    Default,
    #[serde(rename = "-compact")]
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavigationKind {
    #[serde(rename = "link")]
    Link,
    #[serde(rename = "button")]
    Button,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavigationType {
    #[serde(rename = "dd-header__navigation")]
    HeaderNav,
    #[serde(rename = "dd-footer__navigation")]
    FooterNav,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NavigationClass {
    #[serde(rename = "-main-menu")]
    MainMenu,
    #[serde(rename = "-menu-secondary")]
    MenuSecondary,
    #[serde(rename = "-menu-tertiary")]
    MenuTertiary,
    #[serde(rename = "-footer-menu")]
    FooterMenu,
    #[serde(rename = "-footer-menu-secondary")]
    FooterMenuSecondary,
    #[serde(rename = "-footer-menu-tertiary")]
    FooterMenuTertiary,
    #[serde(rename = "-social-menu")]
    SocialMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RobotsDirective {
    #[serde(rename = "index, follow")]
    IndexFollow,
    #[serde(rename = "noindex, follow")]
    NoindexFollow,
    #[serde(rename = "index, nofollow")]
    IndexNofollow,
    #[serde(rename = "noindex, nofollow")]
    NoindexNofollow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TwitterCard {
    #[serde(rename = "summary")]
    Summary,
    #[serde(rename = "summary_large_image")]
    SummaryLargeImage,
}

impl TwitterCard {
    pub fn as_str(self) -> &'static str {
        match self {
            TwitterCard::Summary => "summary",
            TwitterCard::SummaryLargeImage => "summary_large_image",
        }
    }
}

/// Stored share-image URL and alt before export turns the URL absolute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareImageSource {
    pub url: String,
    pub alt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SchemaType {
    WebPage,
    Article,
    BlogPosting,
    AboutPage,
    ContactPage,
    CollectionPage,
    Organization,
    LocalBusiness,
    Product,
    Service,
}

impl SchemaType {
    pub const ALL: [SchemaType; 10] = [
        SchemaType::WebPage,
        SchemaType::Article,
        SchemaType::BlogPosting,
        SchemaType::AboutPage,
        SchemaType::ContactPage,
        SchemaType::CollectionPage,
        SchemaType::Organization,
        SchemaType::LocalBusiness,
        SchemaType::Product,
        SchemaType::Service,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            SchemaType::WebPage => "WebPage",
            SchemaType::Article => "Article",
            SchemaType::BlogPosting => "BlogPosting",
            SchemaType::AboutPage => "AboutPage",
            SchemaType::ContactPage => "ContactPage",
            SchemaType::CollectionPage => "CollectionPage",
            SchemaType::Organization => "Organization",
            SchemaType::LocalBusiness => "LocalBusiness",
            SchemaType::Product => "Product",
            SchemaType::Service => "Service",
        }
    }

    pub fn from_label(raw: &str) -> Self {
        let raw = raw.trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == raw)
            .unwrap_or(Self::WebPage)
    }

    /// Article and BlogPosting share publish and updated dates.
    pub const fn is_dated(self) -> bool {
        matches!(self, SchemaType::Article | SchemaType::BlogPosting)
    }
}

impl Site {
    pub fn effective_default_og_image(&self) -> String {
        let value = self.default_og_image.trim();
        if value.is_empty() {
            DEFAULT_OG_IMAGE.to_string()
        } else {
            value.to_string()
        }
    }

    pub fn effective_default_og_image_alt(&self) -> String {
        let value = self.default_og_image_alt.trim();
        if value.is_empty() {
            DEFAULT_OG_IMAGE_ALT.to_string()
        } else {
            value.to_string()
        }
    }

    pub fn effective_og_image_width(&self) -> u32 {
        if self.default_og_image_width == 0 {
            DEFAULT_OG_IMAGE_WIDTH
        } else {
            self.default_og_image_width
        }
    }

    pub fn effective_og_image_height(&self) -> u32 {
        if self.default_og_image_height == 0 {
            DEFAULT_OG_IMAGE_HEIGHT
        } else {
            self.default_og_image_height
        }
    }

    /// Page OG image, else the first hero image, else the site default.
    pub fn share_image_source(&self, page: &Page) -> ShareImageSource {
        let hero = page_hero_image(page);
        let url = nonempty(page.head.og_image.as_deref())
            .map(str::to_string)
            .or_else(|| hero.as_ref().map(|(url, _)| url.clone()))
            .unwrap_or_else(|| self.effective_default_og_image());
        let alt = nonempty(page.head.og_image_alt.as_deref())
            .map(str::to_string)
            .or_else(|| hero.and_then(|(_, alt)| nonempty(Some(alt.as_str())).map(str::to_string)))
            .unwrap_or_else(|| self.effective_default_og_image_alt());
        ShareImageSource { url, alt }
    }

    pub fn starter() -> Self {
        Self {
            schema_version: 1,
            id: "site-1".to_string(),
            name: "My Site".to_string(),
            theme: ThemeSettings {
                primary_color: "#88d9f7".to_string(),
                secondary_color: "#ffca76".to_string(),
                tertiary_color: "#f98971".to_string(),
                support_color: "#46be8c".to_string(),
            },
            header: DdHeader {
                id: "header".to_string(),
                custom_css: None,
                cta_label: Some("Contact".to_string()),
                cta_url: None,
                banner: None,
                alert: None,
                sections: vec![DdSection {
                    id: "header-section-1".to_string(),
                    section_title: None,
                    section_class: Some(SectionClass::FullContained),
                    item_box_class: Some(SectionItemBoxClass::LBox),
                    bg: None,
                    padding: None,
                    custom_css: None,
                    aria_label: None,
                    sal: SalAnimation::NoAnimation,
                    sal_duration: None,
                    sal_delay: None,
                    columns: vec![
                        SectionColumn {
                            id: "header-section-1-column-1".to_string(),
                            width_class: "dd-u-18-24 dd-u-md-18-24".to_string(),
                            components: Vec::new(),
                        },
                        SectionColumn {
                            id: "header-section-1-column-2".to_string(),
                            width_class: "dd-u-3-24 dd-u-sm-3-24 dd-u-md-3-24 dd-u-lg-4-24"
                                .to_string(),
                            components: vec![SectionComponent::HeaderSearch(DdHeaderSearch {
                                sal: SalAnimation::Fade,
                                sal_duration: None,
                                sal_delay: None,
                            })],
                        },
                        SectionColumn {
                            id: "header-section-1-column-3".to_string(),
                            width_class: "dd-u-3-24 dd-u-sm-3-24 dd-u-md-3-24".to_string(),
                            components: vec![SectionComponent::HeaderMenu(DdHeaderMenu {
                                sal: SalAnimation::Fade,
                                sal_duration: None,
                                sal_delay: None,
                            })],
                        },
                    ],
                }],
            },
            footer: DdFooter {
                id: "footer".to_string(),
                custom_css: None,
                blurb: None,
                copyright: None,
                sections: vec![DdSection {
                    id: "footer-section-1".to_string(),
                    section_title: None,
                    section_class: Some(SectionClass::FullContained),
                    item_box_class: Some(SectionItemBoxClass::LBox),
                    bg: None,
                    padding: None,
                    custom_css: None,
                    aria_label: None,
                    sal: SalAnimation::NoAnimation,
                    sal_duration: None,
                    sal_delay: None,
                    columns: vec![SectionColumn {
                        id: "footer-section-1-column-1".to_string(),
                        width_class: "dd-u-1-1".to_string(),
                        components: Vec::new(),
                    }],
                }],
            },
            export_dir: None,
            base_url: None,
            lang: default_lang(),
            ga_measurement_id: None,
            author_name: None,
            author_url: None,
            author_id: None,
            publisher_id: None,
            pretty_urls: false,
            default_og_image: default_og_image_path(),
            default_og_image_alt: default_og_image_alt_text(),
            default_og_image_width: default_og_image_width(),
            default_og_image_height: default_og_image_height(),
            default_twitter_card: default_twitter_card(),
            section_library: Vec::new(),
            pages: vec![Page {
                id: "page-home".to_string(),
                slug: "index".to_string(),
                slug_locked: false,
                head: DdHead {
                    title: "Home".to_string(),
                    meta_title: None,
                    meta_description: Some("Starter page".to_string()),
                    canonical_url: None,
                    robots: RobotsDirective::IndexFollow,
                    schema_type: SchemaType::WebPage,
                    publish_date: None,
                    modified_date: None,
                    og_title: None,
                    og_description: None,
                    og_image: None,
                    og_image_alt: None,
                    og_image_width: None,
                    og_image_height: None,
                    twitter_card: None,
                },
                nodes: vec![
                    PageNode::Hero(DdHero {
                        parent_image_url: "assets/images/hero.jpg".to_string(),
                        parent_image_alt: Some("Decorative hero".to_string()),
                        parent_class: Some(HeroImageClass::FullFull),
                        sal: Some(SalAnimation::Fade),
                        sal_duration: None,
                        sal_delay: None,
                        parent_custom_css: None,
                        parent_title: "Build with dd-framework".to_string(),
                        parent_subtitle: "Framework-native static page builder".to_string(),
                        parent_copy: Some(
                            "Compose pages with typed component schemas.".to_string(),
                        ),
                        links: vec![
                            DdLink {
                                url: "#".to_string(),
                                label: "Get Started".to_string(),
                                target: CardLinkTarget::SelfTarget,
                                style: ButtonStyle::Primary,
                            },
                            DdLink {
                                url: "#".to_string(),
                                label: "Learn More".to_string(),
                                target: CardLinkTarget::SelfTarget,
                                style: ButtonStyle::Ghost,
                            },
                        ],
                        link_1_label: None,
                        link_1_url: None,
                        link_1_target: None,
                        link_2_label: None,
                        link_2_url: None,
                        link_2_target: None,
                        parent_image_mobile: None,
                        parent_image_tablet: None,
                        parent_image_desktop: None,
                        parent_image_class: Some(HeroImageClass::FullFull),
                        media: Media::None,
                        overlay: None,
                        copy_position: Some(HeroCopyPosition::Left),
                        id: None,
                        aria_label: Some("Introduction".to_string()),
                    }),
                    PageNode::Section(DdSection {
                        id: "section-1".to_string(),
                        section_title: Some("Ready to publish?".to_string()),
                        section_class: Some(SectionClass::FullContained),
                        item_box_class: Some(SectionItemBoxClass::LBox),
                        bg: None,
                        padding: None,
                        custom_css: None,
                        aria_label: None,
                        sal: SalAnimation::NoAnimation,
                        sal_duration: None,
                        sal_delay: None,
                        columns: vec![SectionColumn {
                            id: "section-1-column-1".to_string(),
                            width_class: "dd-u-1-1".to_string(),
                            components: Vec::new(),
                        }],
                    }),
                ],
            }],
        }
    }

    /// A small business site: home, services, and contact. Reuses the starter
    /// images so an empty seeded folder validates and exports.
    pub fn business() -> Self {
        let mut site = Self::starter();
        site.id = "site-business".to_string();
        site.name = "Harbor Studio".to_string();
        let home = &mut site.pages[0];
        home.head.meta_description =
            Some("Harbor Studio builds brand, web, and print for local businesses.".to_string());
        if let PageNode::Hero(hero) = &mut home.nodes[0] {
            hero.parent_title = "Work that holds up".to_string();
            hero.parent_subtitle = "Brand, web, and print for local businesses".to_string();
            hero.parent_copy =
                Some("A small studio site you can edit, preview, and export today.".to_string());
            hero.aria_label = Some("Studio introduction".to_string());
            hero.links = vec![
                DdLink {
                    url: "/services.html".to_string(),
                    label: "See services".to_string(),
                    target: CardLinkTarget::SelfTarget,
                    style: ButtonStyle::Primary,
                },
                DdLink {
                    url: "#contact".to_string(),
                    label: "Start a project".to_string(),
                    target: CardLinkTarget::SelfTarget,
                    style: ButtonStyle::Ghost,
                },
            ];
        }
        if let PageNode::Section(section) = &mut home.nodes[1] {
            section.id = "home-work".to_string();
            section.section_title = Some("What we do".to_string());
            section.aria_label = Some("Services".to_string());
            if let Some(column) = section.columns.first_mut() {
                column.id = "home-work-column-1".to_string();
                column
                    .components
                    .push(SectionComponent::RichText(DdRichText {
                        parent_class: None,
                        sal: SalAnimation::NoAnimation,
                        sal_duration: None,
                        sal_delay: None,
                        parent_copy: "Identity, websites, and print for shops and practices."
                            .to_string(),
                    }));
                column
                    .components
                    .push(SectionComponent::Cta(Self::business_cta()));
            }
        }
        site.pages.push(Self::business_page(
            "page-services",
            "services",
            "Services",
            "Three ways to work together",
            "Identity, a website, or a printed piece. Each engagement starts with a short brief.",
        ));
        site.pages.push(Self::business_page(
            "page-contact",
            "contact",
            "Contact",
            "Start a project",
            "Write with a short brief. We reply within two business days.",
        ));
        site
    }

    fn business_cta() -> DdCta {
        DdCta {
            parent_class: CtaClass::TopLeft,
            parent_image_url: "assets/images/hero.jpg".to_string(),
            parent_image_alt: "Studio desk".to_string(),
            sal: SalAnimation::NoAnimation,
            sal_duration: None,
            sal_delay: None,
            parent_title: "Start a project".to_string(),
            parent_subtitle: "Tell us what you need".to_string(),
            parent_copy: "We reply within two business days.".to_string(),
            links: vec![DdLink {
                url: "/contact.html".to_string(),
                label: "Contact".to_string(),
                target: CardLinkTarget::SelfTarget,
                style: ButtonStyle::Primary,
            }],
            parent_link_url: None,
            parent_link_target: None,
            parent_link_label: None,
        }
    }

    fn business_page(id: &str, slug: &str, title: &str, hero_title: &str, copy: &str) -> Page {
        let mut page = Page::from_template(title, PageTemplate::HeroPlusSection);
        page.id = id.to_string();
        page.slug = slug.to_string();
        page.head.meta_description = Some(copy.to_string());
        if let PageNode::Hero(hero) = &mut page.nodes[0] {
            hero.parent_title = hero_title.to_string();
            hero.parent_subtitle = title.to_string();
            hero.parent_copy = Some(copy.to_string());
            hero.parent_image_url = "assets/images/hero.jpg".to_string();
            hero.parent_image_alt = Some("Harbor Studio".to_string());
            hero.aria_label = Some(title.to_string());
        }
        if let PageNode::Section(section) = &mut page.nodes[1] {
            section.id = format!("{slug}-section");
            section.section_title = Some(title.to_string());
            if let Some(column) = section.columns.first_mut() {
                column.id = format!("{slug}-section-column-1");
                column
                    .components
                    .push(SectionComponent::RichText(DdRichText {
                        parent_class: None,
                        sal: SalAnimation::NoAnimation,
                        sal_duration: None,
                        sal_delay: None,
                        parent_copy: copy.to_string(),
                    }));
            }
        }
        page
    }
}

/// Longest existing slug prefix of `pages[idx]`.
/// `blog/entry` nests under `blog`. `blog/2024/entry` nests under `blog/2024`
/// when that page exists, otherwise under `blog`. The home slug `index` is a root.
pub fn page_parent_index(pages: &[Page], idx: usize) -> Option<usize> {
    let slug = pages.get(idx)?.slug.as_str();
    if slug == "index" {
        return None;
    }
    let mut prefix = slug;
    while let Some(slash) = prefix.rfind('/') {
        prefix = &prefix[..slash];
        if prefix.is_empty() {
            break;
        }
        if let Some((parent, _)) = pages
            .iter()
            .enumerate()
            .find(|(i, page)| *i != idx && page.slug == prefix)
        {
            return Some(parent);
        }
    }
    None
}

/// Labels for the new-page picker, in picker order.
/// The fourth row duplicates the current page instead of calling `from_template`.
pub const PAGE_TEMPLATE_LABELS: &[&str] = &[
    "Blank",
    "Hero only",
    "Hero + Section",
    "Duplicate current",
    "Blog post",
];

/// Starter content to seed a new page with.
#[derive(Debug, Clone, Copy)]
pub enum PageTemplate {
    /// No nodes, just the `[HEAD]` metadata.
    Blank,
    /// One empty `dd-hero`.
    HeroOnly,
    /// `dd-hero` + `dd-section` with one empty column.
    HeroPlusSection,
    /// Hero plus one section, schema `BlogPosting`, publish date today.
    BlogPost,
}

impl Page {
    pub fn from_template(title: &str, template: PageTemplate) -> Self {
        let slug = slug_from_title(title);
        let id = format!("page-{}", slug);
        let blog = matches!(template, PageTemplate::BlogPost);
        let nodes = match template {
            PageTemplate::Blank => Vec::new(),
            PageTemplate::HeroOnly => vec![PageNode::Hero(Self::empty_hero())],
            PageTemplate::HeroPlusSection | PageTemplate::BlogPost => vec![
                PageNode::Hero(Self::empty_hero()),
                PageNode::Section(Self::empty_section()),
            ],
        };
        Page {
            id,
            slug,
            slug_locked: false,
            head: DdHead {
                title: title.to_string(),
                meta_title: None,
                meta_description: None,
                canonical_url: None,
                robots: RobotsDirective::IndexFollow,
                schema_type: if blog {
                    SchemaType::BlogPosting
                } else {
                    SchemaType::WebPage
                },
                publish_date: blog.then(utc_date_ymd),
                modified_date: None,
                og_title: None,
                og_description: None,
                og_image: None,
                og_image_alt: None,
                og_image_width: None,
                og_image_height: None,
                twitter_card: None,
            },
            nodes,
        }
    }

    pub fn duplicate_from(src: &Page) -> Self {
        let title = format!("{} (Copy)", src.head.title);
        let slug = slug_from_title(&title);
        let mut head = src.head.clone();
        head.title = title;
        Page {
            id: format!("page-{}", slug),
            slug,
            slug_locked: false,
            head,
            nodes: src.nodes.clone(),
        }
    }

    fn empty_hero() -> DdHero {
        DdHero {
            parent_image_url: String::new(),
            parent_image_alt: None,
            parent_class: Some(HeroImageClass::FullFull),
            sal: Some(SalAnimation::NoAnimation),
            sal_duration: None,
            sal_delay: None,
            parent_custom_css: None,
            parent_title: String::new(),
            parent_subtitle: String::new(),
            parent_copy: None,
            links: Vec::new(),
            link_1_label: None,
            link_1_url: None,
            link_1_target: None,
            link_2_label: None,
            link_2_url: None,
            link_2_target: None,
            parent_image_mobile: None,
            parent_image_tablet: None,
            parent_image_desktop: None,
            parent_image_class: Some(HeroImageClass::FullFull),
            media: Media::None,
            overlay: None,
            copy_position: Some(HeroCopyPosition::Left),
            id: None,
            aria_label: Some("Introduction".to_string()),
        }
    }

    fn empty_section() -> DdSection {
        DdSection {
            id: "section-1".to_string(),
            section_title: None,
            section_class: Some(SectionClass::FullContained),
            item_box_class: Some(SectionItemBoxClass::LBox),
            bg: None,
            padding: None,
            custom_css: None,
            aria_label: None,
            sal: SalAnimation::NoAnimation,
            sal_duration: None,
            sal_delay: None,
            columns: vec![SectionColumn {
                id: "section-1-column-1".to_string(),
                width_class: "dd-u-1-1".to_string(),
                components: Vec::new(),
            }],
        }
    }
}

/// Single-segment HTML id derived from heading text.
/// `Five Seconds` becomes `five-seconds`. Punctuation drops out.
/// An empty result (text that is only punctuation) is `headline`.
pub fn html_id_from_text(text: &str) -> String {
    let slug = slugify_segment(&text.replace('/', " "));
    if slug.is_empty() {
        "headline".to_string()
    } else {
        slug
    }
}

/// Convert a human title to a filesystem/URL-safe kebab-case slug.
/// ASCII-only, lowercase, alphanumerics and hyphens preserved,
/// whitespace collapsed to single `-`, everything else stripped.
/// `/` is kept as a folder separator and each segment is slugified.
/// Falls back to `"untitled"` for empty/whitespace-only inputs.
pub fn slug_from_title(title: &str) -> String {
    let segs: Vec<String> = title
        .split('/')
        .map(slugify_segment)
        .filter(|s| !s.is_empty())
        .collect();
    if segs.is_empty() {
        "untitled".to_string()
    } else {
        segs.join("/")
    }
}

fn slugify_segment(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut prev_hyphen = false;
    for ch in title.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
            prev_hyphen = false;
        } else if c.is_whitespace() || c == '-' || c == '_' {
            if !prev_hyphen && !out.is_empty() {
                out.push('-');
                prev_hyphen = true;
            }
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Export-relative HTML path for a page slug.
/// Home (`index`) is always `index.html`.
/// Pretty: `blog` → `blog/index.html`, `blog/entry` → `blog/entry/index.html`.
/// Files: `blog` → `blog.html`, `blog/entry` → `blog/entry.html`.
pub fn page_file_name(slug: &str, pretty: bool) -> String {
    if slug == "index" {
        "index.html".to_string()
    } else if pretty {
        format!("{slug}/index.html")
    } else {
        format!("{slug}.html")
    }
}

/// Export-root-relative href stored in the page picker and used in sitemap/canonical.
pub fn page_href(slug: &str, pretty: bool) -> String {
    page_file_name(slug, pretty)
}

/// Directory depth of the exported file (number of `../` needed to reach the export root).
pub fn page_dir_depth(slug: &str, pretty: bool) -> usize {
    if slug == "index" {
        return 0;
    }
    let segs = slug.split('/').filter(|s| !s.is_empty()).count();
    if pretty { segs } else { segs.saturating_sub(1) }
}

/// `../` repeated for `page_dir_depth`. Empty at the export root.
pub fn relative_prefix(slug: &str, pretty: bool) -> String {
    "../".repeat(page_dir_depth(slug, pretty))
}

/// Public URL path visitors use (leading slash). Home is `/`.
/// Pretty: `/blog/`, `/blog/entry/`. Files: `/blog.html`, `/blog/entry.html`.
pub fn page_public_path(slug: &str, pretty: bool) -> String {
    if slug == "index" {
        "/".to_string()
    } else if pretty {
        format!("/{slug}/")
    } else {
        format!("/{slug}.html")
    }
}

/// Prefix for site-relative `href`/`src` on this page. Nested pages get `../`.
/// `404.html` is served at arbitrary depths, so it uses the site origin
/// (or `/` when `base_url` is unset) instead of `../`.
pub fn url_prefix_for_page(slug: &str, pretty: bool, base_url: Option<&str>) -> String {
    if slug == "404" {
        match base_url.map(str::trim).filter(|s| !s.is_empty()) {
            Some(base) => format!("{}/", base.trim_end_matches('/')),
            None => "/".to_string(),
        }
    } else {
        relative_prefix(slug, pretty)
    }
}

/// True for `http://` or `https://` URLs.
pub fn is_absolute_http_url(url: &str) -> bool {
    let u = url.trim();
    u.starts_with("https://") || u.starts_with("http://")
}

/// Canonical href: a stored path or full URL joined with `base_url`, or
/// `base_url` + [`page_public_path`] when stored is empty. Auto-fill is
/// skipped for the `404` slug so error documents do not canonicalize to
/// `/404/index.html`.
pub fn resolve_canonical_url(
    base_url: Option<&str>,
    stored: Option<&str>,
    slug: &str,
    pretty: bool,
) -> Option<String> {
    let stored = stored.map(str::trim).filter(|s| !s.is_empty());
    if let Some(s) = stored {
        if is_absolute_http_url(s) {
            return Some(s.to_string());
        }
        return absolute_url(base_url, s).or_else(|| Some(s.to_string()));
    }
    if slug == "404" {
        return None;
    }
    absolute_url(base_url, &page_public_path(slug, pretty))
}

/// `YYYY-MM-DD` when `raw` is a real Gregorian day. Anything else is `None`.
pub fn parse_calendar_date(raw: &str) -> Option<String> {
    let s = raw.trim();
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    if !b[..4].iter().all(u8::is_ascii_digit)
        || !b[5..7].iter().all(u8::is_ascii_digit)
        || !b[8..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let year: i32 = s[..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..].parse().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        0,
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day < 1 || day > days[month as usize] {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// UTC calendar date as `YYYY-MM-DD`.
pub fn utc_date_ymd() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = unix_secs_to_ymd(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Civil date from Unix seconds (UTC). Howard Hinnant's algorithm.
pub(crate) fn unix_secs_to_ymd(secs: u64) -> (i32, u32, u32) {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

/// Prefix `column_id` with `{section_id}-` when it does not already have that prefix.
pub fn qualify_column_id(section_id: &str, column_id: &str) -> String {
    let section_id = section_id.trim();
    let id = column_id.trim();
    if section_id.is_empty() {
        return if id.is_empty() {
            "column-1".to_string()
        } else {
            id.to_string()
        };
    }
    if id.is_empty() {
        return format!("{section_id}-column-1");
    }
    let prefix = format!("{section_id}-");
    if id == section_id || id.starts_with(&prefix) {
        id.to_string()
    } else {
        format!("{prefix}{id}")
    }
}

/// Column id without the `{section_id}-` prefix, for the column edit form.
pub fn column_id_local_part(section_id: &str, column_id: &str) -> String {
    let id = column_id.trim();
    let section_id = section_id.trim();
    if section_id.is_empty() {
        return id.to_string();
    }
    id.strip_prefix(&format!("{section_id}-"))
        .unwrap_or(id)
        .to_string()
}

/// Drop a stale `{old_section_id}-` prefix, then qualify with `new_section_id`.
pub fn rehome_column_id(old_section_id: &str, new_section_id: &str, column_id: &str) -> String {
    let id = column_id.trim();
    let old = old_section_id.trim();
    let local = if !old.is_empty() {
        id.strip_prefix(&format!("{old}-")).unwrap_or(id)
    } else {
        id
    };
    qualify_column_id(new_section_id, local)
}

/// `{base}` or `{base}-2`, `{base}-3`, … until `used` does not contain it.
pub fn uniquify_id(base: &str, used: &HashSet<String>) -> String {
    if !used.contains(base) {
        return base.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}-{n}");
        if !used.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Next `{section_id}-column-N` that is not already used in the section.
pub fn next_column_id<'a>(section_id: &str, existing: impl IntoIterator<Item = &'a str>) -> String {
    let used: HashSet<String> = existing.into_iter().map(str::to_string).collect();
    let mut n = 1usize;
    loop {
        let candidate = qualify_column_id(section_id, &format!("column-{n}"));
        if !used.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// True when `slug` is a single kebab-case segment (HTML ids, component ids).
pub fn is_safe_slug(slug: &str) -> bool {
    let s = slug.trim();
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.contains('/')
        && !s.contains('\\')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// True when a page slug is safe to export: `index`, or kebab-case segments joined by `/`.
/// `index` is only valid as the whole slug (home), not as a folder name.
pub fn is_safe_page_slug(slug: &str) -> bool {
    let s = slug.trim();
    if s == "index" {
        return true;
    }
    if s.is_empty() || s.starts_with('/') || s.ends_with('/') || s.contains("//") {
        return false;
    }
    s.split('/').all(|seg| is_safe_slug(seg) && seg != "index")
}

/// Site-relative URL that should get a `../` prefix on nested pages.
pub fn is_site_relative_url(url: &str) -> bool {
    let u = url.trim();
    if u.is_empty() {
        return false;
    }
    if u.starts_with('#')
        || u.starts_with("data:")
        || u.starts_with("mailto:")
        || u.starts_with("tel:")
        || u.starts_with("javascript:")
        || u.starts_with('/')
        || u.starts_with("../")
        || u.contains("://")
        || u.starts_with("//")
    {
        return false;
    }
    true
}

/// Scheme of `url` after ASCII whitespace and control characters are removed.
/// Paths, hashes, queries, and protocol-relative URLs have no scheme.
pub fn url_scheme(url: &str) -> Option<String> {
    let compact: String = url
        .trim()
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace() && *c != '\u{feff}')
        .collect();
    let lower = compact.to_ascii_lowercase();
    if lower.starts_with("//")
        || lower.starts_with('/')
        || lower.starts_with('#')
        || lower.starts_with('?')
    {
        return None;
    }
    let head = lower.split(['/', '?', '#']).next().unwrap_or("");
    let scheme = head.split_once(':')?.0;
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    {
        return None;
    }
    Some(scheme.to_string())
}

/// True for schemes that run script or read a local file from `href` or `src`.
/// Browsers ignore ASCII case and whitespace inside the scheme, so this does too.
pub fn is_scriptable_url(url: &str) -> bool {
    matches!(
        url_scheme(url).as_deref(),
        Some("javascript" | "data" | "vbscript" | "blob" | "file")
    )
}

/// Trimmed URL, or empty when it is a scriptable scheme.
///
/// A leading `/` is preserved. Export strips those slashes for site-relative
/// links, so a value that becomes scriptable only after that strip is empty too.
pub fn safe_href(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || is_scriptable_url(trimmed)
        || is_scriptable_url(trimmed.trim_start_matches('/'))
    {
        return String::new();
    }
    trimmed.to_string()
}

/// Accept a GA4 measurement id: `G-` plus one or more ASCII letters or digits.
/// The whole trimmed value must be the id. A pasted script or `GTM-` container id is rejected.
pub fn normalize_ga_measurement_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    let bytes = s.as_bytes();
    if bytes.len() < 3 || &bytes[..2] != b"G-" {
        return None;
    }
    if !bytes[2..].iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }
    Some(s.to_string())
}

/// True when `year` is a machine-readable date label: YYYY, YYYY-MM, or YYYY-MM-DD.
pub fn is_parseable_year_label(year: &str) -> bool {
    let s = year.trim();
    let b = s.as_bytes();
    match b.len() {
        4 => b.iter().all(u8::is_ascii_digit),
        7 => {
            b[4] == b'-'
                && b[..4].iter().all(u8::is_ascii_digit)
                && b[5..].iter().all(u8::is_ascii_digit)
        }
        10 => {
            b[4] == b'-'
                && b[7] == b'-'
                && b[..4].iter().all(u8::is_ascii_digit)
                && b[5..7].iter().all(u8::is_ascii_digit)
                && b[8..].iter().all(u8::is_ascii_digit)
        }
        _ => false,
    }
}

/// Join `base_url` (no trailing slash required) with a relative file path.
pub fn absolute_url(base_url: Option<&str>, rel: &str) -> Option<String> {
    let base = base_url.map(str::trim).filter(|s| !s.is_empty())?;
    let rel = rel.trim().trim_start_matches('/');
    Some(format!("{}/{}", base.trim_end_matches('/'), rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_from_template_blank_has_no_nodes() {
        let p = Page::from_template("Contact Us", PageTemplate::Blank);
        assert_eq!(p.head.title, "Contact Us");
        assert_eq!(p.slug, "contact-us");
        assert!(!p.slug_locked);
        assert!(p.nodes.is_empty());
    }

    #[test]
    fn page_from_template_hero_only_has_one_hero_node() {
        let p = Page::from_template("Gallery", PageTemplate::HeroOnly);
        assert_eq!(p.nodes.len(), 1);
        match &p.nodes[0] {
            PageNode::Hero(hero) => {
                assert_eq!(hero.sal, Some(SalAnimation::NoAnimation));
            }
            _ => panic!("expected hero"),
        }
    }

    #[test]
    fn page_from_template_hero_plus_section_has_hero_then_section() {
        let p = Page::from_template("Services", PageTemplate::HeroPlusSection);
        assert_eq!(p.nodes.len(), 2);
        assert!(matches!(p.nodes[0], PageNode::Hero(_)));
        assert!(matches!(p.nodes[1], PageNode::Section(_)));
    }

    #[test]
    fn page_from_template_duplicate_deep_clones_and_appends_copy_suffix() {
        let mut starter = Site::starter();
        starter.pages[0].head.title = "Home".to_string();
        let dup = Page::duplicate_from(&starter.pages[0]);
        assert_eq!(dup.head.title, "Home (Copy)");
        assert_eq!(dup.slug, "home-copy");
        assert!(!dup.slug_locked);
        assert!(dup.head.meta_title.is_none());
        assert_eq!(dup.nodes.len(), starter.pages[0].nodes.len());
        assert_ne!(dup.id, starter.pages[0].id);
    }

    #[test]
    fn html_title_falls_back_to_page_label() {
        let mut head = DdHead {
            title: "Brands".to_string(),
            meta_title: None,
            meta_description: None,
            canonical_url: None,
            robots: RobotsDirective::IndexFollow,
            schema_type: SchemaType::WebPage,
            publish_date: None,
            modified_date: None,
            og_title: None,
            og_description: None,
            og_image: None,
            og_image_alt: None,
            og_image_width: None,
            og_image_height: None,
            twitter_card: None,
        };
        assert_eq!(head.html_title(), "Brands");
        head.meta_title = Some("  ".to_string());
        assert_eq!(head.html_title(), "Brands");
        head.meta_title = Some("ldnddev | Brands".to_string());
        assert_eq!(head.html_title(), "ldnddev | Brands");
    }

    #[test]
    fn head_meta_title_missing_in_legacy_json() {
        let raw = r#"{
            "title": "Home",
            "meta_description": null,
            "canonical_url": null,
            "robots": "index, follow",
            "schema_type": "WebPage",
            "og_title": null,
            "og_description": null,
            "og_image": null
        }"#;
        let head: DdHead = serde_json::from_str(raw).expect("legacy head should load");
        assert_eq!(head.title, "Home");
        assert!(head.meta_title.is_none());
        assert!(head.og_image_alt.is_none());
        assert!(head.og_image_width.is_none());
        assert!(head.twitter_card.is_none());
        assert!(head.publish_date.is_none());
        assert!(head.modified_date.is_none());
        assert_eq!(head.html_title(), "Home");
    }

    #[test]
    fn blog_template_sets_blog_posting_and_today() {
        let page = Page::from_template("A post", PageTemplate::BlogPost);
        assert_eq!(page.head.schema_type, SchemaType::BlogPosting);
        assert_eq!(
            page.head.publish_date.as_deref(),
            Some(utc_date_ymd().as_str())
        );
        assert!(page.head.modified_date.is_none());
        assert_eq!(page.nodes.len(), 2);
        assert!(matches!(page.nodes[0], PageNode::Hero(_)));
        assert!(matches!(page.nodes[1], PageNode::Section(_)));
    }

    #[test]
    fn parse_calendar_date_rejects_impossible_days() {
        assert_eq!(
            parse_calendar_date(" 2024-02-29 "),
            Some("2024-02-29".to_string())
        );
        assert!(parse_calendar_date("2023-02-29").is_none());
        assert!(parse_calendar_date("2026-13-01").is_none());
        assert!(parse_calendar_date("March 1, 2026").is_none());
        assert!(parse_calendar_date("2026-1-1").is_none());
    }

    #[test]
    fn share_image_uses_page_then_hero_then_site_default() {
        let mut site = Site::starter();
        let page = &site.pages[0];
        let chosen = site.share_image_source(page);
        assert_eq!(chosen.url, "assets/images/hero.jpg");
        assert_eq!(chosen.alt, "Decorative hero");

        site.pages[0].head.og_image = Some(" assets/images/og.jpg ".into());
        site.pages[0].head.og_image_alt = Some(" Custom share text. ".into());
        let chosen = site.share_image_source(&site.pages[0]);
        assert_eq!(chosen.url, "assets/images/og.jpg");
        assert_eq!(chosen.alt, "Custom share text.");

        site.pages[0].head.og_image = None;
        site.pages[0].head.og_image_alt = None;
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.media = Media::LocalVideo {
                lg_mp4: "/assets/video/hero.mp4".into(),
                sm_mp4: None,
                poster: Some("/assets/images/poster.jpg".into()),
                name: "Hero".into(),
                loop_playback: false,
                autoplay: false,
            };
            hero.parent_image_url.clear();
        }
        let chosen = site.share_image_source(&site.pages[0]);
        assert_eq!(chosen.url, DEFAULT_OG_IMAGE);
        assert_eq!(chosen.alt, DEFAULT_OG_IMAGE_ALT);

        site.default_og_image = "https://cdn.example/share.webp".into();
        site.default_og_image_alt = "A custom site sentence.".into();
        let chosen = site.share_image_source(&site.pages[0]);
        assert_eq!(chosen.url, "https://cdn.example/share.webp");
        assert_eq!(chosen.alt, "A custom site sentence.");
    }

    #[test]
    fn legacy_site_json_gets_share_image_defaults() {
        let raw = r##"{
            "schema_version": 1,
            "id": "s",
            "name": "n",
            "theme": {"primary_color":"#000000","secondary_color":"#000000","tertiary_color":"#000000","support_color":"#000000"},
            "header": {"id":"h","custom_css":null,"alert":null,"sections":[]},
            "footer": {"id":"f","custom_css":null,"sections":[]},
            "pages": []
        }"##;
        let site: Site = serde_json::from_str(raw).expect("legacy site");
        assert_eq!(site.effective_default_og_image(), DEFAULT_OG_IMAGE);
        assert_eq!(site.effective_default_og_image_alt(), DEFAULT_OG_IMAGE_ALT);
        assert_eq!(site.effective_og_image_width(), DEFAULT_OG_IMAGE_WIDTH);
        assert_eq!(site.effective_og_image_height(), DEFAULT_OG_IMAGE_HEIGHT);
        assert_eq!(site.default_twitter_card, TwitterCard::SummaryLargeImage);
    }

    #[test]
    fn html_id_from_text_is_a_single_slug() {
        assert_eq!(html_id_from_text("Services"), "services");
        assert_eq!(
            html_id_from_text("Five Seconds, that's all"),
            "five-seconds-thats-all"
        );
        assert_eq!(html_id_from_text("A & B"), "a-b");
        assert_eq!(html_id_from_text("Blog/My Entry"), "blog-my-entry");
        assert_eq!(
            html_id_from_text("already-hyphenated"),
            "already-hyphenated"
        );
        assert_eq!(html_id_from_text("!!!"), "headline");
        assert_eq!(html_id_from_text("   "), "headline");
    }

    #[test]
    fn slug_from_title_basic_lowercase_and_hyphenate() {
        assert_eq!(slug_from_title("Contact Us"), "contact-us");
    }

    #[test]
    fn slug_from_title_strips_punctuation() {
        assert_eq!(slug_from_title("Hello, World!"), "hello-world");
    }

    #[test]
    fn slug_from_title_collapses_whitespace() {
        assert_eq!(slug_from_title("  a   b  "), "a-b");
    }

    #[test]
    fn slug_from_title_empty_fallback() {
        assert_eq!(slug_from_title(""), "untitled");
        assert_eq!(slug_from_title("   "), "untitled");
        assert_eq!(slug_from_title("!!!"), "untitled");
    }

    #[test]
    fn slug_from_title_preserves_existing_hyphens_without_duplicating() {
        assert_eq!(slug_from_title("already-hyphenated"), "already-hyphenated");
        assert_eq!(slug_from_title("about  -  us"), "about-us");
    }

    #[test]
    fn slug_from_title_keeps_slash_as_folder_separator() {
        assert_eq!(slug_from_title("Blog/My Entry"), "blog/my-entry");
        assert_eq!(slug_from_title("blog/entry"), "blog/entry");
        assert_eq!(slug_from_title("/blog/"), "blog");
    }

    #[test]
    fn page_file_name_special_cases_index() {
        assert_eq!(page_file_name("index", false), "index.html");
        assert_eq!(page_file_name("index", true), "index.html");
        assert_eq!(page_file_name("contact", false), "contact.html");
        assert_eq!(page_file_name("contact", true), "contact/index.html");
        assert_eq!(page_file_name("blog/entry", false), "blog/entry.html");
        assert_eq!(page_file_name("blog/entry", true), "blog/entry/index.html");
        assert_eq!(page_file_name("blog", true), "blog/index.html");
    }

    #[test]
    fn page_dir_depth_counts_folders_to_export_root() {
        assert_eq!(page_dir_depth("index", true), 0);
        assert_eq!(page_dir_depth("contact", false), 0);
        assert_eq!(page_dir_depth("contact", true), 1);
        assert_eq!(page_dir_depth("blog/entry", false), 1);
        assert_eq!(page_dir_depth("blog/entry", true), 2);
        assert_eq!(relative_prefix("blog/entry", true), "../../");
        assert_eq!(relative_prefix("index", false), "");
    }

    #[test]
    fn qualify_column_id_prefixes_with_section() {
        assert_eq!(
            qualify_column_id("section-1", "column-1"),
            "section-1-column-1"
        );
        assert_eq!(qualify_column_id("section-1", "main"), "section-1-main");
        assert_eq!(
            qualify_column_id("section-1", "section-1-main"),
            "section-1-main"
        );
        assert_eq!(qualify_column_id("section-1", ""), "section-1-column-1");
        assert_eq!(
            column_id_local_part("section-1", "section-1-column-1"),
            "column-1"
        );
        assert_eq!(column_id_local_part("section-1", "intro"), "intro");
        assert_eq!(
            rehome_column_id("section-1", "about", "section-1-column-1"),
            "about-column-1"
        );
        assert_eq!(rehome_column_id("section-1", "about", "main"), "about-main");
        let existing = ["section-1-column-1"];
        assert_eq!(next_column_id("section-1", existing), "section-1-column-2");
        let mut used = HashSet::new();
        used.insert("section-1-main".to_string());
        assert_eq!(uniquify_id("section-1-main", &used), "section-1-main-2");
    }

    #[test]
    fn is_safe_slug_rejects_path_traversal_and_separators() {
        assert!(is_safe_slug("index"));
        assert!(is_safe_slug("about-us"));
        assert!(!is_safe_slug(""));
        assert!(!is_safe_slug(".."));
        assert!(!is_safe_slug("../x"));
        assert!(!is_safe_slug("a/b"));
        assert!(!is_safe_slug("a\\b"));
        assert!(!is_safe_slug("hello world"));
    }

    #[test]
    fn is_safe_page_slug_allows_nested_folders() {
        assert!(is_safe_page_slug("index"));
        assert!(is_safe_page_slug("about-us"));
        assert!(is_safe_page_slug("blog/entry"));
        assert!(is_safe_page_slug("a/b/c"));
        assert!(!is_safe_page_slug(""));
        assert!(!is_safe_page_slug("blog/index"));
        assert!(!is_safe_page_slug("index/blog"));
        assert!(!is_safe_page_slug("../x"));
        assert!(!is_safe_page_slug("/blog"));
        assert!(!is_safe_page_slug("blog/"));
        assert!(!is_safe_page_slug("a//b"));
        assert!(!is_safe_page_slug("hello world"));
    }

    #[test]
    fn absolute_url_joins_without_double_slash() {
        assert_eq!(
            absolute_url(Some("https://ex.com/"), "contact.html").as_deref(),
            Some("https://ex.com/contact.html")
        );
        assert!(absolute_url(None, "index.html").is_none());
        assert!(absolute_url(Some("  "), "index.html").is_none());
    }

    #[test]
    fn page_public_path_pretty_and_files() {
        assert_eq!(page_public_path("index", true), "/");
        assert_eq!(page_public_path("index", false), "/");
        assert_eq!(page_public_path("services", true), "/services/");
        assert_eq!(page_public_path("services", false), "/services.html");
        assert_eq!(page_public_path("blog/entry", true), "/blog/entry/");
        assert_eq!(page_public_path("blog/entry", false), "/blog/entry.html");
    }

    #[test]
    fn resolve_canonical_joins_base_url_with_path_or_slug() {
        assert_eq!(
            resolve_canonical_url(Some("https://www.ldnddev.com"), None, "page", true).as_deref(),
            Some("https://www.ldnddev.com/page/")
        );
        assert_eq!(
            resolve_canonical_url(
                Some("https://www.ldnddev.com"),
                Some("/page/"),
                "ignored",
                true
            )
            .as_deref(),
            Some("https://www.ldnddev.com/page/")
        );
        assert_eq!(
            resolve_canonical_url(
                Some("https://www.ldnddev.com/"),
                Some("https://other.example/x"),
                "page",
                true
            )
            .as_deref(),
            Some("https://other.example/x")
        );
        assert_eq!(
            resolve_canonical_url(Some("https://ex.com"), None, "index", false).as_deref(),
            Some("https://ex.com/")
        );
        assert!(resolve_canonical_url(Some("https://ex.com"), None, "404", true).is_none());
        assert!(resolve_canonical_url(None, None, "page", true).is_none());
    }

    #[test]
    fn url_prefix_for_404_uses_origin_or_root() {
        assert_eq!(
            url_prefix_for_page("404", true, Some("https://www.ldnddev.com")),
            "https://www.ldnddev.com/"
        );
        assert_eq!(url_prefix_for_page("404", true, None), "/");
        assert_eq!(url_prefix_for_page("services", true, None), "../");
        assert_eq!(url_prefix_for_page("index", true, None), "");
    }

    #[test]
    fn unix_secs_to_ymd_known_instants() {
        assert_eq!(unix_secs_to_ymd(0), (1970, 1, 1));
        assert_eq!(unix_secs_to_ymd(1_700_000_000), (2023, 11, 14));
        assert_eq!(unix_secs_to_ymd(1_735_689_600), (2025, 1, 1));
        let today = utc_date_ymd();
        assert_eq!(today.len(), 10);
        assert_eq!(&today[4..5], "-");
        assert_eq!(&today[7..8], "-");
    }

    #[test]
    fn sal_field_loads_legacy_parent_data_aos_and_old_animation_names() {
        let banner: crate::model::DdBanner = serde_json::from_str(
            r#"{
                "parent_class": "-bg-center-center",
                "parent_data_aos": "fade-up",
                "parent_image_url": "/x.jpg",
                "parent_image_alt": "x"
            }"#,
        )
        .expect("legacy banner JSON should load");
        assert_eq!(banner.sal, SalAnimation::SlideUp);

        let zoom: crate::model::DdBanner = serde_json::from_str(
            r#"{
                "parent_class": "-bg-center-center",
                "parent_data_aos": "zoom-in-down",
                "parent_image_url": "/x.jpg",
                "parent_image_alt": "x"
            }"#,
        )
        .expect("legacy zoom-in-down should map to zoom-in");
        assert_eq!(zoom.sal, SalAnimation::ZoomIn);

        let fresh = serde_json::to_string(&banner).unwrap();
        assert!(fresh.contains("\"sal\""));
        assert!(!fresh.contains("parent_data_aos"));
        assert!(fresh.contains("slide-up"));
        assert!(!fresh.contains("fade-up"));
        assert!(!fresh.contains("sal_duration"));
        assert!(!fresh.contains("sal_delay"));
    }

    #[test]
    fn sal_no_animation_round_trips_and_duration_delay_skip_when_none() {
        let banner: crate::model::DdBanner = serde_json::from_str(
            r#"{
                "parent_class": "-bg-center-center",
                "sal": "no-animation",
                "parent_image_url": "/x.jpg",
                "parent_image_alt": "x"
            }"#,
        )
        .expect("no-animation banner JSON should load");
        assert_eq!(banner.sal, SalAnimation::NoAnimation);
        assert!(banner.sal_duration.is_none());
        assert!(banner.sal_delay.is_none());

        let with_timing: crate::model::DdBanner = serde_json::from_str(
            r#"{
                "parent_class": "-bg-center-center",
                "sal": "fade",
                "sal_duration": 600,
                "sal_delay": 150,
                "parent_image_url": "/x.jpg",
                "parent_image_alt": "x"
            }"#,
        )
        .expect("timed banner JSON should load");
        assert_eq!(with_timing.sal_duration, Some(600));
        assert_eq!(with_timing.sal_delay, Some(150));
        let timed_json = serde_json::to_string(&with_timing).unwrap();
        assert!(timed_json.contains("\"sal_duration\":600"));
        assert!(timed_json.contains("\"sal_delay\":150"));
    }

    #[test]
    fn sal_duration_delay_step_rules() {
        assert!(is_valid_sal_duration(200));
        assert!(is_valid_sal_duration(400));
        assert!(is_valid_sal_duration(2000));
        assert!(!is_valid_sal_duration(0));
        assert!(!is_valid_sal_duration(225));
        assert!(!is_valid_sal_duration(2050));
        assert!(is_valid_sal_delay(0));
        assert!(is_valid_sal_delay(50));
        assert!(is_valid_sal_delay(1000));
        assert!(!is_valid_sal_delay(25));
        assert!(!is_valid_sal_delay(1050));
    }

    #[test]
    fn image_loads_legacy_json_without_dark_url() {
        let image: crate::model::DdImage = serde_json::from_str(
            r#"{
                "sal": "fade",
                "parent_image_url": "/light.jpg",
                "parent_image_alt": "Alt"
            }"#,
        )
        .expect("legacy dd-image JSON should load");
        assert_eq!(image.parent_image_url, "/light.jpg");
        assert!(image.parent_image_url_dark.is_none());
        assert_eq!(image.parent_image_alt, "Alt");
    }

    #[test]
    fn alternating_item_loads_legacy_json_without_subtitle() {
        let item: crate::model::AlternatingItem = serde_json::from_str(
            r#"{
                "child_image_url": "/a.jpg",
                "child_image_alt": "a",
                "child_title": "Title",
                "child_copy": "Copy"
            }"#,
        )
        .expect("legacy alternating item JSON should load");
        assert_eq!(item.child_title, "Title");
        assert!(item.child_subtitle.is_empty());
        assert!(item.links.is_empty());
    }

    #[test]
    fn hero_resolved_links_from_legacy_slots() {
        let hero: DdHero = serde_json::from_str(
            r#"{
                "parent_image_url": "/h.jpg",
                "parent_title": "T",
                "parent_subtitle": "S",
                "link_1_label": "Go",
                "link_1_url": "/go",
                "link_1_target": "_self",
                "link_2_label": "More",
                "link_2_url": "/more",
                "link_2_target": "_parent"
            }"#,
        )
        .expect("legacy hero JSON should load");
        let links = hero.resolved_links();
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].label, "Go");
        assert_eq!(links[0].style, ButtonStyle::Primary);
        assert_eq!(links[1].label, "More");
        assert_eq!(links[1].style, ButtonStyle::Ghost);
        assert_eq!(links[1].target, CardLinkTarget::SelfTarget);

        let fresh = serde_json::to_string(&Site::starter().pages[0].nodes[0]).unwrap();
        assert!(fresh.contains("\"links\""));
        assert!(!fresh.contains("link_1_label"));
    }

    #[test]
    fn cta_resolved_links_from_legacy_triple() {
        let cta: DdCta = serde_json::from_str(
            r#"{
                "parent_class": "-top-left",
                "parent_image_url": "/c.jpg",
                "parent_image_alt": "alt",
                "parent_title": "T",
                "parent_subtitle": "S",
                "parent_copy": "C",
                "parent_link_url": "/path",
                "parent_link_label": "Learn More",
                "parent_link_target": "_blank"
            }"#,
        )
        .expect("legacy cta JSON should load");
        let links = cta.resolved_links();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].url, "/path");
        assert_eq!(links[0].style, ButtonStyle::Primary);
        assert_eq!(links[0].target, CardLinkTarget::Blank);
    }

    #[test]
    fn parse_oembed_youtube_and_vimeo() {
        match parse_oembed_url("https://www.youtube.com/watch?v=dQw4w9wgGcQ").unwrap() {
            OembedProvider::Youtube { id } => assert_eq!(id, "dQw4w9wgGcQ"),
            _ => panic!("expected youtube"),
        }
        match parse_oembed_url("https://youtu.be/dQw4w9wgGcQ").unwrap() {
            OembedProvider::Youtube { id } => assert_eq!(id, "dQw4w9wgGcQ"),
            _ => panic!("expected youtube"),
        }
        match parse_oembed_url("https://vimeo.com/123456789").unwrap() {
            OembedProvider::Vimeo { id } => assert_eq!(id, "123456789"),
            _ => panic!("expected vimeo"),
        }
        assert!(parse_oembed_url("https://example.com/watch").is_none());
        assert!(
            parse_oembed_url(
                r#"https://www.youtube.com/watch?v=dQw4w9wgGcQ"><script>alert(1)</script>"#
            )
            .is_none()
        );
        assert!(parse_oembed_url("https://youtu.be/not an id").is_none());
    }

    #[test]
    fn scriptable_urls_cover_case_and_whitespace() {
        assert!(is_scriptable_url("javascript:alert(1)"));
        assert!(is_scriptable_url("JavaScript:alert(1)"));
        assert!(is_scriptable_url("java\nscript:alert(1)"));
        assert!(is_scriptable_url("java\tscript:alert(1)//.html"));
        assert!(is_scriptable_url(
            "data:text/html,<script>alert(1)</script>"
        ));
        assert!(is_scriptable_url("vbscript:msgbox(1)"));
        assert!(is_scriptable_url("file:///etc/passwd"));
        assert!(!is_scriptable_url("https://example.com"));
        assert!(!is_scriptable_url("HTTP://example.com"));
        assert!(!is_scriptable_url("/contact.html"));
        assert!(!is_scriptable_url("assets/images/a.jpg"));
        assert!(!is_scriptable_url("mailto:hello@example.com"));
        assert!(!is_scriptable_url("#section"));
        assert!(safe_href("javascript:alert(1)").is_empty());
        assert!(safe_href("/javascript:alert(1)").is_empty());
        assert_eq!(safe_href("  /contact.html  "), "/contact.html");
        assert_eq!(safe_href("https://example.com/a"), "https://example.com/a");
    }

    #[test]
    fn section_legacy_json_defaults_visual_options() {
        let section: DdSection = serde_json::from_str(
            r#"{
                "id": "s1",
                "section_class": "-full-contained",
                "item_box_class": "l-box",
                "columns": []
            }"#,
        )
        .expect("legacy section JSON should load");
        assert!(section.bg.is_none());
        assert!(section.padding.is_none());
        assert!(section.custom_css.is_none());
        assert!(section.aria_label.is_none());
        assert_eq!(section.sal, SalAnimation::NoAnimation);
        let json = serde_json::to_string(&section).unwrap();
        assert!(!json.contains("sal_duration"));
        assert!(!json.contains("-bg-muted"));
    }

    #[test]
    fn hero_legacy_json_defaults_overlay_copy_position() {
        let hero: DdHero = serde_json::from_str(
            r#"{
                "parent_image_url": "/h.jpg",
                "parent_title": "T",
                "parent_subtitle": "S"
            }"#,
        )
        .expect("legacy hero JSON should load");
        assert!(hero.overlay.is_none());
        assert!(hero.copy_position.is_none());
        assert!(hero.id.is_none());
        assert!(hero.aria_label.is_none());
        let json = serde_json::to_string(&hero).unwrap();
        assert!(!json.contains("overlay"));
        assert!(!json.contains("copy_position"));
        assert!(!json.contains("aria_label"));
    }

    #[test]
    fn site_legacy_json_defaults_options() {
        let site: Site = serde_json::from_str(
            r##"{
                "schema_version": 1,
                "id": "s",
                "name": "N",
                "theme": {
                    "primary_color": "#000000",
                    "secondary_color": "#000000",
                    "tertiary_color": "#000000",
                    "support_color": "#000000"
                },
                "header": { "id": "h", "sections": [] },
                "footer": {
                    "id": "f",
                    "sections": [],
                    "social_linkedin": "https://www.linkedin.com/in/example",
                    "social_x": "https://x.com/example",
                    "social_github": "https://github.com/example"
                },
                "pages": []
            }"##,
        )
        .expect("legacy site JSON should load");
        assert!(site.ga_measurement_id.is_none());
        assert!(site.header.cta_url.is_none());
        assert!(site.header.banner.is_none());
        assert!(site.footer.blurb.is_none());
        let saved = serde_json::to_string(&site.footer).unwrap();
        assert!(
            !saved.contains("social_"),
            "old social URL fields stay out of saved footer JSON: {saved}"
        );
    }

    #[test]
    fn normalize_ga_measurement_id_accepts_only_the_id() {
        assert_eq!(
            normalize_ga_measurement_id("  G-182EXQ0S2R  "),
            Some("G-182EXQ0S2R".to_string())
        );
        assert_eq!(
            normalize_ga_measurement_id("G-abc123"),
            Some("G-abc123".to_string())
        );
        assert!(normalize_ga_measurement_id("").is_none());
        assert!(normalize_ga_measurement_id("G-").is_none());
        assert!(normalize_ga_measurement_id("g-ABC123").is_none());
        assert!(normalize_ga_measurement_id("GTM-ABC123").is_none());
        assert!(normalize_ga_measurement_id("G-ABC 123").is_none());
        assert!(normalize_ga_measurement_id("<script>alert(1)</script>").is_none());
        assert!(
            normalize_ga_measurement_id("https://www.googletagmanager.com/gtag/js?id=G-ABC123")
                .is_none()
        );
    }

    #[test]
    fn parseable_year_label_accepts_iso_dates() {
        assert!(is_parseable_year_label("2024"));
        assert!(is_parseable_year_label("2024-07"));
        assert!(is_parseable_year_label("2024-07-01"));
        assert!(!is_parseable_year_label("Q3 2024"));
        assert!(!is_parseable_year_label("March 2024"));
        assert!(!is_parseable_year_label(""));
    }

    #[test]
    fn media_from_legacy_image_empty_is_none() {
        assert!(Media::from_legacy_image("", "alt").is_none());
        match Media::from_legacy_image("/x.jpg", "x") {
            Media::Image { url, alt } => {
                assert_eq!(url, "/x.jpg");
                assert_eq!(alt, "x");
            }
            other => panic!("expected image, got {other:?}"),
        }
    }

    #[test]
    fn headline_parses_level_and_defaults_sal() {
        let c: SectionComponent = serde_json::from_str(
            r#"{"component_type":"headline","text":"Hello","heading_level":"h4"}"#,
        )
        .expect("headline JSON should parse");
        match c {
            SectionComponent::Headline(h) => {
                assert_eq!(h.text, "Hello");
                assert_eq!(h.heading_level, HeadingLevel::H4);
                assert!(h.custom_css.is_none());
                assert_eq!(h.sal, SalAnimation::NoAnimation);
                assert!(h.sal_duration.is_none());
                assert!(h.sal_delay.is_none());
            }
            other => panic!("expected Headline, got {other:?}"),
        }
        let missing: SectionComponent =
            serde_json::from_str(r#"{"component_type":"headline","text":"Hello"}"#)
                .expect("headline without level should parse");
        match missing {
            SectionComponent::Headline(h) => assert_eq!(h.heading_level, HeadingLevel::H2),
            other => panic!("expected Headline, got {other:?}"),
        }
    }

    #[test]
    fn search_results_parses_sal_only_json() {
        let c: SectionComponent =
            serde_json::from_str(r#"{"component_type":"search_results","sal":"no-animation"}"#)
                .expect("search_results JSON should parse");
        match c {
            SectionComponent::SearchResults(s) => {
                assert_eq!(s.sal, SalAnimation::NoAnimation);
                assert!(s.sal_duration.is_none());
                assert!(s.sal_delay.is_none());
            }
            other => panic!("expected SearchResults, got {other:?}"),
        }
    }

    #[test]
    fn oembed_parses_a_video_url() {
        let c: SectionComponent = serde_json::from_str(
            r#"{"component_type":"oembed","url":"https://www.youtube.com/watch?v=dQw4w9wgGcQ"}"#,
        )
        .expect("oembed JSON should parse");
        match c {
            SectionComponent::Oembed(oembed) => {
                assert_eq!(oembed.url, "https://www.youtube.com/watch?v=dQw4w9wgGcQ");
            }
            other => panic!("expected Oembed, got {other:?}"),
        }
    }

    #[test]
    fn search_results_missing_sal_defaults_to_no_animation() {
        let c: SectionComponent = serde_json::from_str(r#"{"component_type":"search_results"}"#)
            .expect("search_results without sal should parse");
        match c {
            SectionComponent::SearchResults(s) => {
                assert_eq!(s.sal, SalAnimation::NoAnimation);
            }
            other => panic!("expected SearchResults, got {other:?}"),
        }
    }
}
