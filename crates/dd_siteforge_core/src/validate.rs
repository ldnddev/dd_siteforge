use crate::issue::{Issue, IssueNode, IssueTarget};
use crate::model::{
    DdLink, DdSection, Media, NavigationItem, NavigationKind, PageNode, SalAnimation,
    SectionComponent, Site, parse_oembed_url,
};

struct ErrorList {
    items: Vec<Issue>,
    node: Option<IssueNode>,
    field: Option<String>,
}

impl ErrorList {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            node: None,
            field: None,
        }
    }

    fn carrying(items: Vec<Issue>) -> Self {
        Self {
            items,
            node: None,
            field: None,
        }
    }

    fn locate(&mut self, node: IssueNode) {
        self.node = Some(node);
        self.field = None;
    }

    fn field(&mut self, field: &str) {
        self.field = Some(field.to_string());
    }

    fn push(&mut self, message: impl Into<String>) {
        let target = self.node.clone().map(|node| IssueTarget {
            node,
            field: self.field.take(),
        });
        self.items.push(Issue::error(message, target));
    }

    fn finish(self) -> Vec<Issue> {
        self.items
    }
}

pub fn validate_site(site: &Site) -> Vec<Issue> {
    let mut errors = ErrorList::new();
    let mut slugs = std::collections::HashSet::new();
    let mut outputs = std::collections::HashSet::new();

    if site.pages.is_empty() {
        errors.locate(IssueNode::Site);
        errors.push("Site must include at least one page.".to_string());
    }

    validate_header(&site.header, &mut errors);
    validate_footer(&site.footer, &mut errors);
    validate_ga_measurement_id(site.ga_measurement_id.as_deref(), &mut errors);
    validate_author(site, &mut errors);

    for (page_index, page) in site.pages.iter().enumerate() {
        errors.locate(IssueNode::Page(page_index));
        if page.head.title.trim().is_empty() {
            errors.field("title");
            errors.push(format!("Page '{}' is missing a head title.", page.id));
        }
        if page.slug.trim().is_empty() {
            errors.field("slug");
            errors.push(format!("Page '{}' has an empty slug.", page.id));
        } else if !crate::model::is_safe_page_slug(&page.slug) {
            errors.field("slug");
            errors.push(format!(
                "Page '{}' has an unsafe slug '{}'. Use lowercase letters, numbers, hyphens, and / between folders. Do not use 'index' as a folder name.",
                page.id, page.slug
            ));
        }
        if !page.slug.trim().is_empty() && !slugs.insert(page.slug.clone()) {
            errors.field("slug");
            errors.push(format!("Duplicate page slug '{}'.", page.slug));
        }
        if crate::model::is_safe_page_slug(&page.slug) {
            let out = crate::model::page_file_name(&page.slug, site.pretty_urls);
            if !outputs.insert(out.clone()) {
                errors.field("slug");
                errors.push(format!("Duplicate page output path '{}'.", out));
            }
        }
        if page.nodes.is_empty() {
            errors.push(format!("Page '{}' has no page nodes.", page.id));
        }
        validate_page_dates(page, &mut errors);
        let mut html_ids = chrome_html_ids(site);

        for (node_index, node) in page.nodes.iter().enumerate() {
            match node {
                PageNode::Hero(hero) => {
                    errors.locate(IssueNode::Hero {
                        page: page_index,
                        node: node_index,
                    });
                    if hero.parent_title.trim().is_empty() {
                        errors.field("parent_title");
                        errors.push(format!("Page '{}' hero is missing Title.", page.id));
                    }
                    if let Some(id) = hero.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        if !crate::model::is_safe_slug(id) {
                            errors.push(format!(
                                "Page '{}' hero has an unsafe id '{}'. Use lowercase letters, numbers, and hyphens only.",
                                page.id, id
                            ));
                        } else if !html_ids.insert(id.to_string()) {
                            errors.push(format!("Page '{}' has duplicate id '{}'.", page.id, id));
                        }
                    }
                    validate_media(
                        &hero.resolved_media(),
                        &format!("Page '{}' hero", page.id),
                        &mut errors,
                    );
                    validate_dd_links(
                        &hero.resolved_links(),
                        2,
                        &format!("Page '{}' hero", page.id),
                        &mut errors,
                    );
                    validate_sal_fields(
                        hero.sal.unwrap_or(SalAnimation::Fade),
                        hero.sal_duration,
                        hero.sal_delay,
                        &format!("Page '{}' hero", page.id),
                        &mut errors,
                    );
                }
                PageNode::Section(section) => {
                    errors.locate(IssueNode::Section {
                        page: page_index,
                        node: node_index,
                    });
                    if section.id.trim().is_empty() {
                        errors.field("id");
                        errors.push(format!("Page '{}' has section with empty id.", page.id));
                    } else if !html_ids.insert(section.id.clone()) {
                        errors.push(format!(
                            "Page '{}' has duplicate section id '{}'.",
                            page.id, section.id
                        ));
                    }
                    if section.columns.is_empty() {
                        errors.push(format!("Section '{}' has no columns.", section.id));
                    }
                    validate_sal_fields(
                        section.sal,
                        section.sal_duration,
                        section.sal_delay,
                        &format!("Page '{}' section '{}'", page.id, section.id),
                        &mut errors,
                    );
                    for (column_index, column) in section.columns.iter().enumerate() {
                        errors.locate(IssueNode::Column {
                            page: page_index,
                            node: node_index,
                            column: column_index,
                        });
                        if column.id.trim().is_empty() {
                            errors.push(format!(
                                "Page '{}' section '{}' has a column with empty id.",
                                page.id, section.id
                            ));
                        } else if !html_ids.insert(column.id.clone()) {
                            errors.push(format!(
                                "Page '{}' has duplicate id '{}' (section '{}' column).",
                                page.id, column.id, section.id
                            ));
                        }
                        if column.width_class.trim().is_empty() {
                            errors.push(format!(
                                "Page '{}' section '{}' column '{}' missing width_class.",
                                page.id, section.id, column.id
                            ));
                        }
                        for (component_index, component) in column.components.iter().enumerate() {
                            errors.locate(IssueNode::Component {
                                page: page_index,
                                node: node_index,
                                column: column_index,
                                component: component_index,
                            });
                            validate_section_component(
                                component,
                                page.id.as_str(),
                                section.id.as_str(),
                                &mut errors,
                            );
                        }
                    }
                }
            }
        }
    }

    errors.finish()
}

fn push_if_blank(errors: &mut ErrorList, ctx: &str, value: &str, label: &str) {
    if value.trim().is_empty() {
        if let Some(field) = field_for_blank(ctx, label) {
            errors.field(field);
        }
        errors.push(format!("{ctx} is missing {label}."));
    }
}

fn field_for_blank(ctx: &str, label: &str) -> Option<&'static str> {
    let item = ctx.contains("item");
    Some(match label {
        "Label" if ctx.contains("dd-navigation") => "child_link_label",
        "Label" if item => "child_title",
        "Label" => "label",
        "Title" if item => "child_title",
        "Title" => "parent_title",
        "Copy (Markdown)" | "Quote (Markdown)" | "Content (Markdown)" | "Panel (Markdown)"
            if item =>
        {
            "child_copy"
        }
        "Copy (Markdown)" | "Quote (Markdown)" | "Content (Markdown)" | "Panel (Markdown)" => {
            "parent_copy"
        }
        "Image URL" if item => "child_image_url",
        "Image URL" => "parent_image_url",
        "Image Alt" if item => "child_image_alt",
        "Image Alt" => "parent_image_alt",
        "Subtitle" if item => "child_subtitle",
        "Subtitle" => "parent_subtitle",
        "Name" => "parent_name",
        "Role" => "parent_role",
        "Text" => "text",
        "Video URL" => "url",
        "Caption" => "caption",
        "Percentage" => "child_percentage",
        "Year" => "child_year",
        _ => return None,
    })
}

fn validate_section_component(
    component: &SectionComponent,
    page_id: &str,
    section_id: &str,
    errors: &mut ErrorList,
) {
    if let Some((sal, duration, delay)) = component_sal(component) {
        validate_sal_fields(
            sal,
            duration,
            delay,
            &format!("Page '{}' section '{}'", page_id, section_id),
            errors,
        );
    }
    match component {
        SectionComponent::Alternating(alternating) => {
            if alternating.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-alternating with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in alternating.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-alternating item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                push_if_blank(errors, &ctx, &item.child_copy, "Copy (Markdown)");
                validate_media(&item.resolved_media(), &ctx, errors);
                validate_dd_links(&item.links, 4, &ctx, errors);
            }
        }
        SectionComponent::Card(card) => {
            if card.parent_width.trim().is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-card with empty parent_width.",
                    page_id, section_id
                ));
            }
            if card.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-card with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in card.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-card item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_image_url, "Image URL");
                push_if_blank(errors, &ctx, &item.child_image_alt, "Image Alt");
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                push_if_blank(errors, &ctx, &item.child_subtitle, "Subtitle");
                push_if_blank(errors, &ctx, &item.child_copy, "Copy (Markdown)");
                if !is_valid_url(&item.child_image_url) {
                    errors.push(format!(
                        "Page '{}' section '{}' dd-card item {} child_image_url is invalid.",
                        page_id,
                        section_id,
                        idx + 1
                    ));
                }
                let has_link_url = item
                    .child_link_url
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty());
                let has_link_label = item
                    .child_link_label
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty());
                if has_link_url ^ has_link_label {
                    errors.push(format!(
                        "Page '{}' section '{}' dd-card item {} must provide both child_link_url and child_link_label together.",
                        page_id,
                        section_id,
                        idx + 1
                    ));
                }
                if let Some(url) = item.child_link_url.as_deref()
                    && !url.trim().is_empty()
                    && !is_valid_url(url)
                {
                    errors.push(format!(
                        "Page '{}' section '{}' dd-card item {} child_link_url is invalid.",
                        page_id,
                        section_id,
                        idx + 1
                    ));
                }
            }
        }
        SectionComponent::Banner(banner) => {
            validate_media(
                &banner.resolved_media(),
                &format!("Page '{}' section '{}' dd-banner", page_id, section_id),
                errors,
            );
        }
        SectionComponent::Cta(cta) => {
            let ctx = format!("Page '{}' section '{}' dd-cta", page_id, section_id);
            push_if_blank(errors, &ctx, &cta.parent_image_url, "Image URL");
            push_if_blank(errors, &ctx, &cta.parent_image_alt, "Image Alt");
            push_if_blank(errors, &ctx, &cta.parent_title, "Title");
            if !is_valid_url(&cta.parent_image_url) {
                errors.push(format!(
                    "Page '{}' section '{}' dd-cta parent_image_url is invalid.",
                    page_id, section_id
                ));
            }
            validate_dd_links(
                &cta.resolved_links(),
                4,
                &format!("Page '{}' section '{}' dd-cta", page_id, section_id),
                errors,
            );
        }
        SectionComponent::Filmstrip(filmstrip) => {
            if filmstrip.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-filmstrip with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in filmstrip.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-filmstrip item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_image_url, "Image URL");
                push_if_blank(errors, &ctx, &item.child_image_alt, "Image Alt");
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                if !is_valid_url(&item.child_image_url) {
                    errors.push(format!(
                        "Page '{}' section '{}' dd-filmstrip item {} child_image_url is invalid.",
                        page_id,
                        section_id,
                        idx + 1
                    ));
                }
            }
        }
        SectionComponent::Milestones(milestones) => {
            if milestones.parent_width.trim().is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-milestones with empty parent_width.",
                    page_id, section_id
                ));
            }
            if milestones.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-milestones with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in milestones.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-milestones item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_percentage, "Percentage");
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                push_if_blank(errors, &ctx, &item.child_subtitle, "Subtitle");
                push_if_blank(errors, &ctx, &item.child_copy, "Copy (Markdown)");
                let has_link_url = item
                    .child_link_url
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty());
                let has_link_label = item
                    .child_link_label
                    .as_deref()
                    .is_some_and(|v| !v.trim().is_empty());
                if has_link_url ^ has_link_label {
                    errors.push(format!(
                        "Page '{}' section '{}' dd-milestones item {} must provide both child_link_url and child_link_label together.",
                        page_id,
                        section_id,
                        idx + 1
                    ));
                }
                if let Some(url) = item.child_link_url.as_deref()
                    && !url.trim().is_empty()
                    && !is_valid_url(url)
                {
                    errors.push(format!(
                        "Page '{}' section '{}' dd-milestones item {} child_link_url is invalid.",
                        page_id,
                        section_id,
                        idx + 1
                    ));
                }
            }
        }
        SectionComponent::Modal(modal) => {
            let ctx = format!("Page '{}' section '{}' dd-modal", page_id, section_id);
            push_if_blank(errors, &ctx, &modal.parent_title, "Title");
            push_if_blank(errors, &ctx, &modal.parent_copy, "Copy (Markdown)");
        }
        SectionComponent::Slider(slider) => {
            if slider.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-slider with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in slider.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-slider item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                push_if_blank(errors, &ctx, &item.child_copy, "Copy (Markdown)");
                validate_media(
                    &item.resolved_media(),
                    &format!(
                        "Page '{}' section '{}' dd-slider item {}",
                        page_id,
                        section_id,
                        idx + 1
                    ),
                    errors,
                );
                validate_dd_links(
                    &item.resolved_links(),
                    4,
                    &format!(
                        "Page '{}' section '{}' dd-slider item {}",
                        page_id,
                        section_id,
                        idx + 1
                    ),
                    errors,
                );
            }
        }
        SectionComponent::Accordion(accordion) => {
            let group_ctx = format!("Page '{}' section '{}' dd-accordion", page_id, section_id);
            push_if_blank(
                errors,
                &group_ctx,
                &accordion.parent_group_name,
                "Group Name",
            );
            if accordion.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-accordion with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in accordion.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-accordion item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                push_if_blank(errors, &ctx, &item.child_copy, "Content (Markdown)");
            }
        }
        SectionComponent::Blockquote(blockquote) => {
            let ctx = format!("Page '{}' section '{}' dd-blockquote", page_id, section_id);
            push_if_blank(errors, &ctx, &blockquote.parent_image_url, "Image URL");
            push_if_blank(errors, &ctx, &blockquote.parent_image_alt, "Image Alt");
            push_if_blank(errors, &ctx, &blockquote.parent_name, "Name");
            push_if_blank(errors, &ctx, &blockquote.parent_role, "Role");
            push_if_blank(errors, &ctx, &blockquote.parent_copy, "Quote (Markdown)");
            if !is_valid_url(&blockquote.parent_image_url) {
                errors.push(format!(
                    "Page '{}' section '{}' dd-blockquote parent_image_url is invalid.",
                    page_id, section_id
                ));
            }
        }
        SectionComponent::Alert(alert) => {
            let ctx = format!("Page '{}' section '{}' dd-alert", page_id, section_id);
            push_if_blank(errors, &ctx, &alert.parent_copy, "Copy (Markdown)");
        }
        SectionComponent::Image(image) => {
            let ctx = format!("Page '{}' section '{}' dd-image", page_id, section_id);
            if image.parent_image_url.trim().is_empty() {
                errors.push(format!("{ctx} is missing Light Mode Image."));
            } else if !is_valid_url(&image.parent_image_url) {
                errors.push(format!(
                    "Page '{}' section '{}' dd-image parent_image_url is invalid.",
                    page_id, section_id
                ));
            }
            if let Some(dark) = image.parent_image_url_dark.as_deref()
                && !dark.trim().is_empty()
                && !is_valid_url(dark)
            {
                errors.push(format!(
                    "Page '{}' section '{}' dd-image parent_image_url_dark is invalid.",
                    page_id, section_id
                ));
            }
            push_if_blank(errors, &ctx, &image.parent_image_alt, "Image Alt");
            if let Some(url) = image.parent_link_url.as_deref()
                && !url.trim().is_empty()
                && !is_valid_url(url)
            {
                errors.push(format!(
                    "Page '{}' section '{}' dd-image parent_link_url is invalid.",
                    page_id, section_id
                ));
            }
        }
        SectionComponent::RichText(rt) => {
            let ctx = format!("Page '{}' section '{}' dd-rich_text", page_id, section_id);
            push_if_blank(errors, &ctx, &rt.parent_copy, "Copy (Markdown)");
        }
        SectionComponent::Navigation(nav) => {
            if nav.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' dd-navigation has no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in nav.items.iter().enumerate() {
                validate_navigation_item(
                    item,
                    &format!("{}", idx + 1),
                    page_id,
                    section_id,
                    errors,
                );
            }
        }
        SectionComponent::HeaderSearch(_)
        | SectionComponent::HeaderMenu(_)
        | SectionComponent::Spacer(_)
        | SectionComponent::SearchResults(_) => {}
        SectionComponent::Headline(headline) => {
            let ctx = format!("Page '{}' section '{}' dd-headline", page_id, section_id);
            push_if_blank(errors, &ctx, &headline.text, "Text");
        }
        SectionComponent::Oembed(oembed) => {
            let ctx = format!("Page '{}' section '{}' dd-oembed", page_id, section_id);
            push_if_blank(errors, &ctx, &oembed.url, "Video URL");
            if !oembed.url.trim().is_empty() && parse_oembed_url(&oembed.url).is_none() {
                errors.field("url");
                errors.push(format!(
                    "{ctx} video URL is not a recognized YouTube or Vimeo link."
                ));
            }
        }
        SectionComponent::DataTable(table) => {
            let ctx = format!("Page '{}' section '{}' dd-data-table", page_id, section_id);
            push_if_blank(errors, &ctx, &table.caption, "Caption");
            if table.columns.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' dd-data-table has no columns.",
                    page_id, section_id
                ));
            } else if table.columns.len() > crate::model::DATA_TABLE_MAX_COLUMNS {
                errors.push(format!(
                    "Page '{}' section '{}' dd-data-table has more than {} columns.",
                    page_id,
                    section_id,
                    crate::model::DATA_TABLE_MAX_COLUMNS
                ));
            }
            for (idx, col) in table.columns.iter().enumerate() {
                let col_ctx = format!(
                    "Page '{}' section '{}' dd-data-table column {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &col_ctx, &col.label, "Label");
            }
        }
        SectionComponent::Tabs(tabs) => {
            let ctx = format!("Page '{}' section '{}' dd-tabs", page_id, section_id);
            if tabs.parent_id.trim().is_empty() {
                errors.push(format!("{ctx} is missing Tabs ID."));
            } else if !crate::model::is_safe_slug(&tabs.parent_id) {
                errors.push(format!(
                    "Page '{}' section '{}' dd-tabs has an unsafe parent_id '{}'. Use lowercase letters, numbers, and hyphens only.",
                    page_id, section_id, tabs.parent_id
                ));
            }
            if tabs.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-tabs with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in tabs.items.iter().enumerate() {
                let item_ctx = format!(
                    "Page '{}' section '{}' dd-tabs item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &item_ctx, &item.child_title, "Label");
                push_if_blank(errors, &item_ctx, &item.child_copy, "Panel (Markdown)");
            }
        }
        SectionComponent::Timeline(timeline) => {
            if timeline.items.is_empty() {
                errors.push(format!(
                    "Page '{}' section '{}' has dd-timeline with no items.",
                    page_id, section_id
                ));
            }
            for (idx, item) in timeline.items.iter().enumerate() {
                let ctx = format!(
                    "Page '{}' section '{}' dd-timeline item {}",
                    page_id,
                    section_id,
                    idx + 1
                );
                push_if_blank(errors, &ctx, &item.child_year, "Year");
                push_if_blank(errors, &ctx, &item.child_title, "Title");
                push_if_blank(errors, &ctx, &item.child_copy, "Copy (Markdown)");
                if !(2..=6).contains(&item.heading_level) {
                    errors.push(format!(
                        "{ctx} heading_level {} is invalid; use 2–6.",
                        item.heading_level
                    ));
                }
                let datetime = item
                    .child_datetime
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if !crate::model::is_parseable_year_label(&item.child_year) {
                    match datetime {
                        None => errors.push(format!(
                            "{ctx} year '{}' is not a parseable date; set datetime (YYYY, YYYY-MM, or YYYY-MM-DD).",
                            item.child_year
                        )),
                        Some(dt) if !crate::model::is_parseable_year_label(dt) => {
                            errors.push(format!(
                                "{ctx} datetime '{dt}' is invalid; use YYYY, YYYY-MM, or YYYY-MM-DD."
                            ));
                        }
                        Some(_) => {}
                    }
                }
                let image = item
                    .child_image_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                if image.is_some() {
                    // Decorative images may use empty alt; URL-only is enough.
                }
            }
        }
    }
}

fn validate_navigation_item(
    item: &NavigationItem,
    path: &str,
    page_id: &str,
    section_id: &str,
    errors: &mut ErrorList,
) {
    let ctx = format!(
        "Page '{}' section '{}' dd-navigation item {}",
        page_id, section_id, path
    );
    push_if_blank(errors, &ctx, &item.child_link_label, "Label");
    // Both kinds render an anchor. A button only adds `<span class="dd-button">`
    // around the label, so it needs a URL the same way a link does.
    let kind = match item.child_kind {
        NavigationKind::Link => "link",
        NavigationKind::Button => "button",
    };
    let url = item.child_link_url.as_deref().unwrap_or("");
    if url.trim().is_empty() {
        errors.push(format!("{ctx} ({kind}) is missing URL."));
    } else if !is_valid_url(url) {
        errors.push(format!(
            "Page '{}' section '{}' dd-navigation item {} child_link_url is invalid.",
            page_id, section_id, path
        ));
    }
    for (idx, child) in item.items.iter().enumerate() {
        validate_navigation_item(
            child,
            &format!("{}.{}", path, idx + 1),
            page_id,
            section_id,
            errors,
        );
    }
}

fn validate_media(media: &Media, ctx: &str, errors: &mut ErrorList) {
    match media {
        Media::None => {}
        Media::Image { url, alt } => {
            if url.trim().is_empty() {
                errors.push(format!("{ctx} image is missing url."));
            } else if !is_valid_url(url) {
                errors.push(format!("{ctx} image url is invalid."));
            }
            if alt.trim().is_empty() {
                errors.push(format!("{ctx} image is missing alt text."));
            }
        }
        Media::Oembed { url } => {
            if url.trim().is_empty() {
                errors.push(format!("{ctx} video URL is empty."));
            } else if parse_oembed_url(url).is_none() {
                errors.push(format!(
                    "{ctx} video URL is not a recognized YouTube or Vimeo link."
                ));
            }
        }
        Media::LocalVideo {
            lg_mp4,
            sm_mp4,
            poster,
            name,
            ..
        } => {
            if lg_mp4.trim().is_empty() {
                errors.push(format!("{ctx} local video is missing large MP4."));
            } else if !is_valid_url(lg_mp4) {
                errors.push(format!("{ctx} large MP4 url is invalid."));
            }
            if let Some(sm) = sm_mp4 {
                if !sm.trim().is_empty() && !is_valid_url(sm) {
                    errors.push(format!("{ctx} small MP4 url is invalid."));
                }
            }
            if let Some(p) = poster {
                if !p.trim().is_empty() && !is_valid_url(p) {
                    errors.push(format!("{ctx} poster url is invalid."));
                }
            }
            if name.trim().is_empty() {
                errors.push(format!("{ctx} local video is missing accessible name."));
            }
        }
    }
}

fn validate_dd_links(links: &[DdLink], max: usize, ctx: &str, errors: &mut ErrorList) {
    if links.len() > max {
        errors.push(format!(
            "{ctx} has {} links; maximum is {max}.",
            links.len()
        ));
    }
    for (idx, link) in links.iter().enumerate() {
        if link.url.trim().is_empty() || link.label.trim().is_empty() {
            errors.push(format!(
                "{ctx} link {} requires both url and label.",
                idx + 1
            ));
        } else if !is_valid_url(&link.url) {
            errors.push(format!("{ctx} link {} url is invalid.", idx + 1));
        }
    }
}

fn validate_sal_fields(
    _sal: SalAnimation,
    duration: Option<u16>,
    delay: Option<u16>,
    ctx: &str,
    errors: &mut ErrorList,
) {
    if let Some(ms) = duration {
        if !crate::model::is_valid_sal_duration(ms) {
            errors.field("sal_duration");
            errors.push(format!(
                "{ctx} sal_duration {ms} is invalid; use 200–2000 in steps of 50."
            ));
        }
    }
    if let Some(ms) = delay {
        if !crate::model::is_valid_sal_delay(ms) {
            errors.field("sal_delay");
            errors.push(format!(
                "{ctx} sal_delay {ms} is invalid; use 0–1000 in steps of 50."
            ));
        }
    }
}

fn component_sal(component: &SectionComponent) -> Option<(SalAnimation, Option<u16>, Option<u16>)> {
    match component {
        SectionComponent::Alternating(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Card(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Cta(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Filmstrip(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Milestones(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Banner(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Accordion(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Blockquote(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Alert(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Image(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::RichText(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Navigation(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::HeaderSearch(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::HeaderMenu(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Tabs(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Timeline(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::SearchResults(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Headline(c) => Some((c.sal, c.sal_duration, c.sal_delay)),
        SectionComponent::Slider(_)
        | SectionComponent::Modal(_)
        | SectionComponent::Spacer(_)
        | SectionComponent::DataTable(_)
        | SectionComponent::Oembed(_) => None,
    }
}

fn validate_page_dates(page: &crate::model::Page, errors: &mut ErrorList) {
    let dated = page.head.schema_type.is_dated();
    match page
        .head
        .publish_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        None if dated => {
            errors.field("publish_date");
            errors.push(format!("Page '{}' is missing Publish date.", page.id));
        }
        Some(raw) if crate::model::parse_calendar_date(raw).is_none() => {
            errors.field("publish_date");
            errors.push(format!(
                "Page '{}' Publish date must be YYYY-MM-DD.",
                page.id
            ));
        }
        _ => {}
    }
    if let Some(raw) = page
        .head
        .modified_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && crate::model::parse_calendar_date(raw).is_none()
    {
        errors.field("modified_date");
        errors.push(format!(
            "Page '{}' Updated date must be YYYY-MM-DD.",
            page.id
        ));
    }
}

fn validate_author(site: &Site, errors: &mut ErrorList) {
    let needs_author = site
        .pages
        .iter()
        .any(|page| page.head.schema_type.is_dated());
    let name = site
        .author_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if needs_author && name.is_none() {
        errors.locate(IssueNode::Site);
        errors.field("author_name");
        errors.push("Author name is required.");
    }
}

fn validate_ga_measurement_id(raw: Option<&str>, errors: &mut ErrorList) {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    if crate::model::normalize_ga_measurement_id(raw).is_none() {
        errors.locate(IssueNode::Site);
        errors.field("ga_measurement_id");
        errors.push(
            "site.ga_measurement_id must be a GA4 measurement id (G- followed by letters and digits)."
                .to_string(),
        );
    }
}

fn chrome_html_ids(site: &Site) -> std::collections::HashSet<String> {
    let mut ids = std::collections::HashSet::new();
    for section in site
        .header
        .sections
        .iter()
        .chain(site.footer.sections.iter())
    {
        if !section.id.trim().is_empty() {
            ids.insert(section.id.clone());
        }
        for column in &section.columns {
            if !column.id.trim().is_empty() {
                ids.insert(column.id.clone());
            }
        }
    }
    ids
}

fn validate_header(header: &crate::model::DdHeader, errors: &mut ErrorList) {
    errors.locate(IssueNode::Header);
    if header.id.trim().is_empty() {
        errors.field("id");
        errors.push("site.header has empty id.".to_string());
    }
    if header.sections.is_empty() {
        errors.push("site.header must have at least one section.".to_string());
    }
    if let Some(url) = header
        .cta_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !is_valid_url(url) {
            errors.field("cta_url");
            errors.push(format!("site.header CTA URL '{url}' is not a valid URL."));
        }
    }
    if let Some(alert) = &header.alert {
        validate_sal_fields(
            alert.sal,
            alert.sal_duration,
            alert.sal_delay,
            "site.header alert",
            errors,
        );
    }
    let mut chrome_ids = std::collections::HashSet::new();
    for (index, section) in header.sections.iter().enumerate() {
        errors.locate(IssueNode::HeaderSection(index));
        if !section.id.trim().is_empty() && !chrome_ids.insert(section.id.clone()) {
            errors.push(format!(
                "site.header has duplicate section id '{}'.",
                section.id
            ));
        }
        for (column_index, column) in section.columns.iter().enumerate() {
            errors.locate(IssueNode::HeaderColumn {
                section: index,
                column: column_index,
            });
            if column.id.trim().is_empty() {
                errors.push(format!(
                    "site.header section '{}' has a column with empty id.",
                    section.id
                ));
            } else if !chrome_ids.insert(column.id.clone()) {
                errors.push(format!(
                    "site.header has duplicate id '{}' (section '{}' column).",
                    column.id, section.id
                ));
            }
        }
        errors.locate(IssueNode::HeaderSection(index));
        validate_section_context(section, "header", errors);
    }
}

fn validate_footer(footer: &crate::model::DdFooter, errors: &mut ErrorList) {
    errors.locate(IssueNode::Footer);
    if footer.id.trim().is_empty() {
        errors.field("id");
        errors.push("site.footer has empty id.".to_string());
    }
    if footer.sections.is_empty() {
        errors.push("site.footer must have at least one section.".to_string());
    }
    let mut chrome_ids = std::collections::HashSet::new();
    for (index, section) in footer.sections.iter().enumerate() {
        errors.locate(IssueNode::FooterSection(index));
        if !section.id.trim().is_empty() && !chrome_ids.insert(section.id.clone()) {
            errors.push(format!(
                "site.footer has duplicate section id '{}'.",
                section.id
            ));
        }
        for (column_index, column) in section.columns.iter().enumerate() {
            errors.locate(IssueNode::FooterColumn {
                section: index,
                column: column_index,
            });
            if column.id.trim().is_empty() {
                errors.push(format!(
                    "site.footer section '{}' has a column with empty id.",
                    section.id
                ));
            } else if !chrome_ids.insert(column.id.clone()) {
                errors.push(format!(
                    "site.footer has duplicate id '{}' (section '{}' column).",
                    column.id, section.id
                ));
            }
        }
        errors.locate(IssueNode::FooterSection(index));
        validate_section_context(section, "footer", errors);
    }
}

fn validate_section_context(section: &DdSection, scope: &str, errors: &mut ErrorList) {
    validate_sal_fields(
        section.sal,
        section.sal_duration,
        section.sal_delay,
        &format!("site.{} section '{}'", scope, section.id),
        errors,
    );
    for column in &section.columns {
        for component in &column.components {
            if let Some((sal, duration, delay)) = component_sal(component) {
                validate_sal_fields(
                    sal,
                    duration,
                    delay,
                    &format!("site.{} section '{}'", scope, section.id),
                    errors,
                );
            }
        }
    }
}

fn is_valid_url(url: &str) -> bool {
    let v = url.trim();
    if v.is_empty()
        || crate::model::is_scriptable_url(v)
        || crate::model::is_scriptable_url(v.trim_start_matches('/'))
    {
        return false;
    }
    let scheme = crate::model::url_scheme(v);
    let allowed_scheme = matches!(scheme.as_deref(), Some("http" | "https" | "mailto" | "tel"));
    // A relative `.html` path is a page link. A scheme smuggled before `.html`
    // (`javascript:alert(1)//.html`) is not.
    let relative_html = v.ends_with(".html") && scheme.is_none();
    v.starts_with('/')
        || v.starts_with('#')
        || allowed_scheme
        || v.starts_with("assets/")
        || relative_html
}

pub fn validate_site_with_root(site: &Site, root: Option<&std::path::Path>) -> Vec<Issue> {
    let mut errors = ErrorList::carrying(validate_site(site));
    let Some(root) = root else {
        return errors.finish();
    };
    for (page_index, page) in site.pages.iter().enumerate() {
        errors.locate(IssueNode::Page(page_index));
        let refs = collect_image_refs(page);
        for (label, value) in refs {
            check_local_image(root, &label, &value, &mut errors);
        }
        if let Some(og) = page.head.og_image.as_deref() {
            errors.field("og_image");
            check_local_image(
                root,
                &format!("page '{}' og_image", page.id),
                og,
                &mut errors,
            );
        }
    }
    errors.locate(IssueNode::Site);
    errors.field("default_og_image");
    check_local_image(
        root,
        "site default_og_image",
        &site.effective_default_og_image(),
        &mut errors,
    );
    errors.locate(IssueNode::Header);
    collect_region_image_refs(&site.header.sections, "header", root, &mut errors);
    errors.locate(IssueNode::Footer);
    collect_region_image_refs(&site.footer.sections, "footer", root, &mut errors);
    errors.finish()
}

fn collect_region_image_refs(
    sections: &[DdSection],
    region: &str,
    root: &std::path::Path,
    errors: &mut ErrorList,
) {
    let dummy = crate::model::Page {
        id: region.to_string(),
        slug: region.to_string(),
        slug_locked: true,
        head: crate::model::DdHead {
            title: region.to_string(),
            meta_title: None,
            meta_description: None,
            canonical_url: None,
            robots: crate::model::RobotsDirective::NoindexNofollow,
            schema_type: crate::model::SchemaType::WebPage,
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
        nodes: Vec::new(),
    };
    let mut refs = Vec::new();
    for section in sections {
        for column in &section.columns {
            for component in &column.components {
                collect_component_image_refs(&dummy, component, &mut refs);
            }
        }
    }
    for (label, value) in refs {
        check_local_image(root, &label, &value, errors);
    }
}

fn check_local_image(root: &std::path::Path, label: &str, value: &str, errors: &mut ErrorList) {
    let prefix = "assets/images/";
    let v = value.trim_start_matches('/');
    let Some(rest) = v.strip_prefix(prefix) else {
        return;
    };
    let resolved = root.join("source").join("images").join(rest);
    if !resolved.exists() {
        errors.push(format!(
            "Missing local image: {} → {} (expected at source/images/{})",
            label, value, rest
        ));
    }
}

fn collect_image_refs(page: &crate::model::Page) -> Vec<(String, String)> {
    let mut refs: Vec<(String, String)> = Vec::new();
    for node in &page.nodes {
        match node {
            crate::model::PageNode::Hero(hero) => {
                for url in hero.resolved_media().local_asset_urls() {
                    refs.push((format!("page '{}' hero media", page.id), url));
                }
                if let Some(s) = hero.parent_image_mobile.as_deref() {
                    refs.push((
                        format!("page '{}' hero parent_image_mobile", page.id),
                        s.to_string(),
                    ));
                }
                if let Some(s) = hero.parent_image_tablet.as_deref() {
                    refs.push((
                        format!("page '{}' hero parent_image_tablet", page.id),
                        s.to_string(),
                    ));
                }
                if let Some(s) = hero.parent_image_desktop.as_deref() {
                    refs.push((
                        format!("page '{}' hero parent_image_desktop", page.id),
                        s.to_string(),
                    ));
                }
            }
            crate::model::PageNode::Section(section) => {
                for col in &section.columns {
                    for comp in &col.components {
                        collect_component_image_refs(page, comp, &mut refs);
                    }
                }
            }
        }
    }
    refs
}

fn collect_component_image_refs(
    page: &crate::model::Page,
    comp: &crate::model::SectionComponent,
    refs: &mut Vec<(String, String)>,
) {
    use crate::model::SectionComponent::*;
    let lbl = |suffix: &str| format!("page '{}' {}", page.id, suffix);
    match comp {
        Banner(b) => {
            for url in b.resolved_media().local_asset_urls() {
                refs.push((lbl("banner media"), url));
            }
        }
        Cta(c) => refs.push((lbl("cta image"), c.parent_image_url.clone())),
        Image(i) => {
            refs.push((lbl("image"), i.parent_image_url.clone()));
            if let Some(dark) = i
                .parent_image_url_dark
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
            {
                refs.push((lbl("image dark"), dark.to_string()));
            }
        }
        Blockquote(b) => refs.push((lbl("blockquote image"), b.parent_image_url.clone())),
        Card(c) => {
            for (n, item) in c.items.iter().enumerate() {
                refs.push((
                    lbl(&format!("card item {} image", n + 1)),
                    item.child_image_url.clone(),
                ));
            }
        }
        Filmstrip(f) => {
            for (n, item) in f.items.iter().enumerate() {
                refs.push((
                    lbl(&format!("filmstrip item {} image", n + 1)),
                    item.child_image_url.clone(),
                ));
            }
        }
        Slider(s) => {
            for (n, item) in s.items.iter().enumerate() {
                for url in item.resolved_media().local_asset_urls() {
                    refs.push((lbl(&format!("slider item {} media", n + 1)), url));
                }
            }
        }
        Alternating(a) => {
            for (n, item) in a.items.iter().enumerate() {
                for url in item.resolved_media().local_asset_urls() {
                    refs.push((lbl(&format!("alternating item {} media", n + 1)), url));
                }
            }
        }
        Timeline(t) => {
            for (n, item) in t.items.iter().enumerate() {
                if let Some(url) = item
                    .child_image_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    refs.push((
                        lbl(&format!("timeline item {} image", n + 1)),
                        url.to_string(),
                    ));
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{validate_site, validate_site_with_root};
    use crate::model::{CtaClass, DdCta, PageNode, SalAnimation, SectionComponent, Site};

    #[test]
    fn blog_posting_requires_a_real_publish_date_and_an_author() {
        use crate::model::{PageNode, PageTemplate, SchemaType};
        let mut site = Site::starter();
        site.pages.push(crate::model::Page::from_template(
            "Post",
            PageTemplate::BlogPost,
        ));
        if let PageNode::Hero(hero) = &mut site.pages[1].nodes[0] {
            hero.parent_title = "Post".to_string();
        }
        let errors = validate_site(&site);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("Author name is required.")),
            "{errors:?}"
        );
        assert!(
            errors.iter().all(|e| !e.contains("Publish date")),
            "{errors:?}"
        );

        site.author_name = Some("Ada".to_string());
        site.pages[1].head.publish_date = None;
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("missing Publish date")),
            "{errors:?}"
        );

        site.pages[1].head.publish_date = Some("2026-02-31".to_string());
        site.pages[1].head.modified_date = Some("yesterday".to_string());
        let errors = validate_site(&site);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("Publish date must be YYYY-MM-DD")),
            "{errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("Updated date must be YYYY-MM-DD")),
            "{errors:?}"
        );

        site.pages[1].head.schema_type = SchemaType::WebPage;
        site.pages[1].head.publish_date = None;
        site.pages[1].head.modified_date = None;
        site.author_name = None;
        let errors = validate_site(&site);
        assert!(
            errors
                .iter()
                .all(|e| !e.contains("Author name") && !e.contains("Publish date")),
            "{errors:?}"
        );
    }

    #[test]
    fn starter_site_is_valid() {
        let site = Site::starter();
        let errors = validate_site(&site);
        assert!(
            errors.is_empty(),
            "expected no validation errors, got {errors:?}"
        );
    }

    #[test]
    fn ga_measurement_id_rejects_a_pasted_script() {
        let mut site = Site::starter();
        site.ga_measurement_id = Some("<script>alert(1)</script>".to_string());
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("GA4 measurement id")),
            "expected measurement id error, got {errors:?}"
        );
        site.ga_measurement_id = Some("G-ABC123".to_string());
        let errors = validate_site(&site);
        assert!(
            errors.iter().all(|e| !e.contains("GA4 measurement id")),
            "valid id should pass, got {errors:?}"
        );
    }

    #[test]
    fn scriptable_link_urls_fail_validation() {
        let mut site = Site::starter();
        site.header.cta_url = Some("javascript:alert(1)//.html".to_string());
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("CTA URL")),
            "expected CTA URL error, got {errors:?}"
        );
        site.header.cta_url = Some("/contact.html".to_string());
        let errors = validate_site(&site);
        assert!(
            errors.iter().all(|e| !e.contains("URL")),
            "ordinary URLs should pass, got {errors:?}"
        );
    }

    #[test]
    fn cta_subtitle_and_copy_are_optional() {
        let mut site = Site::starter();
        let PageNode::Section(section) = &mut site.pages[0].nodes[1] else {
            panic!("expected starter section");
        };
        section.columns[0]
            .components
            .push(SectionComponent::Cta(DdCta {
                parent_class: CtaClass::TopLeft,
                parent_image_url: "/a.jpg".to_string(),
                parent_image_alt: "alt".to_string(),
                sal: SalAnimation::NoAnimation,
                sal_duration: None,
                sal_delay: None,
                parent_title: "Title".to_string(),
                parent_subtitle: "  ".to_string(),
                parent_copy: "\n".to_string(),
                links: Vec::new(),
                parent_link_url: None,
                parent_link_target: None,
                parent_link_label: None,
            }));
        let errors = validate_site(&site);
        assert!(
            errors.iter().all(|e| !e.contains("dd-cta")),
            "blank subtitle and copy should pass, got {errors:?}"
        );

        {
            let PageNode::Section(section) = &mut site.pages[0].nodes[1] else {
                panic!("expected starter section");
            };
            let SectionComponent::Cta(cta) = &mut section.columns[0].components[0] else {
                panic!("expected cta");
            };
            cta.parent_title.clear();
        }
        let errors = validate_site(&site);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("dd-cta is missing Title.")),
            "empty title should still fail, got {errors:?}"
        );
        assert!(
            errors
                .iter()
                .all(|e| !e.contains("Subtitle") && !e.contains("Copy")),
            "subtitle and copy stay optional, got {errors:?}"
        );
        {
            let PageNode::Section(section) = &mut site.pages[0].nodes[1] else {
                panic!("expected starter section");
            };
            let SectionComponent::Cta(cta) = &mut section.columns[0].components[0] else {
                panic!("expected cta");
            };
            cta.parent_image_alt.clear();
        }
        let errors = validate_site(&site);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("dd-cta is missing Image Alt.")),
            "each empty field is named, got {errors:?}"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.contains("dd-cta is missing Title.")),
            "title stays named alongside image alt, got {errors:?}"
        );
        assert!(
            errors
                .iter()
                .all(|e| !e.contains("missing required fields")),
            "bundled required-field wording is gone, got {errors:?}"
        );
    }

    #[test]
    fn hero_subtitle_is_optional() {
        let baseline = validate_site(&Site::starter());
        let mut site = Site::starter();
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.parent_subtitle = "  ".into();
        }
        assert_eq!(validate_site(&site), baseline);
    }

    #[test]
    fn detects_missing_hero_required_fields() {
        let mut site = Site::starter();
        let page = &mut site.pages[0];
        if let PageNode::Hero(hero) = &mut page.nodes[0] {
            hero.parent_title.clear();
            hero.parent_subtitle.clear();
            hero.parent_image_url.clear();
        }
        let errors = validate_site(&site);
        assert!(errors.iter().any(|e| e.contains("is missing Title.")));
        assert!(!errors.iter().any(|e| e.contains("missing parent_subtitle")));
        assert!(!errors.iter().any(|e| e.contains("Subtitle")));
        assert!(
            !errors
                .iter()
                .any(|e| e.contains("missing parent_image_url"))
        );
    }

    #[test]
    fn detects_duplicate_page_slug() {
        let mut site = Site::starter();
        site.pages.push(site.pages[0].clone());
        let errors = validate_site(&site);
        assert!(errors.iter().any(|e| e.contains("Duplicate page slug")));
    }

    #[test]
    fn detects_unsafe_and_duplicate_hero_id() {
        let mut site = Site::starter();
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.id = Some("not a slug".to_string());
        }
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("unsafe id")),
            "expected unsafe hero id, got {errors:?}"
        );

        let mut site = Site::starter();
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.id = Some("section-1".to_string());
        }
        let errors = validate_site(&site);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("duplicate section id 'section-1'")),
            "expected hero/section id collision, got {errors:?}"
        );
    }

    #[test]
    fn validate_with_root_flags_missing_local_image() {
        let tmp = std::env::temp_dir().join(format!(
            "dd_missing_img_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tmp).unwrap();
        let mut site = Site::starter();
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.parent_image_url = "/assets/images/missing.jpg".to_string();
            hero.parent_image_alt = Some("alt".to_string());
        }
        let errors = validate_site_with_root(&site, Some(&tmp));
        assert!(
            errors.iter().any(|e| e.contains("Missing local image")),
            "expected missing-image error, got: {:?}",
            errors
        );
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn validate_with_root_passes_when_image_exists() {
        let tmp = std::env::temp_dir().join(format!(
            "dd_present_img_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let imgs = tmp.join("source").join("images");
        std::fs::create_dir_all(&imgs).unwrap();
        std::fs::write(imgs.join("hero.jpg"), b"fake").unwrap();
        std::fs::write(imgs.join("og-default.png"), b"fake").unwrap();

        let mut site = Site::starter();
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.parent_image_url = "assets/images/hero.jpg".to_string();
            hero.parent_image_alt = Some("alt".to_string());
        }
        let errors = validate_site_with_root(&site, Some(&tmp));
        assert!(
            errors.iter().all(|e| !e.contains("Missing local image")),
            "no missing-image error expected, got: {:?}",
            errors
        );
        std::fs::remove_dir_all(&tmp).ok();
    }

    #[test]
    fn rejects_unsafe_slug() {
        let mut site = Site::starter();
        site.pages[0].slug = "../etc".to_string();
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("unsafe slug")),
            "expected unsafe slug error, got {errors:?}"
        );
    }

    #[test]
    fn allows_nested_page_slug_and_rejects_index_folder() {
        let mut site = Site::starter();
        site.pages[0].slug = "blog/entry".to_string();
        let errors = validate_site(&site);
        assert!(
            errors.iter().all(|e| !e.contains("unsafe slug")),
            "nested slug should be valid, got {errors:?}"
        );
        site.pages[0].slug = "blog/index".to_string();
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("unsafe slug")),
            "slug ending in index should fail, got {errors:?}"
        );
    }

    fn site_with_nav_item(item: crate::model::NavigationItem) -> Site {
        use crate::model::{
            DdNavigation, NavigationClass, NavigationType, SalAnimation, SectionComponent,
        };
        let mut site = Site::starter();
        let PageNode::Section(section) = &mut site.pages[0].nodes[1] else {
            panic!("starter node 1 expected to be a section");
        };
        section.columns[0].components = vec![SectionComponent::Navigation(DdNavigation {
            parent_type: NavigationType::HeaderNav,
            parent_class: NavigationClass::MainMenu,
            sal: SalAnimation::NoAnimation,
            sal_duration: None,
            sal_delay: None,
            items: vec![item],
        })];
        site
    }

    fn nav_button(url: Option<&str>) -> crate::model::NavigationItem {
        crate::model::NavigationItem {
            child_kind: crate::model::NavigationKind::Button,
            child_link_label: "Let's talk".to_string(),
            child_link_url: url.map(str::to_string),
            child_link_target: Some(crate::model::CardLinkTarget::SelfTarget),
            child_link_css: None,
            items: Vec::new(),
        }
    }

    #[test]
    fn navigation_button_requires_url_like_a_link() {
        let ok = validate_site(&site_with_nav_item(nav_button(Some("/contact-us"))));
        assert!(
            ok.iter().all(|e| !e.contains("dd-navigation item")),
            "button with a URL should pass, got {ok:?}"
        );

        let missing = validate_site(&site_with_nav_item(nav_button(None)));
        assert!(
            missing
                .iter()
                .any(|e| e.contains("(button) is missing URL.")),
            "expected missing URL error, got {missing:?}"
        );
        assert!(
            missing
                .iter()
                .all(|e| !e.contains("must not provide child_link")),
            "button may carry a URL and target, got {missing:?}"
        );
    }

    #[test]
    fn headline_requires_text_and_is_allowed_in_header_and_footer() {
        use crate::model::{DdHeadline, HeadingLevel, SalAnimation, SectionComponent};
        let headline = |text: &str| {
            SectionComponent::Headline(DdHeadline {
                text: text.to_string(),
                heading_level: HeadingLevel::H2,
                custom_css: None,
                sal: SalAnimation::NoAnimation,
                sal_duration: None,
                sal_delay: None,
            })
        };

        let mut blank = Site::starter();
        let PageNode::Section(section) = &mut blank.pages[0].nodes[1] else {
            panic!("starter node 1 expected to be a section");
        };
        section.columns[0].components.push(headline("  "));
        let errors = validate_site(&blank);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("dd-headline") && e.contains("is missing Text.")),
            "blank headline text should fail, got {errors:?}"
        );

        let mut page = Site::starter();
        let PageNode::Section(section) = &mut page.pages[0].nodes[1] else {
            panic!("starter node 1 expected to be a section");
        };
        section.columns[0].components.push(headline("Services"));
        let errors = validate_site(&page);
        assert!(
            errors.iter().all(|e| !e.contains("dd-headline")),
            "a filled page headline should pass, got {errors:?}"
        );

        let mut header = Site::starter();
        header.header.sections[0].columns[0]
            .components
            .push(headline("Services"));
        header.footer.sections[0].columns[0]
            .components
            .push(headline("Services"));
        let errors = validate_site(&header);
        assert!(
            errors.iter().all(|e| !e.contains("disallowed")),
            "header and footer sections accept dd-headline, got {errors:?}"
        );
    }

    #[test]
    fn oembed_requires_a_youtube_or_vimeo_url_inside_a_section() {
        use crate::model::DdOembed;
        let oembed = |url: &str| {
            SectionComponent::Oembed(DdOembed {
                url: url.to_string(),
            })
        };

        let mut blank = Site::starter();
        let PageNode::Section(section) = &mut blank.pages[0].nodes[1] else {
            panic!("starter node 1 expected to be a section");
        };
        section.columns[0].components.push(oembed("  "));
        let errors = validate_site(&blank);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("dd-oembed") && e.contains("is missing Video URL.")),
            "blank oembed url should fail, got {errors:?}"
        );

        let mut unknown = Site::starter();
        let PageNode::Section(section) = &mut unknown.pages[0].nodes[1] else {
            panic!("starter node 1 expected to be a section");
        };
        section.columns[0]
            .components
            .push(oembed("https://example.com/watch"));
        let errors = validate_site(&unknown);
        assert!(
            errors.iter().any(|e| e.contains("YouTube or Vimeo")),
            "unrecognized url should fail, got {errors:?}"
        );

        let mut page = Site::starter();
        let PageNode::Section(section) = &mut page.pages[0].nodes[1] else {
            panic!("starter node 1 expected to be a section");
        };
        section.columns[0]
            .components
            .push(oembed("https://www.youtube.com/watch?v=dQw4w9wgGcQ"));
        let errors = validate_site(&page);
        assert!(
            errors.iter().all(|e| !e.contains("dd-oembed")),
            "a YouTube url in a page section should pass, got {errors:?}"
        );

        let mut chrome = Site::starter();
        chrome.header.sections[0].columns[0]
            .components
            .push(oembed("https://vimeo.com/123456789"));
        chrome.footer.sections[0].columns[0]
            .components
            .push(oembed("https://youtu.be/dQw4w9wgGcQ"));
        let errors = validate_site(&chrome);
        assert!(
            errors.iter().all(|e| !e.contains("dd-oembed")),
            "header and footer sections accept dd-oembed, got {errors:?}"
        );
    }

    #[test]
    fn header_and_footer_sections_allow_spacer() {
        use crate::model::{DdSpacer, SectionComponent, SpacerSize};
        let spacer = SectionComponent::Spacer(DdSpacer {
            size: SpacerSize::Md,
            divider: false,
        });
        let mut site = Site::starter();
        site.header.sections[0].columns[0]
            .components
            .push(spacer.clone());
        site.footer.sections[0].columns[0].components.push(spacer);
        let errors = validate_site(&site);
        assert!(
            errors.iter().all(|e| !e.contains("disallowed")),
            "spacer is allowed in header and footer sections, got {errors:?}"
        );
    }

    #[test]
    fn rejects_invalid_sal_duration() {
        let mut site = Site::starter();
        if let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] {
            hero.sal_duration = Some(225);
        }
        let errors = validate_site(&site);
        assert!(
            errors.iter().any(|e| e.contains("sal_duration 225")),
            "expected sal_duration error, got {errors:?}"
        );
        let issue = errors
            .iter()
            .find(|issue| issue.contains("sal_duration 225"))
            .unwrap();
        assert_eq!(
            issue.target.as_ref().unwrap().field.as_deref(),
            Some("sal_duration")
        );
    }

    #[test]
    fn missing_hero_title_keeps_the_message_and_points_at_the_field() {
        let mut site = Site::starter();
        let PageNode::Hero(hero) = &mut site.pages[0].nodes[0] else {
            panic!("expected starter hero");
        };
        hero.parent_title.clear();
        let issues = validate_site(&site);
        let issue = issues
            .iter()
            .find(|issue| issue.message.contains("hero is missing Title."))
            .expect("hero title issue");
        assert_eq!(format!("{issue}"), issue.message);
        let target = issue.target.as_ref().expect("target");
        assert_eq!(target.node, crate::IssueNode::Hero { page: 0, node: 0 });
        assert_eq!(target.field.as_deref(), Some("parent_title"));
    }
}
