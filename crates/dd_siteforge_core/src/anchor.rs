//! Stable ids that connect an exported block to the outline.
//!
//! The preview page stamps `data-siteforge` with these ids. The browser
//! scrolls to the id the editor selects, and a click sends the id back.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorPlace {
    Page,
    Header,
    Footer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewAnchor {
    Hero(usize),
    Section(usize),
    Column(usize, usize),
    Component(usize, usize, usize),
    Item(usize, usize, usize, usize),
    HeaderRoot,
    HeaderAlert,
    HeaderSection(usize),
    HeaderColumn(usize, usize),
    HeaderComponent(usize, usize, usize),
    HeaderItem(usize, usize, usize, usize),
    FooterRoot,
    FooterSection(usize),
    FooterColumn(usize, usize),
    FooterComponent(usize, usize, usize),
    FooterItem(usize, usize, usize, usize),
}

pub fn hero(node: usize) -> String {
    format!("hero.{node}")
}

pub fn section(place: AnchorPlace, index: usize) -> String {
    match place {
        AnchorPlace::Page => format!("section.{index}"),
        AnchorPlace::Header => format!("header.section.{index}"),
        AnchorPlace::Footer => format!("footer.section.{index}"),
    }
}

pub fn column(place: AnchorPlace, section: usize, column: usize) -> String {
    match place {
        AnchorPlace::Page => format!("column.{section}.{column}"),
        AnchorPlace::Header => format!("header.column.{section}.{column}"),
        AnchorPlace::Footer => format!("footer.column.{section}.{column}"),
    }
}

pub fn component(place: AnchorPlace, section: usize, column: usize, component: usize) -> String {
    match place {
        AnchorPlace::Page => format!("component.{section}.{column}.{component}"),
        AnchorPlace::Header => format!("header.component.{section}.{column}.{component}"),
        AnchorPlace::Footer => format!("footer.component.{section}.{column}.{component}"),
    }
}

pub fn item(
    place: AnchorPlace,
    section: usize,
    column: usize,
    component: usize,
    item: usize,
) -> String {
    match place {
        AnchorPlace::Page => format!("item.{section}.{column}.{component}.{item}"),
        AnchorPlace::Header => format!("header.item.{section}.{column}.{component}.{item}"),
        AnchorPlace::Footer => format!("footer.item.{section}.{column}.{component}.{item}"),
    }
}

pub fn root(place: AnchorPlace) -> &'static str {
    match place {
        AnchorPlace::Page => "",
        AnchorPlace::Header => "header.root",
        AnchorPlace::Footer => "footer.root",
    }
}

pub fn header_alert() -> &'static str {
    "header.alert"
}

pub fn parse(id: &str) -> Option<PreviewAnchor> {
    let parts: Vec<&str> = id.split('.').collect();
    let n = |text: &str| -> Option<usize> {
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        text.parse().ok()
    };
    match parts.as_slice() {
        ["hero", a] => Some(PreviewAnchor::Hero(n(a)?)),
        ["section", a] => Some(PreviewAnchor::Section(n(a)?)),
        ["column", a, b] => Some(PreviewAnchor::Column(n(a)?, n(b)?)),
        ["component", a, b, c] => Some(PreviewAnchor::Component(n(a)?, n(b)?, n(c)?)),
        ["item", a, b, c, d] => Some(PreviewAnchor::Item(n(a)?, n(b)?, n(c)?, n(d)?)),
        ["header", "root"] => Some(PreviewAnchor::HeaderRoot),
        ["header", "alert"] => Some(PreviewAnchor::HeaderAlert),
        ["header", "section", a] => Some(PreviewAnchor::HeaderSection(n(a)?)),
        ["header", "column", a, b] => Some(PreviewAnchor::HeaderColumn(n(a)?, n(b)?)),
        ["header", "component", a, b, c] => {
            Some(PreviewAnchor::HeaderComponent(n(a)?, n(b)?, n(c)?))
        }
        ["header", "item", a, b, c, d] => {
            Some(PreviewAnchor::HeaderItem(n(a)?, n(b)?, n(c)?, n(d)?))
        }
        ["footer", "root"] => Some(PreviewAnchor::FooterRoot),
        ["footer", "section", a] => Some(PreviewAnchor::FooterSection(n(a)?)),
        ["footer", "column", a, b] => Some(PreviewAnchor::FooterColumn(n(a)?, n(b)?)),
        ["footer", "component", a, b, c] => {
            Some(PreviewAnchor::FooterComponent(n(a)?, n(b)?, n(c)?))
        }
        ["footer", "item", a, b, c, d] => {
            Some(PreviewAnchor::FooterItem(n(a)?, n(b)?, n(c)?, n(d)?))
        }
        _ => None,
    }
}

/// Insert `data-siteforge` on the root tag. Header and footer roots prefer
/// the real `<header>` / `<footer>` element when the fragment has chrome
/// before it.
pub fn stamp(html: &str, id: &str) -> String {
    if parse(id).is_none() {
        return html.to_string();
    }
    let at = if id == "footer.root" {
        html.find("<footer")
    } else if id == "header.root" {
        html.find("<header")
    } else {
        None
    };
    insert_attr(html, at, id).unwrap_or_else(|| html.to_string())
}

fn insert_attr(html: &str, prefer: Option<usize>, id: &str) -> Option<String> {
    let start = prefer.or_else(|| first_tag(html))?;
    let end = html[start..].find('>')? + start;
    if html[start..end].contains("data-siteforge=") {
        return Some(html.to_string());
    }
    let mut out = String::with_capacity(html.len() + id.len() + 18);
    out.push_str(&html[..end]);
    out.push_str(" data-siteforge=\"");
    out.push_str(id);
    out.push('"');
    out.push_str(&html[end..]);
    Some(out)
}

/// Stamp each tag that contains `marker`, in order. Extra matches stay as they are.
pub fn stamp_each(html: &str, marker: &str, mut ids: impl Iterator<Item = String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(marker) {
        let Some(end) = rest[at..].find('>') else {
            break;
        };
        let end = at + end;
        let Some(id) = ids.next() else {
            break;
        };
        out.push_str(&rest[..end]);
        if !rest[..end].contains("data-siteforge=") && parse(&id).is_some() {
            out.push_str(" data-siteforge=\"");
            out.push_str(&id);
            out.push('"');
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn first_tag(html: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'<' {
            let rest = &html[index..];
            if !rest.starts_with("</") && !rest.starts_with("<!") && !rest.starts_with("<?") {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchors_round_trip_and_stamp_the_root_tag() {
        let samples = [
            hero(0),
            section(AnchorPlace::Page, 1),
            column(AnchorPlace::Header, 0, 2),
            component(AnchorPlace::Footer, 1, 0, 3),
            item(AnchorPlace::Page, 1, 0, 2, 4),
            root(AnchorPlace::Header).to_string(),
            header_alert().to_string(),
            root(AnchorPlace::Footer).to_string(),
        ];
        for id in samples {
            assert_eq!(parse(&id).map(|_| id.clone()).as_deref(), Some(id.as_str()));
            let html = stamp("<section class=\"dd-hero\">Hi</section>", &id);
            assert!(html.contains(&format!("data-siteforge=\"{id}\"")), "{html}");
            assert!(html.contains("class=\"dd-hero\""), "{html}");
        }
        assert!(parse("hero.0x").is_none());
        assert!(parse("").is_none());
        let footer = stamp(
            "<div class=\"dd-scrolltop\"></div><footer class=\"dd-footer\">x</footer>",
            root(AnchorPlace::Footer),
        );
        assert!(
            footer.contains("<footer class=\"dd-footer\" data-siteforge=\"footer.root\">"),
            "{footer}"
        );
        assert!(
            !footer.contains("dd-scrolltop\" data-siteforge"),
            "{footer}"
        );
        let card = stamp_each(
            "<div class=\"dd-card__items\"><div class=\"dd-card__item l-box\"></div><div class=\"dd-card__item l-box\"></div></div>",
            "dd-card__item l-box",
            [
                item(AnchorPlace::Page, 0, 0, 0, 0),
                item(AnchorPlace::Page, 0, 0, 0, 1),
            ]
            .into_iter(),
        );
        assert!(card.contains("data-siteforge=\"item.0.0.0.0\""), "{card}");
        assert!(card.contains("data-siteforge=\"item.0.0.0.1\""), "{card}");
        assert!(!card.contains("dd-card__items\" data-siteforge"), "{card}");
    }
}
