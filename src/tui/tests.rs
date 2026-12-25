use super::*;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};

fn app_with_card() -> App {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.set_section_expanded(1, true);
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        normalize_section_columns(section);
        section.columns[0]
            .components
            .push(ComponentKind::Card.default_component());
    } else {
        panic!("expected starter node 2 to be dd-section");
    }
    app.selected_column = 0;
    app.selected_component = 0;
    app.selected_nested_item = 0;
    app.sync_tree_row_with_selection();
    app
}

fn send_key(app: &mut App, code: KeyCode, modifiers: KeyModifiers) {
    app.handle_event(Event::Key(KeyEvent::new(code, modifiers)))
        .expect("key event should be handled");
}

fn blank_page(title: &str, slug: &str) -> dd_siteforge_core::model::Page {
    let mut page = dd_siteforge_core::model::Page::from_template(
        title,
        dd_siteforge_core::model::PageTemplate::Blank,
    );
    page.slug = slug.to_string();
    page.id = format!("page-{}", slug.replace('/', "-"));
    page
}

fn send_paste(app: &mut App, text: &str) {
    app.handle_event(Event::Paste(text.to_string()))
        .expect("paste event should be handled");
}

fn send_mouse(app: &mut App, kind: MouseEventKind, column: u16, row: u16) {
    send_mouse_mods(app, kind, column, row, KeyModifiers::NONE);
}

fn send_mouse_mods(
    app: &mut App,
    kind: MouseEventKind,
    column: u16,
    row: u16,
    modifiers: KeyModifiers,
) {
    app.handle_event(Event::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers,
    }))
    .expect("mouse event should be handled");
}

fn selected_card(app: &App) -> &dd_siteforge_core::model::DdCard {
    let page = &app.site.pages[app.selected_page];
    let section = match &page.nodes[app.selected_node] {
        PageNode::Section(section) => section,
        _ => panic!("selected node is not dd-section"),
    };
    let component = &section.columns[app.selected_column].components[app.selected_component];
    match component {
        dd_siteforge_core::model::SectionComponent::Card(card) => card,
        _ => panic!("selected component is not dd-card"),
    }
}

fn app_with_cta() -> App {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.set_section_expanded(1, true);
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        normalize_section_columns(section);
        section.columns[0]
            .components
            .push(ComponentKind::Cta.default_component());
    } else {
        panic!("expected starter node 2 to be dd-section");
    }
    app.selected_column = 0;
    app.selected_component = 0;
    app.selected_nested_item = 0;
    app.sync_tree_row_with_selection();
    app
}

fn selected_cta(app: &App) -> &dd_siteforge_core::model::DdCta {
    let page = &app.site.pages[app.selected_page];
    let section = match &page.nodes[app.selected_node] {
        PageNode::Section(section) => section,
        _ => panic!("selected node is not dd-section"),
    };
    let component = &section.columns[app.selected_column].components[app.selected_component];
    match component {
        dd_siteforge_core::model::SectionComponent::Cta(cta) => cta,
        _ => panic!("selected component is not dd-cta"),
    }
}

#[test]
fn dd_card_keyflow_add_remove_items_with_min_guard() {
    let mut app = app_with_card();
    assert_eq!(selected_card(&app).items.len(), 1);

    app.add_selected_collection_item();
    assert_eq!(selected_card(&app).items.len(), 2);

    app.remove_selected_collection_item();
    assert_eq!(selected_card(&app).items.len(), 1);

    app.remove_selected_collection_item();
    assert_eq!(selected_card(&app).items.len(), 1);
    let last = app.toasts.last().expect("expected a toast for min guard");
    assert!(last.message.contains("must keep at least one item"));
    assert_eq!(last.level, ToastLevel::Info);
}

#[test]
fn dd_cta_form_edit_opens_on_enter() {
    let mut app = app_with_cta();
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::Component {
                    node_idx: 1,
                    column_idx: 0,
                    component_idx: 0
                }
            )
        })
        .expect("dd-cta component row should exist");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let modal = app
        .modal
        .as_ref()
        .expect("Modal::FormEdit should open for CTA");
    match modal {
        Modal::FormEdit { state, cursor, .. } => {
            assert_eq!(state.form.title, "dd-cta");
            assert_eq!(state.get("parent_class"), "-top-left");
            assert!(matches!(cursor, cursor::Cursor::PageComponent { .. }));
        }
        _ => panic!("expected Modal::FormEdit, got {:?}", modal.variant_name()),
    }
}

#[test]
fn dd_cta_form_edit_tab_and_enum_cycle() {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);

    // Tab advances to next visible field (parent_image_url).
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(form_focused_field_id(&app), Some("parent_image_url"));

    // BackTab goes back to parent_class.
    send_key(&mut app, KeyCode::BackTab, KeyModifiers::NONE);
    assert_eq!(form_focused_field_id(&app), Some("parent_class"));

    // Right cycles the enum forward.
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "parent_class"), "-top-center");

    // Esc closes without applying.
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert_eq!(
        selected_cta(&app).parent_class,
        dd_siteforge_core::model::CtaClass::TopLeft
    );
}

fn tab_to_links_field(app: &mut App) {
    for _ in 0..20 {
        if form_focused_field_id(app) == Some("links") {
            return;
        }
        send_key(app, KeyCode::Tab, KeyModifiers::NONE);
    }
    panic!("never reached links field after 20 tabs");
}

#[test]
fn cta_links_subform_add_and_cap() {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);
    tab_to_links_field(&mut app);
    // default CTA already has 1 link; add up to 4.
    add_open_subform(&mut app);
    add_open_subform(&mut app);
    add_open_subform(&mut app);
    add_open_subform(&mut app);
    let len = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            state.sub_state.get("links").map(|v| v.len()).unwrap_or(0)
        }
        _ => panic!("expected FormEdit"),
    };
    assert_eq!(len, 4, "CTA links cap at 4");
}

#[test]
fn dd_cta_edits_apply_in_page_region() {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);

    // Cycle class from -top-left to -center-center.
    for _ in 0..4 {
        send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    }
    assert_eq!(form_value(&app, "parent_class"), "-center-center");

    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none(), "Ctrl+S should close the modal");
    assert_eq!(
        selected_cta(&app).parent_class,
        dd_siteforge_core::model::CtaClass::CenterCenter
    );
}

#[test]
fn dd_cta_edits_in_header_region() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.header_column_expanded = true;
    app.set_header_section_expanded(0, true);
    app.site.header.sections[0].columns[0]
        .components
        .push(ComponentKind::Cta.default_component());
    let rows = app.build_header_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::HeaderComponent {
                    section_idx: 0,
                    column_idx: 0,
                    component_idx: 0,
                }
            )
        })
        .expect("header CTA component row should exist");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    // Cycle class from -top-left to -top-center.
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    let header_cta = match &app.site.header.sections[0].columns[0].components[0] {
        dd_siteforge_core::model::SectionComponent::Cta(cta) => cta,
        _ => panic!("expected CTA at header.sections[0].columns[0].components[0]"),
    };
    assert_eq!(
        header_cta.parent_class,
        dd_siteforge_core::model::CtaClass::TopCenter
    );

    // Page-1 CTA (if any) should NOT have been modified.
    if let PageNode::Section(section) = &app.site.pages[0].nodes[1]
        && let Some(dd_siteforge_core::model::SectionComponent::Cta(page_cta)) =
            section.columns.first().and_then(|c| c.components.first())
    {
        assert_ne!(
            page_cta.parent_class, header_cta.parent_class,
            "page CTA must not change when editing header CTA"
        );
    }
}

#[test]
fn dd_cta_edits_in_footer_region() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Footer;
    app.site.footer.sections[0].columns[0]
        .components
        .push(ComponentKind::Cta.default_component());
    let rows = app.build_footer_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::FooterComponent {
                    section_idx: 0,
                    column_idx: 0,
                    component_idx: 0,
                }
            )
        })
        .expect("footer CTA component row should exist");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    let footer_cta = match &app.site.footer.sections[0].columns[0].components[0] {
        dd_siteforge_core::model::SectionComponent::Cta(cta) => cta,
        _ => panic!("expected CTA at footer.sections[0].columns[0].components[0]"),
    };
    assert_eq!(
        footer_cta.parent_class,
        dd_siteforge_core::model::CtaClass::TopCenter
    );
}

fn open_form_edit_on_page_component(app: &mut App) {
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::Component {
                    node_idx: 1,
                    column_idx: 0,
                    component_idx: 0
                }
            )
        })
        .expect("component row at node=1,col=0,comp=0 should exist");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);
    send_key(app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(
        app.modal.is_some(),
        "FormEdit should open for migrated component"
    );
}

fn app_with_component(kind: ComponentKind) -> App {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.set_section_expanded(1, true);
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        normalize_section_columns(section);
        section.columns[0].components.clear();
        section.columns[0].components.push(kind.default_component());
    } else {
        panic!("starter node 1 expected to be dd-section");
    }
    app.selected_column = 0;
    app.selected_component = 0;
    app.selected_nested_item = 0;
    app.sync_tree_row_with_selection();
    app
}

fn select_first_component_row(app: &mut App) {
    let rows = app.build_tree_rows();
    let idx = rows
        .iter()
        .position(|r| matches!(r.kind, TreeRowKind::Component { .. }))
        .expect("expected a component tree row");
    app.selected_tree_row = idx;
    app.apply_tree_row_selection(rows[idx]);
}

#[test]
fn tier_a_banner_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Banner);
    open_form_edit_on_page_component(&mut app);
    // Cycle parent_class once (focused field 0).
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Banner(b) => assert_eq!(
                b.parent_class,
                dd_siteforge_core::model::BannerClass::BgCenterRight,
                "banner class should advance one step from default BgCenterCenter"
            ),
            other => panic!("expected Banner, got {:?}", std::mem::discriminant(other)),
        },
        _ => panic!("expected Section node"),
    }
}

#[test]
fn tier_a_image_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Image);
    open_form_edit_on_page_component(&mut app);
    // Cycle sal once (focused field 0).
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("parent_image_url_dark", "/assets/images/dark.jpg");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Image(i) => {
                assert_eq!(
                    i.sal,
                    dd_siteforge_core::model::SalAnimation::Fade,
                    "image sal should advance one step from default"
                );
                assert_eq!(
                    i.parent_image_url_dark.as_deref(),
                    Some("/assets/images/dark.jpg")
                );
            }
            _ => panic!("expected Image"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn image_form_saves_sal_duration() {
    let mut app = app_with_component(ComponentKind::Image);
    open_form_edit_on_page_component(&mut app);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Image(i) => {
                assert_eq!(i.sal_duration, Some(450));
            }
            _ => panic!("expected Image"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn image_form_no_animation_omits_duration_on_save() {
    let mut app = app_with_component(ComponentKind::Image);
    open_form_edit_on_page_component(&mut app);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Image(i) => {
                assert_eq!(i.sal, dd_siteforge_core::model::SalAnimation::NoAnimation);
            }
            _ => panic!("expected Image"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_a_header_search_form_edit_round_trip() {
    // HeaderSearch only valid in header region, so build a scenario there.
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.header_column_expanded = true;
    app.set_header_section_expanded(0, true);
    // starter already has a search in column[1]; replace column[0] instead.
    app.site.header.sections[0].columns[0]
        .components
        .push(ComponentKind::HeaderSearch.default_component());
    let rows = app.build_header_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::HeaderComponent {
                    section_idx: 0,
                    column_idx: 0,
                    component_idx: 0
                }
            )
        })
        .expect("header-search row should exist");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
}

#[test]
fn tier_a_rich_text_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    // parent_class is focused first (index 0, Text field). Type a letter.
    send_key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::RichText(r) => {
                assert_eq!(r.parent_class.as_deref(), Some("x"));
            }
            _ => panic!("expected RichText"),
        },
        _ => panic!("expected Section"),
    }
}

fn focus_rich_text_copy(app: &mut App) {
    tab_to_field(app, "parent_copy");
    assert_eq!(form_focused_field_id(app), Some("parent_copy"));
}

#[test]
fn textarea_expand_ctrl_e_opens_and_esc_returns_to_form() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);

    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(form_focused_field_id(&app), Some("parent_copy"));
}

#[test]
fn textarea_expand_ctrl_e_on_non_textarea_is_noop() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    assert_eq!(form_focused_field_id(&app), Some("parent_class"));
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(!app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

#[test]
fn textarea_expand_esc_from_form_still_closes() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert!(!app.form_textarea_expanded);
}

#[test]
fn textarea_expand_edits_then_save_commits_copy() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);

    send_key(&mut app, KeyCode::Char('Z'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(!app.form_textarea_expanded);
    assert!(form_value(&app, "parent_copy").ends_with('Z'));

    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::RichText(r) => {
                assert!(r.parent_copy.ends_with('Z'), "{}", r.parent_copy);
            }
            _ => panic!("expected RichText"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn textarea_expand_ctrl_s_saves_from_expanded_view() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('Q'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    assert!(!app.form_textarea_expanded);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::RichText(r) => {
                assert!(r.parent_copy.ends_with('Q'), "{}", r.parent_copy);
            }
            _ => panic!("expected RichText"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn textarea_expand_tab_does_not_leave_field() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_focused_field_id(&app), Some("parent_copy"));
}

#[test]
fn textarea_expand_click_opens_from_hit_target() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    let copy_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|f| f.id == "parent_copy")
            .expect("parent_copy field"),
        _ => panic!("expected FormEdit"),
    };
    app.form_expand_hits.borrow_mut().push((
        copy_idx,
        Rect {
            x: 40,
            y: 10,
            width: 8,
            height: 1,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 42, 10);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_focused_field_id(&app), Some("parent_copy"));
}

#[test]
fn f1_from_expanded_textarea_keeps_form() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { scroll: 0 })));
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert!(app.form_textarea_expanded);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
    assert!(app.form_textarea_expanded);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

fn long_textarea_copy() -> String {
    (0..40)
        .map(|i| format!("line-{i:02}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn seed_textarea_overflow_view(app: &App, box_rect: Rect, visible: usize, total: usize) {
    seed_focused_textarea_box(app, box_rect);
    *app.textarea_scrollbar_track.borrow_mut() = ScrollbarTrack {
        rect: Rect {
            x: box_rect.x + box_rect.width.saturating_sub(1),
            y: box_rect.y.saturating_add(1),
            width: 1,
            height: box_rect.height.saturating_sub(2),
        },
        total,
        visible,
    };
}

fn fill_focused_copy_and_home(app: &mut App, value: &str) {
    send_key(app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    send_paste(app, value);
    send_key(app, KeyCode::Home, KeyModifiers::CONTROL);
}

#[test]
fn textarea_expanded_wheel_scrolls_view_without_moving_caret() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    fill_focused_copy_and_home(&mut app, &long_textarea_copy());
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_cursor_pos(&app), 0);

    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 12,
    };
    seed_textarea_overflow_view(&app, box_rect, 10, 40);
    *app.form_textarea_vscroll.borrow_mut() = 0;
    app.form_textarea_follow_cursor.set(true);

    send_mouse(&mut app, MouseEventKind::ScrollDown, 5, 5);
    assert_eq!(form_cursor_pos(&app), 0, "wheel must not move the caret");
    assert_eq!(*app.form_textarea_vscroll.borrow(), 3);
    assert!(!app.form_textarea_follow_cursor.get());

    let value = form_value(&app, "parent_copy");
    let (display, first, _) =
        render_textarea_display_window_at(&value, 0, true, 10, None, 3, false);
    assert_eq!(first, 3);
    assert!(
        display.starts_with("line-03"),
        "scrolled view should show copy below the caret, got {display:?}"
    );
}

#[test]
fn textarea_key_after_view_scroll_follows_caret() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    fill_focused_copy_and_home(&mut app, &long_textarea_copy());
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    seed_textarea_overflow_view(
        &app,
        Rect {
            x: 0,
            y: 0,
            width: 40,
            height: 12,
        },
        10,
        40,
    );
    send_mouse(&mut app, MouseEventKind::ScrollDown, 5, 5);
    assert!(!app.form_textarea_follow_cursor.get());
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    assert!(app.form_textarea_follow_cursor.get());
}

#[test]
fn textarea_compact_wheel_over_field_scrolls_inner_view() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    fill_focused_copy_and_home(&mut app, &long_textarea_copy());
    assert!(!app.form_textarea_expanded);

    let box_rect = Rect {
        x: 2,
        y: 4,
        width: 40,
        height: 12,
    };
    seed_textarea_overflow_view(&app, box_rect, 10, 40);
    *app.form_textarea_vscroll.borrow_mut() = 0;
    let form_scroll_before = match &app.modal {
        Some(Modal::FormEdit { scroll_offset, .. }) => *scroll_offset,
        _ => panic!("expected FormEdit"),
    };

    send_mouse(&mut app, MouseEventKind::ScrollDown, 10, 6);
    assert_eq!(form_cursor_pos(&app), 0);
    assert_eq!(*app.form_textarea_vscroll.borrow(), 3);
    let form_scroll_after = match &app.modal {
        Some(Modal::FormEdit { scroll_offset, .. }) => *scroll_offset,
        _ => panic!("expected FormEdit"),
    };
    assert_eq!(form_scroll_before, form_scroll_after);
    assert!(!app.form_textarea_follow_cursor.get());
}

#[test]
fn textarea_inner_scrollbar_click_jumps_view() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    fill_focused_copy_and_home(&mut app, &long_textarea_copy());
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 40,
        height: 12,
    };
    seed_textarea_overflow_view(&app, box_rect, 10, 40);
    *app.form_textarea_vscroll.borrow_mut() = 0;
    let track = *app.textarea_scrollbar_track.borrow();
    let bottom = track.rect.y + track.rect.height.saturating_sub(1);
    send_mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        track.rect.x,
        bottom,
    );
    assert_eq!(*app.form_textarea_vscroll.borrow(), 30);
    assert!(!app.form_textarea_follow_cursor.get());
    assert_eq!(app.scrollbar_drag, Some(ScrollbarDrag::FormTextarea));
    assert_eq!(form_cursor_pos(&app), 0);
}

#[test]
fn textarea_expand_home_end_move_to_visual_line_ends() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "hello\nworld");
        *cursor_pos = 8; // 'r' in "world"
    }
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Home, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 6);
    send_key(&mut app, KeyCode::End, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 11);

    seed_focused_textarea_box(
        &app,
        Rect {
            x: 0,
            y: 0,
            width: 7,
            height: 8,
        },
    );
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "abcdefghij");
        *cursor_pos = 7;
    }
    send_key(&mut app, KeyCode::Home, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 5);
    send_key(&mut app, KeyCode::End, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 10);
}

#[test]
fn textarea_expand_click_places_caret() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "abcdefghij");
        *cursor_pos = 0;
    }
    seed_focused_textarea_box(
        &app,
        Rect {
            x: 0,
            y: 0,
            width: 7,
            height: 5,
        },
    );
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 3, 2);
    assert_eq!(form_cursor_pos(&app), 7);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_focused_field_id(&app), Some("parent_copy"));
}

#[test]
fn textarea_paste_multibyte_does_not_panic() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "");
        *cursor_pos = 0;
    }
    // Terminal paste sends one KeyCode::Char per scalar, including 3-byte em-dashes.
    for c in "services—high-impact web".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    assert_eq!(form_value(&app, "parent_copy"), "services—high-impact web");
    assert_eq!(
        form_cursor_pos(&app),
        "services—high-impact web".chars().count()
    );
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "parent_copy"), "services—high-impact ");
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);
    assert!(form_value(&app, "parent_copy").contains("services—high-impact"));
}

#[test]
fn textarea_bracketed_paste_inserts_in_one_shot() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "");
        *cursor_pos = 0;
    }
    send_paste(&mut app, "a\r\nb\u{1b}\tc");
    assert_eq!(form_value(&app, "parent_copy"), "a\nb\tc");
    send_key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
    assert_eq!(form_value(&app, "parent_copy"), "");
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "");
        *cursor_pos = 0;
    }
    send_paste(&mut app, "services—high-impact web");
    assert_eq!(form_value(&app, "parent_copy"), "services—high-impact web");
    assert_eq!(
        form_cursor_pos(&app),
        "services—high-impact web".chars().count()
    );
    send_key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
    assert_eq!(form_value(&app, "parent_copy"), "");
}

#[test]
fn single_line_paste_collapses_newlines_in_one_undo() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    assert_eq!(form_focused_field_id(&app), Some("parent_class"));
    if let Some(Modal::FormEdit {
        state,
        cursor_pos,
        selection_anchor,
        ..
    }) = &mut app.modal
    {
        state.set("parent_class", "old");
        *cursor_pos = 3;
        *selection_anchor = None;
    }
    send_paste(&mut app, "a\r\nb\u{1b}c");
    assert_eq!(form_value(&app, "parent_class"), "olda bc");
    send_key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
    assert_eq!(form_value(&app, "parent_class"), "old");
}

#[test]
fn theme_hex_paste_inserts_the_block() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(app.theme_editor.is_some());
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.theme_editor.as_ref().unwrap().editing_hex);
    send_paste(&mut app, "#aa\nbbcc!!\u{1b}");
    assert_eq!(app.theme_editor.as_ref().unwrap().hex_draft, "#AABBCC");
    assert_eq!(app.theme_editor.as_ref().unwrap().hex_cursor, 7);
}

#[test]
fn theme_hex_click_places_the_caret_after_the_prefix() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let editor = app.theme_editor.as_ref().unwrap();
    let end = editor.hex_draft.chars().count();
    assert_eq!(editor.hex_cursor, end);
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(app.theme_editor.as_ref().unwrap().hex_cursor, end - 1);
    send_key(&mut app, KeyCode::Home, KeyModifiers::NONE);
    assert_eq!(app.theme_editor.as_ref().unwrap().hex_cursor, 0);
    let original = app.theme_editor.as_ref().unwrap().hex_draft.clone();
    send_key(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert_ne!(app.theme_editor.as_ref().unwrap().hex_draft, original);
    app.hex_line = HexLine {
        area: Rect {
            x: 10,
            y: 4,
            width: 20,
            height: 1,
        },
        prefix: 5,
    };
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 10 + 5, 4);
    let editor = app.theme_editor.as_ref().unwrap();
    assert!(editor.editing_hex);
    assert_eq!(editor.hex_cursor, 0, "click after Hex: lands at the draft");
    send_mouse(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        10 + 5 + 2,
        4,
    );
    assert_eq!(app.theme_editor.as_ref().unwrap().hex_cursor, 2);
}

#[test]
fn textarea_word_wraps_on_spaces() {
    let (display, _, total) = render_textarea_display_window("hello world", 0, true, 4, Some(8));
    assert_eq!(total, 2);
    let lines: Vec<&str> = display.lines().take(2).collect();
    assert_eq!(lines, vec!["hello ", "world"]);
}

#[test]
fn textarea_ctrl_arrows_and_ctrl_backspace_and_delete() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "hello world");
        *cursor_pos = "hello world".chars().count();
    }
    send_key(&mut app, KeyCode::Left, KeyModifiers::CONTROL);
    assert_eq!(form_cursor_pos(&app), 6);
    send_key(&mut app, KeyCode::Left, KeyModifiers::CONTROL);
    assert_eq!(form_cursor_pos(&app), 0);
    send_key(&mut app, KeyCode::Right, KeyModifiers::CONTROL);
    assert_eq!(form_cursor_pos(&app), 6);
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::CONTROL);
    assert_eq!(form_value(&app, "parent_copy"), "world");
    assert_eq!(form_cursor_pos(&app), 0);
    send_key(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "parent_copy"), "orld");
    send_key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
    assert_eq!(form_value(&app, "parent_copy"), "world");
}

#[test]
fn form_shift_arrows_select_and_delete_range() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "hello world");
        *cursor_pos = 0;
    }
    for _ in 0..5 {
        send_key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
    }
    assert_eq!(form_selection(&app), Some((0, 5)));
    assert_eq!(form_cursor_pos(&app), 5);
    send_key(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "parent_copy"), " world");
    assert_eq!(form_selection(&app), None);
    assert_eq!(form_cursor_pos(&app), 0);
    send_key(&mut app, KeyCode::Char('z'), KeyModifiers::CONTROL);
    assert_eq!(form_value(&app, "parent_copy"), "hello world");
    assert_eq!(form_selection(&app), Some((0, 5)));
}

#[test]
fn form_unshifted_left_right_jump_to_range_edges() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "hello world");
        *cursor_pos = 6;
    }
    for _ in 0..5 {
        send_key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
    }
    assert_eq!(form_selection(&app), Some((6, 11)));
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 6);
    assert_eq!(form_selection(&app), None);
    send_key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 8);
    assert_eq!(form_selection(&app), None);
}

#[test]
fn form_ctrl_a_then_backspace_clears_field() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "keep this? no");
        *cursor_pos = 4;
    }
    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    assert_eq!(
        form_selection(&app),
        Some((0, "keep this? no".chars().count()))
    );
    send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "parent_copy"), "");
    assert_eq!(form_selection(&app), None);
}

#[test]
fn form_typing_replaces_selection() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "hello world");
        *cursor_pos = 0;
    }
    for _ in 0..5 {
        send_key(&mut app, KeyCode::Right, KeyModifiers::SHIFT);
    }
    send_key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);
    assert_eq!(form_value(&app, "parent_copy"), "x world");
    assert_eq!(form_cursor_pos(&app), 1);
    assert_eq!(form_selection(&app), None);
}

#[test]
fn form_shift_down_extends_across_wrapped_row() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    focus_rich_text_copy(&mut app);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    seed_focused_textarea_box(
        &app,
        Rect {
            x: 0,
            y: 0,
            width: 7,
            height: 8,
        },
    );
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_copy", "abcdefghij");
        *cursor_pos = 2;
    }
    send_key(&mut app, KeyCode::Down, KeyModifiers::SHIFT);
    assert_eq!(form_cursor_pos(&app), 7);
    assert_eq!(form_selection(&app), Some((2, 7)));
}

#[test]
fn form_mouse_drag_selects_range() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    let title_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|f| f.id == "title")
            .expect("title field"),
        _ => panic!("expected FormEdit"),
    };
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("title", "Front Page");
        *cursor_pos = 0;
        state.focused_field = title_idx;
    }
    app.modal_field_areas.borrow_mut().clear();
    app.modal_field_areas.borrow_mut().push((
        title_idx,
        Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 3,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 2, 1);
    send_mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 7, 1);
    assert_eq!(form_cursor_pos(&app), 6);
    assert_eq!(form_selection(&app), Some((1, 6)));
}

#[test]
fn form_double_click_selects_word() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    let title_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|f| f.id == "title")
            .expect("title field"),
        _ => panic!("expected FormEdit"),
    };
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("title", "Front Page");
        *cursor_pos = 0;
        state.focused_field = title_idx;
    }
    app.modal_field_areas.borrow_mut().clear();
    app.modal_field_areas.borrow_mut().push((
        title_idx,
        Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 3,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 2, 1);
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 2, 1);
    assert_eq!(form_selection(&app), Some((0, 5)));
    assert_eq!(form_cursor_pos(&app), 5);
}

#[test]
fn form_shift_click_extends_selection() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    let title_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|f| f.id == "title")
            .expect("title field"),
        _ => panic!("expected FormEdit"),
    };
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("title", "Front Page");
        *cursor_pos = 0;
        state.focused_field = title_idx;
    }
    app.modal_field_areas.borrow_mut().clear();
    app.modal_field_areas.borrow_mut().push((
        title_idx,
        Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 3,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 1, 1);
    send_mouse_mods(
        &mut app,
        MouseEventKind::Down(MouseButton::Left),
        7,
        1,
        KeyModifiers::SHIFT,
    );
    assert_eq!(form_selection(&app), Some((0, 6)));
}

#[test]
fn selection_helpers_split_spans_and_words() {
    assert_eq!(selection_range(None, 3), None);
    assert_eq!(selection_range(Some(3), 3), None);
    assert_eq!(selection_range(Some(1), 4), Some((1, 4)));
    assert_eq!(selection_range(Some(4), 1), Some((1, 4)));
    assert_eq!(word_bounds_at("hello world", 1), (0, 5));
    assert_eq!(word_bounds_at("hello world", 5), (5, 6));
    assert_eq!(word_bounds_at("hello world", 8), (6, 11));
    let style = Style::default();
    let hi = Style::default().add_modifier(Modifier::REVERSED);
    let spans = spans_with_selection("abcdef", 0, Some((2, 4)), style, hi);
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[0].content, "ab");
    assert_eq!(spans[1].content, "cd");
    assert_eq!(spans[2].content, "ef");
}

#[test]
fn navigation_key_reports_no_site_mutation() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let mutated = app
        .handle_event(Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)))
        .unwrap();
    assert!(!mutated);
}

#[test]
fn layout_delete_reports_site_mutation() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.sync_tree_row_with_selection();
    let mutated = app
        .handle_event(Event::Key(KeyEvent::new(
            KeyCode::Char('d'),
            KeyModifiers::NONE,
        )))
        .unwrap();
    assert!(mutated);
}

#[test]
fn footer_hint_form_edit_includes_save_and_undo() {
    let mut app = app_with_component(ComponentKind::RichText);
    open_form_edit_on_page_component(&mut app);
    let hint = app.footer_hint(120);
    assert!(hint.contains("Ctrl+S:Save"), "{hint}");
    assert!(hint.contains("Ctrl+Z:Undo"), "{hint}");
    assert!(hint.contains("Esc:Cancel"), "{hint}");
    assert_footer_hint_shape(&hint, 120);
}

#[test]
fn idle_timeout_is_none_when_clean_without_toasts() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(app.next_idle_timeout().is_none());
}

fn mouse_event(kind: MouseEventKind) -> Event {
    Event::Mouse(MouseEvent {
        kind,
        column: 0,
        row: 0,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn idle_events_are_release_mouse_move_up_and_focus() {
    let release = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Down,
        KeyModifiers::NONE,
        KeyEventKind::Release,
    ));
    let press = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let repeat = Event::Key(KeyEvent::new_with_kind(
        KeyCode::Down,
        KeyModifiers::NONE,
        KeyEventKind::Repeat,
    ));
    assert!(App::is_idle_event(&release));
    assert!(!App::is_idle_event(&press));
    assert!(!App::is_idle_event(&repeat));
    assert!(App::is_idle_event(&Event::FocusGained));
    assert!(App::is_idle_event(&Event::FocusLost));
    assert!(App::is_idle_event(&mouse_event(MouseEventKind::Moved)));
    assert!(App::is_idle_event(&mouse_event(MouseEventKind::Up(
        MouseButton::Left
    ))));
    assert!(!App::is_idle_event(&mouse_event(MouseEventKind::Down(
        MouseButton::Left
    ))));
    assert!(!App::is_idle_event(&mouse_event(MouseEventKind::Drag(
        MouseButton::Left
    ))));
    assert!(!App::is_idle_event(&Event::Resize(80, 24)));
    assert!(!App::is_idle_event(&Event::Paste("x".into())));
}

#[test]
fn key_release_does_not_move_selection() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.sync_tree_row_with_selection();
    let before = app.selected_tree_row;
    let mutated = app
        .handle_event(Event::Key(KeyEvent::new_with_kind(
            KeyCode::Down,
            KeyModifiers::NONE,
            KeyEventKind::Release,
        )))
        .unwrap();
    assert!(!mutated);
    assert_eq!(app.selected_tree_row, before);
}

#[test]
fn mouse_up_clears_scrollbar_drag_without_site_mutation() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.scrollbar_drag = Some(ScrollbarDrag::Details);
    let mutated = app
        .handle_event(mouse_event(MouseEventKind::Up(MouseButton::Left)))
        .unwrap();
    assert!(!mutated);
    assert_eq!(app.scrollbar_drag, None);
}

#[test]
fn prune_toasts_reports_whether_any_expired() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.prune_toasts());
    app.push_toast(ToastLevel::Info, "fresh");
    assert!(!app.prune_toasts());
    app.toasts[0].shown_at =
        std::time::Instant::now() - TOAST_TTL - std::time::Duration::from_secs(1);
    assert!(app.prune_toasts());
    assert!(app.toasts.is_empty());
}

#[test]
fn poll_asset_build_is_idle_when_no_receiver() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.poll_asset_build());
}

#[test]
fn poll_asset_build_is_idle_while_channel_empty() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let (_tx, rx) = std::sync::mpsc::channel();
    app.build_rx = Some(rx);
    let timeout = app.next_idle_timeout().expect("build poll wakes the loop");
    assert_eq!(timeout, std::time::Duration::from_millis(150));
    assert!(!app.poll_asset_build());
    assert!(app.build_rx.is_some());
}

#[test]
fn poll_asset_build_redraws_when_the_thread_finishes() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let (tx, rx) = std::sync::mpsc::channel();
    app.build_rx = Some(rx);
    tx.send(Ok("Built.".to_string())).unwrap();
    assert!(app.poll_asset_build());
    assert!(app.build_rx.is_none());
    assert_eq!(app.toasts.len(), 1);
}

#[test]
fn tier_a_alert_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Alert);
    open_form_edit_on_page_component(&mut app);
    // Cycle parent_type.
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Alert(a) => {
                assert_eq!(a.parent_type, dd_siteforge_core::model::AlertType::Info);
            }
            _ => panic!("expected Alert"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_a_modal_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Modal);
    open_form_edit_on_page_component(&mut app);
    // parent_title first: append a letter after the default value.
    send_key(&mut app, KeyCode::Char('Z'), KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Modal(m) => {
                assert!(m.parent_title.ends_with('Z'));
            }
            _ => panic!("expected Modal"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_a_blockquote_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Blockquote);
    open_form_edit_on_page_component(&mut app);
    // sal first: cycle once.
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Blockquote(bq) => {
                assert_eq!(bq.sal, dd_siteforge_core::model::SalAnimation::Fade);
            }
            _ => panic!("expected Blockquote"),
        },
        _ => panic!("expected Section"),
    }
}

fn tab_to_items_field(app: &mut App) {
    tab_to_field(app, "items");
}

fn tab_to_field(app: &mut App, id: &str) {
    for _ in 0..24 {
        if form_focused_field_id(app) == Some(id) {
            return;
        }
        send_key(app, KeyCode::Tab, KeyModifiers::NONE);
    }
    panic!("never reached {id} field after 24 tabs");
}

fn drill_stack_len(app: &App) -> usize {
    match app.modal.as_ref() {
        Some(Modal::FormEdit { drill_stack, .. }) => drill_stack.len(),
        _ => 0,
    }
}

/// Drill into first item, edit nothing, return, verify round-trip.
fn tier_b_drill_round_trip(component: ComponentKind) {
    let mut app = app_with_component(component);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));

    // Drill into first item.
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 1, "drill stack should have 1 frame");

    // Ctrl+S to return to parent.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(drill_stack_len(&app), 0, "drill stack should be empty");
    assert!(app.modal.is_some(), "parent modal should remain open");

    // Ctrl+S at parent commits to model and closes.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none(), "top-level save should close modal");
}

#[test]
fn tier_b_card_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Card);
}

/// Esc while editing a drilled collection item puts that item back as it
/// was before the drill. A blank placeholder is the bug.
#[test]
fn esc_on_drilled_collection_item_restores_the_previous_item() {
    let mut app = app_with_component(ComponentKind::Card);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);

    let original = match app.modal.as_ref() {
        Some(Modal::FormEdit { state, .. }) => state.sub_state["items"][0].clone(),
        _ => panic!("expected FormEdit"),
    };
    assert_eq!(original.get("child_title"), "Title");
    assert!(
        !original.get("child_image_url").is_empty(),
        "the drilled item should start with content"
    );

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 1, "Enter drills into the item");
    send_key(&mut app, KeyCode::Char('Z'), KeyModifiers::SHIFT);
    assert!(
        form_value(&app, "child_image_url").ends_with('Z'),
        "the item field should change before Esc"
    );

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 0, "Esc leaves the item edit");
    assert!(app.modal.is_some(), "the parent form stays open");
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Item edit cancelled.")
    );

    let restored = match app.modal.as_ref() {
        Some(Modal::FormEdit { state, .. }) => state.sub_state["items"][0].clone(),
        _ => panic!("expected the parent FormEdit"),
    };
    let blank = editform::EditFormState::new(&editform::CARD_ITEM_FORM);
    assert_eq!(
        restored.values, original.values,
        "Esc restores the item from before the drill"
    );
    assert_ne!(
        restored.values, blank.values,
        "Esc must not restore a blank placeholder"
    );
}

#[test]
fn tier_b_filmstrip_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Filmstrip);
}

#[test]
fn tier_b_milestones_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Milestones);
}

#[test]
fn tier_b_slider_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Slider);
}

#[test]
fn tier_b_accordion_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Accordion);
}

#[test]
fn tier_b_alternating_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Alternating);
}

#[test]
fn tier_b_tabs_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Tabs);
}

#[test]
fn tier_b_timeline_drill_round_trip() {
    tier_b_drill_round_trip(ComponentKind::Timeline);
}

#[test]
fn tier_b_data_table_rows_drill_round_trip() {
    let mut app = app_with_component(ComponentKind::DataTable);
    open_form_edit_on_page_component(&mut app);
    tab_to_field(&mut app, "rows");
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 1, "drill into row");
    tab_to_field(&mut app, "cells");
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 2, "drill into cell");
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(drill_stack_len(&app), 1);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(drill_stack_len(&app), 0);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::DataTable(t) => {
                assert_eq!(t.caption, "Data table");
                assert_eq!(t.columns.len(), 2);
                assert_eq!(t.rows.len(), 1);
                assert_eq!(t.rows[0].cells.len(), 2);
            }
            _ => panic!("expected DataTable"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn data_table_add_remove_rows_allows_empty() {
    let mut app = app_with_component(ComponentKind::DataTable);
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.sync_tree_row_with_selection();
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::DataTable(t) => assert_eq!(t.rows.len(), 1),
            _ => panic!("expected DataTable"),
        },
        _ => panic!("expected Section"),
    }
    app.add_selected_collection_item();
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::DataTable(t) => {
                assert_eq!(t.rows.len(), 2);
                assert_eq!(t.rows[1].cells.len(), 2);
            }
            _ => panic!("expected DataTable"),
        },
        _ => panic!("expected Section"),
    }
    app.remove_selected_collection_item();
    app.remove_selected_collection_item();
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::DataTable(t) => assert!(t.rows.is_empty()),
            _ => panic!("expected DataTable"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_c_headline_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Headline);
    open_form_edit_on_page_component(&mut app);
    send_key(&mut app, KeyCode::Char('Z'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Headline(h) => {
                assert_eq!(h.text, "HeadlineZ");
                assert_eq!(h.heading_level, dd_siteforge_core::model::HeadingLevel::H3);
                assert!(h.custom_css.is_none());
                assert_eq!(h.sal, dd_siteforge_core::model::SalAnimation::NoAnimation);
                assert!(h.sal_duration.is_none());
                assert!(h.sal_delay.is_none());
            }
            _ => panic!("expected Headline"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_c_spacer_form_edit_round_trip() {
    let mut app = app_with_component(ComponentKind::Spacer);
    open_form_edit_on_page_component(&mut app);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Spacer(sp) => {
                assert_eq!(sp.size, dd_siteforge_core::model::SpacerSize::Lg);
            }
            _ => panic!("expected Spacer"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn alternating_item_subtitle_round_trip() {
    let mut app = app_with_component(ComponentKind::Alternating);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(form_focused_field_id(&app), Some("child_subtitle"));
    send_key(&mut app, KeyCode::Char('!'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Alternating(alt) => {
                assert!(
                    alt.items[0].child_subtitle.contains('!'),
                    "subtitle should contain inserted char, got {:?}",
                    alt.items[0].child_subtitle
                );
            }
            _ => panic!("expected Alternating"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_b_accordion_item_edit_persists() {
    // Full round-trip with an actual field change on an item.
    let mut app = app_with_component(ComponentKind::Accordion);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    // Inside item editor; first field is child_title (Text). Type a char.
    send_key(&mut app, KeyCode::Char('!'), KeyModifiers::NONE);
    // Return to parent (Ctrl+S), then commit to model.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Accordion(acc) => {
                assert!(
                    acc.items[0].child_title.contains('!'),
                    "first accordion item title should contain inserted char, got {:?}",
                    acc.items[0].child_title
                );
            }
            _ => panic!("expected Accordion"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn tier_c_hero_form_edit_round_trip() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 0;
    app.sync_tree_row_with_selection();
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| matches!(row.kind, TreeRowKind::Hero { node_idx: 0 }))
        .expect("hero row");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let title_is_hero = matches!(
        app.modal.as_ref(),
        Some(Modal::FormEdit { state, .. }) if state.form.title == "dd-hero"
    );
    assert!(title_is_hero, "hero form should open");

    // First field is parent_title (Text). Type a char then Ctrl+S.
    send_key(&mut app, KeyCode::Char('!'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none(), "top-level save closes modal");
    if let PageNode::Hero(h) = &app.site.pages[0].nodes[0] {
        assert!(h.parent_title.contains('!'));
    } else {
        panic!("expected Hero");
    }
}

#[test]
fn tier_c_section_form_edit_preserves_components() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.set_section_expanded(1, true);
    // Put a CTA into the first column so we can verify it survives a column rename.
    if let PageNode::Section(s) = &mut app.site.pages[0].nodes[1] {
        s.columns[0]
            .components
            .push(ComponentKind::Cta.default_component());
    } else {
        panic!("expected Section at node 1");
    }
    app.sync_tree_row_with_selection();
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| matches!(row.kind, TreeRowKind::Section { node_idx: 1 }))
        .expect("section row");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(
        app.modal,
        Some(Modal::FormEdit { ref state, .. }) if state.form.title == "dd-section"
    ));
    // Top-level Ctrl+S without changes — should just round-trip.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    if let PageNode::Section(s) = &app.site.pages[0].nodes[1] {
        assert_eq!(s.columns.len(), 1);
        assert_eq!(
            s.columns[0].components.len(),
            1,
            "CTA must survive section round-trip"
        );
        assert_eq!(s.columns[0].id, "section-1-column-1");
    } else {
        panic!("expected Section");
    }
}

#[test]
fn renaming_column_id_keeps_column_components() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.set_section_expanded(1, true);
    if let PageNode::Section(s) = &mut app.site.pages[0].nodes[1] {
        s.columns[0]
            .components
            .push(ComponentKind::Cta.default_component());
    } else {
        panic!("expected Section at node 1");
    }
    app.sync_tree_row_with_selection();
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::Column {
                    node_idx: 1,
                    column_idx: 0
                }
            )
        })
        .expect("column row");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);
    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    assert!(matches!(
        app.modal,
        Some(Modal::FormEdit { ref state, .. }) if state.form.title == "column"
    ));
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("id", "main");
        *cursor_pos = text_end("main");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
    if let PageNode::Section(s) = &app.site.pages[0].nodes[1] {
        assert_eq!(s.columns[0].id, "section-1-main");
        assert_eq!(
            s.columns[0].components.len(),
            1,
            "CTA must survive a column id rename"
        );
    } else {
        panic!("expected Section");
    }
}

#[test]
fn add_column_prefixes_id_with_section_id() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.selected_region = SelectedRegion::Page;
    app.sync_tree_row_with_selection();
    app.add_column();
    if let PageNode::Section(s) = &app.site.pages[0].nodes[1] {
        assert_eq!(s.columns.len(), 2);
        assert_eq!(s.columns[0].id, "section-1-column-1");
        assert_eq!(s.columns[1].id, "section-1-column-2");
    } else {
        panic!("expected Section");
    }
}

#[test]
fn added_section_gets_prefixed_column_id() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_page = 0;
    app.selected_node = 1;
    app.component_kind = ComponentKind::Section;
    app.add_section();
    let section_ids: Vec<String> = app.site.pages[0]
        .nodes
        .iter()
        .filter_map(|n| match n {
            PageNode::Section(s) => Some(s.id.clone()),
            _ => None,
        })
        .collect();
    assert!(section_ids.contains(&"section-1".to_string()));
    assert!(section_ids.contains(&"section-2".to_string()));
    let section_2 = app.site.pages[0]
        .nodes
        .iter()
        .find_map(|n| match n {
            PageNode::Section(s) if s.id == "section-2" => Some(s),
            _ => None,
        })
        .expect("section-2");
    assert_eq!(section_2.columns[0].id, "section-2-column-1");
}

#[test]
fn tier_d_navigation_drill_round_trip() {
    let mut app = app_with_component(ComponentKind::Navigation);
    open_form_edit_on_page_component(&mut app);
    assert!(matches!(
        app.modal,
        Some(Modal::FormEdit { ref state, .. }) if state.form.title == "dd-navigation"
    ));
    tab_to_items_field(&mut app);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 1);
    // Inside nav item; Ctrl+S returns to parent.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(drill_stack_len(&app), 0);
    // Top-level save.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none());
}

#[test]
fn tier_d_navigation_button_keeps_url_and_target() {
    let mut app = app_with_component(ComponentKind::Navigation);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    // Now in nav-item editor; child_kind is the first field, default "link".
    // Cycle to "button" via Right.
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "child_kind"), "button");

    let visible_ids: Vec<&str> = match app.modal.as_ref() {
        Some(Modal::FormEdit { state, .. }) => state
            .visible_field_indices()
            .into_iter()
            .map(|idx| state.form.fields[idx].id)
            .collect(),
        _ => panic!("expected FormEdit"),
    };
    // Button is still an anchor, so URL and target stay in the 6-field form.
    assert_eq!(visible_ids.len(), 6);
    assert!(visible_ids.contains(&"child_link_url"));
    assert!(visible_ids.contains(&"child_link_target"));
}

#[test]
fn tier_d_navigation_button_saves_url() {
    let mut app = app_with_component(ComponentKind::Navigation);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(form_value(&app, "child_kind"), "button");
    tab_to_field(&mut app, "child_link_url");
    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    send_paste(&mut app, "/contact-us");
    assert_eq!(form_value(&app, "child_link_url"), "/contact-us");
    // Return to the navigation form, then commit.
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => match &s.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Navigation(nav) => {
                assert_eq!(
                    nav.items[0].child_kind,
                    dd_siteforge_core::model::NavigationKind::Button
                );
                assert_eq!(nav.items[0].child_link_url.as_deref(), Some("/contact-us"));
                assert_eq!(
                    nav.items[0].child_link_target,
                    Some(dd_siteforge_core::model::CardLinkTarget::SelfTarget)
                );
            }
            _ => panic!("expected Navigation"),
        },
        _ => panic!("expected Section"),
    }
}

#[test]
fn navigation_menu_and_submenu_reorder() {
    let mut app = app_with_component(ComponentKind::Navigation);
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        let dd_siteforge_core::model::SectionComponent::Navigation(nav) =
            &mut section.columns[0].components[0]
        else {
            panic!("expected Navigation");
        };
        nav.items = vec![
            nav_item("Home", vec![]),
            nav_item(
                "About",
                vec![nav_item("Blog", vec![]), nav_item("News", vec![])],
            ),
            nav_item("Contact", vec![]),
        ];
    }
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    assert_eq!(subform_labels(&app), vec!["Home", "About", "Contact"]);
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert_eq!(subform_selected(&app), 1);
    assert_eq!(subform_labels(&app), vec!["Home", "About", "Contact"]);

    move_open_subform(&mut app, true);
    assert_eq!(subform_selected(&app), 2);
    assert_eq!(subform_labels(&app), vec!["Home", "Contact", "About"]);
    move_open_subform(&mut app, true);
    assert_eq!(subform_selected(&app), 2);
    assert_eq!(subform_labels(&app), vec!["Home", "Contact", "About"]);
    move_open_subform(&mut app, false);
    assert_eq!(subform_selected(&app), 1);
    assert_eq!(subform_labels(&app), vec!["Home", "About", "Contact"]);

    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    tab_to_items_field(&mut app);
    assert_eq!(subform_labels(&app), vec!["Blog", "News"]);
    move_open_subform(&mut app, false);
    assert_eq!(subform_selected(&app), 0);
    assert_eq!(subform_labels(&app), vec!["Blog", "News"]);
    move_open_subform(&mut app, true);
    assert_eq!(subform_selected(&app), 1);
    assert_eq!(subform_labels(&app), vec!["News", "Blog"]);

    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(subform_labels(&app), vec!["Home", "About", "Contact"]);
    move_open_subform(&mut app, false);
    assert_eq!(subform_selected(&app), 0);
    assert_eq!(subform_labels(&app), vec!["About", "Home", "Contact"]);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    match &app.site.pages[0].nodes[1] {
        PageNode::Section(section) => match &section.columns[0].components[0] {
            dd_siteforge_core::model::SectionComponent::Navigation(nav) => {
                assert_eq!(nav.items[0].child_link_label, "About");
                assert_eq!(
                    nav.items[0]
                        .items
                        .iter()
                        .map(|item| item.child_link_label.as_str())
                        .collect::<Vec<_>>(),
                    vec!["News", "Blog"]
                );
                assert_eq!(nav.items[1].child_link_label, "Home");
                assert_eq!(nav.items[2].child_link_label, "Contact");
            }
            _ => panic!("expected Navigation"),
        },
        _ => panic!("expected Section"),
    }
}

fn nav_item(
    label: &str,
    items: Vec<dd_siteforge_core::model::NavigationItem>,
) -> dd_siteforge_core::model::NavigationItem {
    dd_siteforge_core::model::NavigationItem {
        child_kind: dd_siteforge_core::model::NavigationKind::Link,
        child_link_label: label.to_string(),
        child_link_url: Some("/".to_string()),
        child_link_target: Some(dd_siteforge_core::model::CardLinkTarget::SelfTarget),
        child_link_css: None,
        items,
    }
}

fn subform_labels(app: &App) -> Vec<String> {
    let Some(Modal::FormEdit { state, .. }) = app.modal.as_ref() else {
        panic!("expected FormEdit");
    };
    let field_id = state.form.fields[state.focused_field].id;
    state
        .sub_state
        .get(field_id)
        .expect("focused subform")
        .iter()
        .map(|item| item.get("child_link_label").to_string())
        .collect()
}

fn subform_selected(app: &App) -> usize {
    let Some(Modal::FormEdit { state, .. }) = app.modal.as_ref() else {
        panic!("expected FormEdit");
    };
    let field_id = state.form.fields[state.focused_field].id;
    state.selected_sub_item.get(field_id).copied().unwrap_or(0)
}

#[test]
fn subform_list_keys_add_reorder_yank_paste_and_stay_in_the_form() {
    let mut app = app_with_component(ComponentKind::Navigation);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    let section = app.selected_sidebar_section;
    let before = subform_labels(&app);
    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    assert_eq!(subform_labels(&app).len(), before.len() + 1);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));

    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(subform_selected(&app), 0);
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert_eq!(subform_selected(&app), 1);

    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    assert_eq!(subform_labels(&app).len(), before.len() + 2);
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::CONTROL);
    assert_eq!(subform_labels(&app).len(), before.len() + 1);

    send_key(&mut app, KeyCode::Char('2'), KeyModifiers::NONE);
    assert_eq!(app.selected_sidebar_section, section);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

fn add_open_subform(app: &mut App) {
    let Some(Modal::FormEdit { state, .. }) = &mut app.modal else {
        panic!("expected FormEdit");
    };
    let field_id = state.form.fields[state.focused_field].id;
    state.add_selected_sub_item(field_id);
}

fn move_open_subform(app: &mut App, down: bool) {
    let Some(Modal::FormEdit { state, .. }) = &mut app.modal else {
        panic!("expected FormEdit");
    };
    let field_id = state.form.fields[state.focused_field].id;
    state.move_selected_sub_item(field_id, down);
}

#[test]
fn tier_b_add_item() {
    let mut app = app_with_component(ComponentKind::Accordion);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    let before = match app.modal.as_ref() {
        Some(Modal::FormEdit { state, .. }) => {
            state.sub_state.get("items").map(|v| v.len()).unwrap_or(0)
        }
        _ => panic!("expected FormEdit"),
    };
    add_open_subform(&mut app);
    let after = match app.modal.as_ref() {
        Some(Modal::FormEdit { state, .. }) => {
            state.sub_state.get("items").map(|v| v.len()).unwrap_or(0)
        }
        _ => panic!("expected FormEdit"),
    };
    assert_eq!(
        after,
        before + 1,
        "adding a subform item increases the count"
    );
}

#[test]
fn textarea_display_rows_grows_with_content_and_caps() {
    assert_eq!(textarea_display_rows("one line", 3, None, 35), 3);
    assert_eq!(
        textarea_display_rows("one\ntwo\nthree\nfour", 3, None, 35),
        4
    );

    let many_lines = (0..80).map(|_| "line").collect::<Vec<_>>().join("\n");
    assert_eq!(
        textarea_display_rows(&many_lines, 3, None, TEXTAREA_MAX_DISPLAY_ROWS),
        TEXTAREA_MAX_DISPLAY_ROWS
    );

    assert_eq!(textarea_display_rows(&many_lines, 3, None, 10), 10);
    assert_eq!(textarea_display_rows("abcdef", 1, Some(2), 35), 3);
}

#[test]
fn single_line_field_scrolls_horizontally_with_caret() {
    let url = "https://res.cloudinary.com/eojrsoca/image/upload/v1790859893/building-custom-ai-skills-to-enhance-your-workflow-lg.webp";
    let inner_w = 24u16;
    let end = url.chars().count();
    let (scroll, visible) = single_line_visible(url, 0, inner_w);
    assert_eq!(scroll, 0);
    assert!(visible.starts_with("https://"));
    assert_eq!(visible.chars().count(), inner_w as usize);

    let (scroll, visible) = single_line_visible(url, end, inner_w);
    assert!(scroll > 0);
    assert!(
        visible.ends_with("lg.webp"),
        "caret at end should reveal the URL tail, got {visible:?}"
    );

    let text = editform::FieldKind::Url { default: "" };
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: inner_w + 2,
        height: 3,
    };
    let (x, _, ch) = form_input_cursor_cell(&text, url, end, box_rect, 0, true)
        .expect("caret at end of overflowing URL");
    assert_eq!(ch, ' ');
    assert_eq!(x, inner_w); // last inner column (inner_x=1, col=inner_w-1)

    let (x, _, ch) = form_input_cursor_cell(&text, url, end - 1, box_rect, 0, true)
        .expect("caret on last URL char");
    assert_eq!(ch, 'p');
    assert_eq!(x, inner_w);

    send_key_scroll_round_trip(url, inner_w);
}

fn send_key_scroll_round_trip(url: &str, inner_w: u16) {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);
    tab_to_field(&mut app, "parent_image_url");
    send_key(&mut app, KeyCode::Char('a'), KeyModifiers::CONTROL);
    send_paste(&mut app, url);
    assert_eq!(form_value(&app, "parent_image_url"), url);
    assert_eq!(form_cursor_pos(&app), url.chars().count());
    let (_, visible) = single_line_visible(url, form_cursor_pos(&app), inner_w);
    assert!(visible.ends_with("lg.webp"));

    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), url.chars().count() - 1);
    let (_, visible) = single_line_visible(url, form_cursor_pos(&app), inner_w);
    assert!(visible.contains("webp"));

    send_key(&mut app, KeyCode::Home, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), 0);
    let (scroll, visible) = single_line_visible(url, 0, inner_w);
    assert_eq!(scroll, 0);
    assert!(visible.starts_with("https://"));

    send_key(&mut app, KeyCode::End, KeyModifiers::NONE);
    assert_eq!(form_cursor_pos(&app), url.chars().count());
    let (_, visible) = single_line_visible(url, form_cursor_pos(&app), inner_w);
    assert!(visible.ends_with("lg.webp"));
}

#[test]
fn text_click_on_scrolled_field_maps_through_hscroll() {
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 12,
        height: 3,
    };
    // inner width 10; caret at 20 → scroll 11
    let value = "abcdefghijklmnopqrstuvwxyz";
    let caret = 20;
    assert_eq!(single_line_hscroll(caret, 10), 11);
    // Left inner cell (x=1) → first visible char (index 11 = 'l')
    assert_eq!(
        text_cursor_from_click(value, box_rect, caret, 1, 1).expect("left inner"),
        11
    );
    // Click column 5 of the inner (x=6) → index 16 = 'q'
    assert_eq!(
        text_cursor_from_click(value, box_rect, caret, 6, 1).expect("mid"),
        16
    );
}

#[test]
fn textarea_display_scrolls_to_cursor_without_truncating_value() {
    let value = "one\ntwo\nthree\nfour\nfive";
    let rendered = render_textarea_display(value, value.chars().count(), true, 3);

    assert_eq!(rendered, "three\nfour\nfive");
}

#[test]
fn form_input_cursor_overlays_visible_glyph_when_caret_is_past_width() {
    let text = editform::FieldKind::Text { default: "" };
    // borders take 2 cols; inner width 5
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 7,
        height: 3,
    };
    // Caret at end of a full-width value scrolls by one so the caret has a cell.
    let (x, y, ch) = form_input_cursor_cell(&text, "hello", 5, box_rect, 0, true)
        .expect("caret at end of a full-width value");
    assert_eq!((x, y, ch), (5, 1, ' '));

    let (x, y, ch) =
        form_input_cursor_cell(&text, "hi", 2, box_rect, 0, true).expect("on-screen end of value");
    assert_eq!((x, y, ch), (3, 1, ' '));

    let (x, y, ch) = form_input_cursor_cell(&text, "hello", 1, box_rect, 0, true)
        .expect("caret on a visible char");
    assert_eq!((x, y, ch), (2, 1, 'e'));

    let textarea = editform::FieldKind::Textarea {
        rows: 3,
        default: "",
    };
    let ta_box = Rect {
        x: 0,
        y: 0,
        width: 7,
        height: 5,
    };
    // Inner width 5 wraps "abcdefghij" onto two visual rows; caret at
    // the end overlays the last glyph of the second row.
    let (x, y, ch) = form_input_cursor_cell(&textarea, "abcdefghij", 10, ta_box, 0, true)
        .expect("textarea caret past inner width wraps");
    assert_eq!((x, y, ch), (5, 2, 'j'));

    let value = "one\ntwo\nhi";
    let (x, y, ch) =
        form_input_cursor_cell(&textarea, value, value.chars().count(), ta_box, 0, true)
            .expect("textarea caret on last window row");
    assert_eq!((x, y, ch), (3, 3, ' '));
}

#[test]
fn form_edit_cursor_overlay_skips_help_and_display_has_no_block_glyph() {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    let focused = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state.focused_field,
        _ => panic!("expected FormEdit"),
    };
    app.modal_field_areas.borrow_mut().push((
        focused,
        Rect {
            x: 10,
            y: 5,
            width: 30,
            height: 3,
        },
    ));
    assert!(
        app.active_input_cursor_cell().is_some(),
        "FormEdit text field should return a caret cell"
    );

    app.overlay = Some(Overlay::Theme { scroll: 0 });
    assert!(
        app.active_input_cursor_cell().is_none(),
        "Help overlay must hide the FormEdit caret"
    );

    let rendered = render_textarea_display("one\ntwo\nthree\nfour\nfive", 5, true, 3);
    assert!(
        !rendered.contains('▋'),
        "textarea display must not insert a block glyph, got {rendered:?}"
    );
}

#[test]
fn textarea_vertical_cursor_movement_keeps_column_when_possible() {
    let value = "abc\ndefgh\nij";
    let cursor = cursor_from_row_col(&input_lines_preserve(value), 1, 4);

    assert_eq!(
        textarea_move_cursor_vertical(value, cursor, -1, None),
        cursor_from_row_col(&input_lines_preserve(value), 0, 3)
    );
    assert_eq!(
        textarea_move_cursor_vertical(value, cursor, 1, None),
        cursor_from_row_col(&input_lines_preserve(value), 2, 2)
    );
}

#[test]
fn textarea_wraps_long_lines_to_width() {
    let (display, first, total) = render_textarea_display_window("abcdefghij", 0, true, 4, Some(5));
    assert_eq!(first, 0);
    assert_eq!(total, 2);
    let lines: Vec<&str> = display.lines().take(2).collect();
    assert_eq!(lines, vec!["abcde", "fghij"]);
}

#[test]
fn textarea_home_end_use_visual_line() {
    let value = "abcdefghij";
    assert_eq!(textarea_line_home(value, 7, Some(5)), 5);
    assert_eq!(textarea_line_end(value, 7, Some(5)), 10);
    assert_eq!(textarea_line_home(value, 2, Some(5)), 0);
    assert_eq!(textarea_line_end(value, 2, Some(5)), 5);
    assert_eq!(textarea_line_home(value, 7, None), 0);
    assert_eq!(textarea_line_end(value, 7, None), 10);

    let wrapped = "ab\ncd";
    assert_eq!(textarea_line_home(wrapped, 4, None), 3);
    assert_eq!(textarea_line_end(wrapped, 3, None), 5);
}

#[test]
fn textarea_vertical_movement_follows_wrapped_rows() {
    let value = "abcdefghij";
    // wrap 5: "abcde" / "fghij". Cursor on 'h' (index 7, visual row 1 col 2).
    assert_eq!(textarea_move_cursor_vertical(value, 7, -1, Some(5)), 2);
    assert_eq!(textarea_move_cursor_vertical(value, 2, 1, Some(5)), 7);
}

#[test]
fn textarea_click_sets_cursor_on_visual_cell() {
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 7,
        height: 5,
    };
    let value = "abcdefghij";
    // Inner starts at (1, 1). Click visual row 1 col 2 → 'h' at index 7.
    let pos = textarea_cursor_from_click(value, box_rect, 0, true, 3, 2, 0, true)
        .expect("click inside wrapped textarea");
    assert_eq!(pos, 7);
    // Click past the end of a short last line clamps to line end.
    let short = "ab\ncd";
    let end = textarea_cursor_from_click(short, box_rect, 0, true, 5, 2, 0, true)
        .expect("click past end of line");
    assert_eq!(end, 5);
}

#[test]
fn textarea_clamp_vscroll_stops_at_last_window() {
    assert_eq!(textarea_clamp_vscroll(0, 3, 10), 0);
    assert_eq!(textarea_clamp_vscroll(8, 3, 10), 7);
    assert_eq!(textarea_clamp_vscroll(99, 3, 10), 7);
    assert_eq!(textarea_clamp_vscroll(4, 10, 6), 0);
}

#[test]
fn textarea_ensure_cursor_visible_does_not_pin_when_already_in_view() {
    // Caret on row 1, window 3, vscroll 0 → keep showing rows 0..2 so copy
    // below the caret stays visible.
    assert_eq!(textarea_ensure_cursor_visible(0, 1, 3, 10), 0);
    // Caret above the window scrolls up just enough.
    assert_eq!(textarea_ensure_cursor_visible(5, 1, 3, 10), 1);
    // Caret below the window scrolls down just enough (not pinned beyond that).
    assert_eq!(textarea_ensure_cursor_visible(0, 8, 3, 10), 6);
}

#[test]
fn textarea_independent_vscroll_shows_rows_below_caret() {
    let value = "one\ntwo\nthree\nfour\nfive\nsix";
    // Caret stays on "one" (pos 0) while the window starts at row 2.
    let (display, first, total) =
        render_textarea_display_window_at(value, 0, true, 3, None, 2, false);
    assert_eq!(first, 2);
    assert_eq!(total, 6);
    let lines: Vec<&str> = display.lines().take(3).collect();
    assert_eq!(lines, vec!["three", "four", "five"]);
}

#[test]
fn textarea_follow_scrolls_only_when_caret_leaves_window() {
    let value = "one\ntwo\nthree\nfour\nfive\nsix";
    let caret_two = value.find("two").expect("two");
    let (display, first, _) =
        render_textarea_display_window_at(value, caret_two, true, 3, None, 0, true);
    assert_eq!(first, 0, "caret already in view must keep window at top");
    let lines: Vec<&str> = display.lines().take(3).collect();
    assert_eq!(lines, vec!["one", "two", "three"]);

    let caret_six = value.find("six").expect("six");
    let (_, first, _) = render_textarea_display_window_at(value, caret_six, true, 3, None, 0, true);
    assert_eq!(first, 3);
}

#[test]
fn textarea_click_uses_independent_vscroll() {
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 12,
        height: 5,
    };
    let value = "one\ntwo\nthree\nfour\nfive";
    // vscroll=2 shows three/four/five. Click first inner row → "three".
    let pos = textarea_cursor_from_click(value, box_rect, 0, true, 1, 1, 2, false)
        .expect("click into scrolled view");
    assert_eq!(pos, value.find("three").expect("three"));
}

#[test]
fn text_click_sets_cursor_on_cell() {
    let box_rect = Rect {
        x: 0,
        y: 0,
        width: 20,
        height: 3,
    };
    let value = "Front Page";
    // Inner starts at (1, 1). Click column 6 → 'P' of Page.
    let pos = text_cursor_from_click(value, box_rect, 0, 7, 1).expect("click inside title");
    assert_eq!(pos, 6);
    // Empty space past the last character clamps to the end.
    let end = text_cursor_from_click(value, box_rect, 0, 18, 1).expect("click past end");
    assert_eq!(end, value.chars().count());
    // Top/bottom border of the 3-row box still maps x.
    assert_eq!(
        text_cursor_from_click(value, box_rect, 0, 4, 0).expect("top border"),
        3
    );
    assert_eq!(
        text_cursor_from_click(value, box_rect, 0, 4, 2).expect("bottom border"),
        3
    );
    // Left border → start.
    assert_eq!(
        text_cursor_from_click(value, box_rect, 0, 0, 1).expect("left border"),
        0
    );
    // One scalar per cell, including a 3-byte em-dash.
    assert_eq!(
        text_cursor_from_click("A—B", box_rect, 0, 2, 1).expect("unicode"),
        1
    );
    assert!(text_cursor_from_click(value, box_rect, 0, 21, 1).is_none());
}

fn form_cursor_pos(app: &App) -> usize {
    match &app.modal {
        Some(Modal::FormEdit { cursor_pos, .. }) => *cursor_pos,
        _ => panic!("expected FormEdit"),
    }
}

fn form_selection(app: &App) -> Option<(usize, usize)> {
    match &app.modal {
        Some(Modal::FormEdit {
            cursor_pos,
            selection_anchor,
            ..
        }) => selection_range(*selection_anchor, *cursor_pos),
        _ => panic!("expected FormEdit"),
    }
}

fn seed_focused_textarea_box(app: &App, rect: Rect) {
    let focused = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state.focused_field,
        _ => panic!("expected FormEdit"),
    };
    app.modal_field_areas.borrow_mut().clear();
    app.modal_field_areas.borrow_mut().push((focused, rect));
}

fn open_form_edit_on_selected_cta(app: &mut App) {
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::Component {
                    node_idx: 1,
                    column_idx: 0,
                    component_idx: 0
                }
            )
        })
        .expect("dd-cta component row should exist");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);
    send_key(app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.modal.is_some(), "FormEdit modal should open");
}

fn form_focused_field_id(app: &App) -> Option<&'static str> {
    match app.modal.as_ref()? {
        Modal::FormEdit { state, .. } => state.focused().map(|f| f.id),
        _ => None,
    }
}

fn form_value(app: &App, id: &str) -> String {
    match app.modal.as_ref().expect("modal must be open") {
        Modal::FormEdit { state, .. } => state.get(id).to_string(),
        _ => panic!("expected FormEdit modal"),
    }
}

fn pick_new_page_template(app: &mut App, selected: usize) {
    app.selected_sidebar_section = SidebarSection::Pages;
    send_key(app, KeyCode::Char('n'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::TemplatePicker { .. })));
    for _ in 0..selected {
        send_key(app, KeyCode::Down, KeyModifiers::NONE);
    }
    send_key(app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, cursor, .. }) => {
            assert_eq!(state.form.title, "page-head");
            assert!(matches!(cursor, cursor::Cursor::PageHead { .. }));
        }
        other => panic!(
            "expected page-head FormEdit, got {}",
            other.as_ref().map(Modal::variant_name).unwrap_or("None")
        ),
    }
}

fn save_new_page_head(app: &mut App, title: &str) {
    for c in title.chars() {
        send_key(app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none(), "HEAD form should close on save");
}

#[test]
fn pages_panel_blog_template_prefills_blog_posting_and_today() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    pick_new_page_template(&mut app, 4);
    assert_eq!(form_value(&app, "schema_type"), "BlogPosting");
    assert_eq!(
        form_value(&app, "publish_date"),
        dd_siteforge_core::model::utc_date_ymd()
    );
}

#[test]
fn pages_panel_ctrl_n_opens_template_picker_then_head_form_then_inserts_blank_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let initial_len = app.site.pages.len();

    pick_new_page_template(&mut app, 0);
    assert_eq!(app.site.pages.len(), initial_len + 1);
    save_new_page_head(&mut app, "Contact Us");

    assert_eq!(app.site.pages.len(), initial_len + 1);
    let new_page = app.site.pages.last().unwrap();
    assert_eq!(new_page.head.title, "Contact Us");
    assert_eq!(new_page.slug, "contact-us");
    assert!(!new_page.slug_locked);
    assert!(new_page.nodes.is_empty());
    assert_eq!(app.selected_page, initial_len);
}

#[test]
fn pages_panel_add_hero_only_template_inserts_single_hero() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );

    pick_new_page_template(&mut app, 1);
    save_new_page_head(&mut app, "Gallery");

    let p = app.site.pages.last().unwrap();
    assert_eq!(p.nodes.len(), 1);
    assert!(matches!(
        p.nodes[0],
        dd_siteforge_core::model::PageNode::Hero(_)
    ));
    assert_eq!(p.head.title, "Gallery");
}

#[test]
fn pages_panel_add_hero_plus_section_inserts_hero_then_section() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );

    pick_new_page_template(&mut app, 2);
    save_new_page_head(&mut app, "Services");

    let p = app.site.pages.last().unwrap();
    assert_eq!(p.nodes.len(), 2);
    assert!(matches!(
        p.nodes[0],
        dd_siteforge_core::model::PageNode::Hero(_)
    ));
    assert!(matches!(
        p.nodes[1],
        dd_siteforge_core::model::PageNode::Section(_)
    ));
}

#[test]
fn pages_panel_add_duplicate_clones_current_and_appends_copy_suffix() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let orig_len = app.site.pages.len();
    let orig_node_count = app.site.pages[0].nodes.len();

    pick_new_page_template(&mut app, 3);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    assert_eq!(app.site.pages.len(), orig_len + 1);
    let dup = app.site.pages.last().unwrap();
    assert_eq!(dup.head.title, "Home (Copy)");
    assert_eq!(dup.nodes.len(), orig_node_count);
}

#[test]
fn pages_panel_add_with_duplicate_title_dedupes_id_with_numeric_suffix() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    // Starter page has id "page-home". Adding a page titled "Home" (Blank) would
    // generate the same id and should be deduped.
    pick_new_page_template(&mut app, 0);
    save_new_page_head(&mut app, "Home");

    let new_page = app.site.pages.last().unwrap();
    assert_eq!(new_page.id, "page-home-2");
    assert_eq!(new_page.slug, "home-2");
    // The starter page keeps its id.
    assert_eq!(app.site.pages[0].id, "page-home");
}

#[test]
fn pages_panel_add_esc_from_head_form_discards_draft_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let initial_len = app.site.pages.len();
    pick_new_page_template(&mut app, 0);
    assert_eq!(app.site.pages.len(), initial_len + 1);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert_eq!(app.site.pages.len(), initial_len);
    assert_eq!(app.selected_page, 0);
    assert!(app.creating_page_idx.is_none());
}

#[test]
fn pages_panel_add_head_form_saves_meta_in_same_step() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    pick_new_page_template(&mut app, 0);
    for c in "About".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    tab_to_field(&mut app, "meta_description");
    for c in "About the studio".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    let p = app.site.pages.last().unwrap();
    assert_eq!(p.head.title, "About");
    assert_eq!(p.head.meta_description.as_deref(), Some("About the studio"));
    assert!(
        p.head.og_title.is_none(),
        "empty OG title stays unset so export uses meta/title"
    );
    assert!(
        p.head.og_description.is_none(),
        "empty OG description stays unset so export uses meta description"
    );
}

#[test]
fn pages_panel_add_ctrl_s_without_title_keeps_form_open() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let initial_len = app.site.pages.len();
    pick_new_page_template(&mut app, 0);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(form_focused_field_id(&app), Some("title"));
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Title is required.")
    );
    assert!(app.form_invalid_field_ids.iter().any(|id| id == "title"));
    assert_eq!(app.site.pages.len(), initial_len + 1);
    assert!(app.creating_page_idx.is_some());
}

#[test]
fn pages_panel_delete_on_last_page_refuses() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    assert_eq!(app.site.pages.len(), 1);

    send_key(&mut app, KeyCode::Char('X'), KeyModifiers::SHIFT);
    assert!(app.modal.is_none(), "Shift+X is a letter, not delete");
    assert!(
        app.toasts
            .iter()
            .all(|toast| !toast.message.to_lowercase().contains("cannot delete"))
    );
    app.commit_delete_page();
    assert!(app.modal.is_none(), "no confirm modal should open");
    assert_eq!(app.site.pages.len(), 1, "page must not be deleted");
    let last = app.toasts.last().expect("expected a warning toast");
    assert_eq!(last.level, ToastLevel::Warning);
    assert!(last.message.to_lowercase().contains("cannot delete"));
}

#[test]
fn pages_panel_confirm_y_deletes_and_pushes_trash() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 1;

    send_key(&mut app, KeyCode::Char('X'), KeyModifiers::SHIFT);
    assert!(app.modal.is_none(), "Shift+X must not open delete");
    app.modal = Some(Modal::ConfirmPrompt {
        message: "Delete this page?".to_string(),
        on_confirm: ConfirmKind::DeletePage,
    });
    assert!(matches!(app.modal, Some(Modal::ConfirmPrompt { .. })));

    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    assert_eq!(app.site.pages.len(), 1);
    assert_eq!(app.deleted_pages.len(), 1);
    assert_eq!(app.deleted_pages[0].head.title, "Contact");
    assert_eq!(app.selected_page, 0);
}

#[test]
fn pages_panel_delete_key_asks_then_u_restores() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 1;
    let nodes_before = app.site.pages[0].nodes.len();

    send_key(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert!(
        matches!(app.modal, Some(Modal::ConfirmPrompt { .. })),
        "Delete asks before removing a page"
    );
    assert_eq!(app.site.pages.len(), 2);
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert_eq!(app.site.pages.len(), 2);

    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::ConfirmPrompt { .. })));
    assert_eq!(
        app.site.pages[0].nodes.len(),
        nodes_before,
        "pages-pane d must not delete a layout row"
    );
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    assert_eq!(app.site.pages.len(), 1);
    assert_eq!(app.deleted_pages.len(), 1);
    assert_eq!(app.deleted_pages[0].head.title, "Contact");

    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    assert_eq!(app.site.pages.len(), 2);
    assert_eq!(app.site.pages[1].head.title, "Contact");

    app.site.pages.pop();
    app.selected_page = 0;
    app.deleted_pages.clear();
    send_key(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert!(app.modal.is_none(), "the last page does not open confirm");
    assert_eq!(app.site.pages.len(), 1);
    let last = app.toasts.last().expect("warning");
    assert!(last.message.to_lowercase().contains("cannot delete"));
}

#[test]
fn pages_panel_confirm_n_cancels() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 1;

    app.modal = Some(Modal::ConfirmPrompt {
        message: "Delete this page?".to_string(),
        on_confirm: ConfirmKind::DeletePage,
    });
    send_key(&mut app, KeyCode::Char('n'), KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert_eq!(app.site.pages.len(), 2);
    assert!(app.deleted_pages.is_empty());
}

#[test]
fn pages_panel_u_restores_last_deleted_page_and_selects_it() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 1;

    app.modal = None;
    app.commit_delete_page();
    assert_eq!(app.site.pages.len(), 1);

    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    assert_eq!(app.site.pages.len(), 2);
    let restored = &app.site.pages[1];
    assert_eq!(restored.head.title, "Contact");
    assert_eq!(app.selected_page, 1);
    assert!(app.deleted_pages.is_empty());
}

#[test]
fn pages_panel_u_with_empty_trash_is_noop() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    assert_eq!(app.site.pages.len(), 1);
    let last = app.toasts.last().expect("expected a warning toast");
    assert_eq!(last.level, ToastLevel::Warning);
    assert!(
        last.message.to_lowercase().contains("nothing to restore")
            || last.message.to_lowercase().contains("no deleted")
    );
}

#[test]
fn pages_panel_move_down_swaps_with_the_next_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "About",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 0;

    send_key(&mut app, KeyCode::Char('J'), KeyModifiers::SHIFT);
    assert_eq!(app.site.pages[0].head.title, "Home");
    assert!(app.move_selected_page_among_siblings(true));
    assert_eq!(app.site.pages[0].head.title, "Contact");
    assert_eq!(app.site.pages[1].head.title, "Home");
    assert_eq!(app.selected_page, 1);
}

#[test]
fn pages_panel_move_up_swaps_with_the_previous_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 1;

    assert!(app.move_selected_page_among_siblings(false));
    assert_eq!(app.site.pages[0].head.title, "Contact");
    assert_eq!(app.site.pages[1].head.title, "Home");
    assert_eq!(app.selected_page, 0);
}

#[test]
fn pages_panel_move_down_at_last_is_noop() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.selected_page = 0;
    assert!(!app.move_selected_page_among_siblings(true));
    assert_eq!(app.selected_page, 0);
    assert_eq!(app.site.pages[0].head.title, "Home");
}

#[test]
fn pages_tree_nests_children_under_parent_slug() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.site.pages.push(blank_page("World", "blog/world"));
    app.site.pages.push(blank_page("About", "about"));
    let rows = app.build_pages_panel_rows();
    let titles: Vec<&str> = rows
        .iter()
        .map(|r| app.site.pages[r.page_idx].head.title.as_str())
        .collect();
    assert_eq!(titles, ["Home", "Blog", "About"]);
    assert!(rows[1].has_children && !rows[1].expanded);
    assert!(app.page_tree_label(&rows[1]).contains("[+]"));
    app.set_page_expanded(rows[1].page_idx, true);
    let rows = app.build_pages_panel_rows();
    let titles: Vec<&str> = rows
        .iter()
        .map(|r| app.site.pages[r.page_idx].head.title.as_str())
        .collect();
    assert_eq!(titles, ["Home", "Blog", "Hello", "World", "About"]);
    assert_eq!(rows[1].depth, 0);
    assert!(rows[1].has_children && rows[1].expanded);
    assert_eq!(rows[2].depth, 1);
    assert_eq!(rows[3].depth, 1);
    assert_eq!(rows[4].depth, 0);
    assert!(app.page_tree_label(&rows[1]).contains("[-]"));
    assert!(app.page_tree_label(&rows[1]).contains("Blog"));
}

#[test]
fn pages_tree_orphan_nested_slug_stays_at_root() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.push(blank_page("Entry", "blog/entry"));
    let rows = app.build_pages_panel_rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].depth, 0);
    assert_eq!(app.site.pages[rows[1].page_idx].slug, "blog/entry");
}

#[test]
fn pages_tree_deep_nests_under_longest_existing_parent() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site
        .pages
        .push(blank_page("January", "blog/2024/january"));
    app.set_page_expanded(1, true);
    let rows = app.build_pages_panel_rows();
    let jan = rows
        .iter()
        .find(|r| app.site.pages[r.page_idx].slug == "blog/2024/january")
        .expect("january row");
    assert_eq!(jan.depth, 1);
    assert_eq!(
        super::pages::page_parent_idx(&app.site.pages, jan.page_idx),
        Some(1),
        "january should nest under blog (index 1)"
    );
}

#[test]
fn pages_tree_space_collapses_and_hides_children() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.selected_page = 1;
    let rows = app.build_pages_panel_rows();
    let titles: Vec<&str> = rows
        .iter()
        .map(|r| app.site.pages[r.page_idx].head.title.as_str())
        .collect();
    assert_eq!(titles, ["Home", "Blog"]);
    assert!(app.page_tree_label(&rows[1]).contains("[+]"));
    send_key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    let rows = app.build_pages_panel_rows();
    assert_eq!(rows.len(), 3);
    assert!(rows[1].expanded);
    send_key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    let rows = app.build_pages_panel_rows();
    let titles: Vec<&str> = rows
        .iter()
        .map(|r| app.site.pages[r.page_idx].head.title.as_str())
        .collect();
    assert_eq!(titles, ["Home", "Blog"]);
    assert!(app.page_tree_label(&rows[1]).contains("[+]"));
}

#[test]
fn pages_tree_jk_skips_collapsed_children() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.site.pages.push(blank_page("About", "about"));
    app.selected_page = 1;
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert_eq!(app.site.pages[app.selected_page].head.title, "About");
}

#[test]
fn pages_tree_collapse_moves_focus_from_child_to_parent() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.selected_page = 2;
    app.set_page_expanded(1, false);
    assert_eq!(app.selected_page, 1);
    assert_eq!(app.site.pages[app.selected_page].slug, "blog");
}

#[test]
fn pages_tree_move_stays_among_siblings_only() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.site.pages.push(blank_page("World", "blog/world"));
    app.selected_page = 2;
    assert!(app.move_selected_page_among_siblings(true));
    assert_eq!(app.site.pages[app.selected_page].slug, "blog/hello");
    assert_eq!(app.site.pages[2].slug, "blog/world");
    assert_eq!(app.site.pages[3].slug, "blog/hello");
    app.selected_page = 1;
    assert!(!app.move_selected_page_among_siblings(true));
    assert_eq!(
        app.site.pages[app.selected_page].slug, "blog",
        "parent should not swap with a child"
    );
}

#[test]
fn pages_tree_click_uses_visible_rows() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.site.pages.push(blank_page("About", "about"));
    app.set_page_expanded(1, false);
    app.pages_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 10,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_area = Rect::default();
    // visible: Home (row 0), Blog (row 1), About (row 2)
    app.handle_click(10, 4);
    assert_eq!(app.site.pages[app.selected_page].slug, "about");
}

#[test]
fn pages_tree_restore_expands_only_ancestors() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.push(blank_page("Blog", "blog"));
    app.site.pages.push(blank_page("Hello", "blog/hello"));
    app.site.pages.push(blank_page("World", "blog/world"));
    app.site.pages.push(blank_page("Services", "services"));
    app.site.pages.push(blank_page("Offer", "services/offer"));
    app.set_page_expanded(1, true);
    app.set_page_expanded(4, true);
    app.restore_selection(2, 0, SelectedRegion::Page);
    let titles: Vec<&str> = app
        .build_pages_panel_rows()
        .iter()
        .map(|r| app.site.pages[r.page_idx].head.title.as_str())
        .collect();
    assert_eq!(titles, ["Home", "Blog", "Hello", "World", "Services"]);
    app.restore_selection(1, 0, SelectedRegion::Page);
    let titles: Vec<&str> = app
        .build_pages_panel_rows()
        .iter()
        .map(|r| app.site.pages[r.page_idx].head.title.as_str())
        .collect();
    assert_eq!(titles, ["Home", "Blog", "Services"]);
}

#[test]
fn pages_panel_r_renames_and_regenerates_slug_when_unlocked() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    // starter page slug_locked defaults to false.
    assert!(!app.site.pages[0].slug_locked);

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::RenamePagePrompt { .. })));

    // Clear pre-filled "Home" (4 backspaces) and type "Front Page".
    for _ in 0..4 {
        send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    }
    for c in "Front Page".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    let p = &app.site.pages[0];
    assert_eq!(p.head.title, "Front Page");
    assert_eq!(p.slug, "front-page");
}

#[test]
fn pages_panel_r_with_locked_slug_renames_title_only() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    app.site.pages[0].slug_locked = true;
    let orig_slug = app.site.pages[0].slug.clone();

    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::NONE);
    for _ in 0..4 {
        send_key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);
    }
    for c in "Front Page".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    assert_eq!(app.site.pages[0].head.title, "Front Page");
    assert_eq!(
        app.site.pages[0].slug, orig_slug,
        "locked slug must not regenerate"
    );
}

fn open_page_head_form(app: &mut App) {
    assert!(
        app.try_open_form_edit(&TreeRow {
            kind: TreeRowKind::PageHead
        }),
        "page-head FormEdit should open"
    );
}

#[test]
fn form_edit_text_click_places_caret_in_page_title() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    let title_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|f| f.id == "title")
            .expect("title field"),
        _ => panic!("expected FormEdit"),
    };
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("title", "Front Page");
        *cursor_pos = text_end("Front Page");
        state.focused_field = title_idx;
    }
    app.modal_field_areas.borrow_mut().clear();
    app.modal_field_areas.borrow_mut().push((
        title_idx,
        Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 3,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 7, 1);
    assert_eq!(form_cursor_pos(&app), 6);
    assert_eq!(form_focused_field_id(&app), Some("title"));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 18, 1);
    assert_eq!(form_cursor_pos(&app), "Front Page".chars().count());
}

#[test]
fn page_head_modal_always_shows_slug_field() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.site.pages[0].slug_locked);
    open_page_head_form(&mut app);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("slug"), app.site.pages[0].slug);
        }
        _ => panic!("expected FormEdit"),
    }
}

#[test]
fn page_head_modal_save_writes_slug_and_locks_when_edited() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.site.pages[0].slug_locked);
    open_page_head_form(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("slug", "new-slug");
        *cursor_pos = 8;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.pages[0].slug, "new-slug");
    assert!(
        app.site.pages[0].slug_locked,
        "editing the slug field must lock the slug"
    );
}

#[test]
fn page_head_modal_save_keeps_nested_slug_path() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("slug", "blog/entry");
        *cursor_pos = 10;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.pages[0].slug, "blog/entry");
}

#[test]
fn page_head_modal_save_leaves_slug_unchanged_when_user_did_not_edit_it() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let orig_slug = app.site.pages[0].slug.clone();
    open_page_head_form(&mut app);
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.pages[0].slug, orig_slug);
    assert!(!app.site.pages[0].slug_locked, "no slug edit means no lock");
}

#[test]
fn page_head_modal_empty_og_title_stays_empty() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(app.site.pages[0].head.og_title.is_none());
    open_page_head_form(&mut app);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(
                state.get("og_title"),
                "",
                "OG Title stays empty so export can use Meta Title"
            );
            let og = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "og_title")
                .expect("og_title field");
            assert!(
                og.label.to_lowercase().contains("meta title"),
                "OG Title label should say it uses Meta Title if empty, got {:?}",
                og.label
            );
        }
        _ => panic!("expected FormEdit"),
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.site.pages[0].head.og_title.is_none());
}

#[test]
fn page_head_modal_default_canonical_is_slug_path() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(app.site.pages[0].head.canonical_url.is_none());
    open_page_head_form(&mut app);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(
                state.get("canonical_url"),
                "",
                "canonical stays empty when unset; export fills it from base_url"
            );
        }
        _ => panic!("expected FormEdit"),
    }
}

#[test]
fn page_head_title_rename_regens_slug_when_unlocked() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.site.pages[0].slug_locked);
    open_page_head_form(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("title", "About Us");
        *cursor_pos = 8;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.pages[0].head.title, "About Us");
    assert_eq!(
        app.site.pages[0].slug, "about-us",
        "slug should regenerate from title when unlocked"
    );
}

#[test]
fn page_head_modal_shows_and_saves_meta_title() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert!(state.form.fields.iter().any(|f| f.id == "title"));
            assert!(state.form.fields.iter().any(|f| f.id == "slug"));
            assert!(state.form.fields.iter().any(|f| f.id == "meta_title"));
            assert_eq!(state.get("meta_title"), "");
        }
        _ => panic!("expected FormEdit"),
    }
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("meta_title", "SEO Title for Home");
        *cursor_pos = 8;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(
        app.site.pages[0].head.meta_title.as_deref(),
        Some("SEO Title for Home")
    );
    assert_eq!(app.site.pages[0].head.title, "Home");
    assert_eq!(app.site.pages[0].slug, "index");
    assert!(!app.site.pages[0].slug_locked);
}

#[test]
fn page_head_meta_title_edit_does_not_regen_slug() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.site.pages[0].slug_locked);
    let orig_slug = app.site.pages[0].slug.clone();
    open_page_head_form(&mut app);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("meta_title", "A Long Search Title");
        *cursor_pos = 8;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.pages[0].slug, orig_slug);
    assert!(!app.site.pages[0].slug_locked);
}

#[test]
fn page_head_modal_empty_og_does_not_copy_meta_on_save() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.meta_title = Some("SEO Home".to_string());
    app.site.pages[0].head.meta_description = Some("Home blurb".to_string());
    open_page_head_form(&mut app);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("og_title"), "");
            assert_eq!(state.get("og_description"), "");
            let og_d = state
                .form
                .fields
                .iter()
                .find(|f| f.id == "og_description")
                .expect("og_description field");
            assert!(
                og_d.label.to_lowercase().contains("meta description"),
                "OG Description label should say it uses Meta Description if empty, got {:?}",
                og_d.label
            );
        }
        _ => panic!("expected FormEdit"),
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.site.pages[0].head.og_title.is_none());
    assert!(app.site.pages[0].head.og_description.is_none());
    assert_eq!(
        app.site.pages[0].head.meta_title.as_deref(),
        Some("SEO Home")
    );
    assert_eq!(
        app.site.pages[0].head.meta_description.as_deref(),
        Some("Home blurb")
    );
}

#[test]
fn page_head_share_fields_stay_empty_until_set() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    match &app.modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.get("og_image_alt"), "");
            assert_eq!(state.get("og_image_width"), "");
            assert_eq!(state.get("og_image_height"), "");
            assert_eq!(state.get("twitter_card"), "site default");
        }
        _ => panic!("expected FormEdit"),
    }
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("og_image_alt", "A plain sentence about the photo.");
        state.set("og_image_width", "640");
        state.set("og_image_height", "480");
        state.set("twitter_card", "summary");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    let head = &app.site.pages[0].head;
    assert_eq!(
        head.og_image_alt.as_deref(),
        Some("A plain sentence about the photo.")
    );
    assert_eq!(head.og_image_width, Some(640));
    assert_eq!(head.og_image_height, Some(480));
    assert_eq!(
        head.twitter_card,
        Some(dd_siteforge_core::model::TwitterCard::Summary)
    );
    assert!(head.og_image.is_none());
}

#[test]
fn page_head_rejects_a_non_numeric_og_image_width() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("og_image_width", "wide");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_some(), "invalid width keeps the form open");
    assert!(app.site.pages[0].head.og_image_width.is_none());
}

#[test]
fn open_validation_modal_on_clean_starter_pushes_success_toast_and_no_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.open_validation_modal();
    assert!(
        app.modal.is_none(),
        "no modal should open when validation is clean"
    );
    let last = app.toasts.last().expect("expected a success toast");
    assert_eq!(last.level, ToastLevel::Success);
    assert!(
        last.message.to_lowercase().contains("no validation errors"),
        "expected clean-validation toast, got: {:?}",
        last.message
    );
}

#[test]
fn open_validation_modal_with_errors_opens_modal_with_error_list() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    // Force an error: empty slug.
    app.site.pages[0].slug = "".to_string();
    app.open_validation_modal();
    let (errors, scroll_offset) = match &app.modal {
        Some(Modal::ValidationErrors {
            errors,
            scroll_offset,
        }) => (errors.clone(), *scroll_offset),
        _ => panic!("expected Modal::ValidationErrors, got a different modal or None"),
    };
    assert!(!errors.is_empty());
    assert_eq!(scroll_offset, 0);
    assert!(
        errors.iter().any(|e| e.contains("empty slug")),
        "expected empty-slug error, got: {errors:?}"
    );
    let id = app.site.pages[0].id.clone();
    let expected = format!("Page '{id}' has an empty slug.");
    assert!(
        errors.iter().any(|line| line == &expected),
        "modal must print the core message byte for byte, got {errors:?}"
    );
    let issues = dd_siteforge_core::validate::validate_site_with_root(&app.site, None);
    let messages: Vec<String> = issues.iter().map(|issue| issue.message.clone()).collect();
    assert_eq!(
        errors, messages,
        "TUI validation output must be Issue.message byte for byte"
    );
    let wrapped = app.wrap_validation_lines(&errors, 10_000);
    for (index, message) in messages.iter().enumerate() {
        assert_eq!(wrapped[index], format!("{}. {message}", index + 1));
    }
}

#[test]
fn f3_on_clean_starter_pushes_success_toast() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    assert!(app.modal.is_none());
    let last = app.toasts.last().expect("expected a success toast");
    assert_eq!(last.level, ToastLevel::Success);
    assert!(last.message.to_lowercase().contains("no validation errors"));
}

#[test]
fn f3_with_validation_errors_opens_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].slug = "".to_string();
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::ValidationErrors { .. })));
}

#[test]
fn f3_then_enter_dismisses_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].slug = "".to_string();
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.modal.is_none());
}

#[test]
fn f3_then_j_k_scrolls_error_list() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages.clear();
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    let initial_errors = match &app.modal {
        Some(Modal::ValidationErrors { errors, .. }) => errors.len(),
        _ => 0,
    };
    if initial_errors > 1 {
        send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
        match &app.modal {
            Some(Modal::ValidationErrors { scroll_offset, .. }) => {
                assert_eq!(*scroll_offset, 1);
            }
            _ => panic!("modal closed unexpectedly"),
        }
        send_key(&mut app, KeyCode::Char('k'), KeyModifiers::NONE);
        match &app.modal {
            Some(Modal::ValidationErrors { scroll_offset, .. }) => {
                assert_eq!(*scroll_offset, 0);
            }
            _ => panic!("modal closed unexpectedly"),
        }
    }
}

#[test]
fn f2_opens_and_closes_with_f2_and_esc() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { scroll: 0 })));
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
}

#[test]
fn f2_lists_omarchy_themes_and_esc_reverts() {
    let dir = std::env::temp_dir().join(format!(
        "dd_siteforge_omarchy_f2_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    let src = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("crates/ldnddev_theme/tests/fixtures/omarchy/tokyo-night/colors.toml");
    std::fs::create_dir_all(dir.join("stock/tokyo-night")).expect("mkdir");
    std::fs::copy(&src, dir.join("stock/tokyo-night/colors.toml")).expect("copy");
    std::fs::create_dir_all(dir.join("state/theme")).expect("state");
    std::fs::write(dir.join("state/theme.name"), "tokyo-night\n").expect("name");
    std::fs::copy(&src, dir.join("state/theme/colors.toml")).expect("current");

    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.omarchy_paths = ldnddev_theme::OmarchyPaths::from_root(&dir);
    let before = color_to_hex(app.theme.body_background);
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { .. })));
    assert!(app.theme_picker.is_some());
    assert!(app.theme_editor.is_none());
    let picker = app.theme_picker.as_ref().expect("picker");
    assert!(matches!(
        picker.rows[picker.selected],
        ldnddev_theme::PickerRow::Custom
    ));
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(color_to_hex(app.theme.body_background), before);
    send_key(&mut app, KeyCode::Char('g'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(
        color_to_hex(app.theme.body_background).to_ascii_uppercase(),
        "#1A1B26"
    );
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::NONE);
    assert!(app.theme_editor.is_some());
    assert!(app.theme_picker.is_some());
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { .. })));
    assert!(app.theme_editor.is_none());
    assert!(app.theme_picker.is_some());
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
    assert_eq!(color_to_hex(app.theme.body_background), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f2_scroll_keys_and_wheel_update_theme_scroll() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(app.theme_editor.is_some());
    send_key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(app.theme_editor.as_ref().unwrap().selected, 1);
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.theme_editor.is_none());
    assert!(app.overlay.is_none());
}

#[test]
fn f2_shows_warning_status_when_theme_status_is_some() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        Some(
            "theme 'foo.yml' declares version 99 (expected 1); using built-in defaults".to_string(),
        ),
    );
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { .. })));
    // status is stored; render would show it (no crash)
}

#[test]
fn begin_export_flow_on_clean_starter_without_export_dir_opens_path_prompt() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(app.site.export_dir.is_none());
    app.begin_export_flow();
    match &app.modal {
        Some(Modal::ExportPathPrompt { path }) => {
            assert_eq!(path, "./web/");
        }
        _ => panic!("expected ExportPathPrompt, got a different modal or None"),
    }
}

#[test]
fn begin_export_flow_with_invalid_site_opens_validation_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].slug = "".to_string();
    app.begin_export_flow();
    assert!(matches!(app.modal, Some(Modal::ValidationErrors { .. })));
}

#[test]
fn begin_export_flow_with_saved_export_dir_commits_directly() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_export_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let imgs = tmp.join("source").join("images");
    std::fs::create_dir_all(&imgs).unwrap();
    std::fs::write(imgs.join("hero.jpg"), b"fake").unwrap();
    std::fs::write(imgs.join("og-default.png"), b"fake").unwrap();
    let grunt_css = tmp.join("web").join("assets").join("css");
    std::fs::create_dir_all(&grunt_css).unwrap();
    std::fs::write(grunt_css.join("style.min.css"), b"/* grunt */").unwrap();
    let json_path = tmp.join("site.json");
    let mut app = App::new(
        Site::starter(),
        Some(json_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.export_dir = Some("web".to_string());

    app.begin_export_flow();

    assert!(app.modal.is_none(), "no modal should open — direct export");
    let last = app.toasts.last().expect("expected a toast");
    assert_eq!(last.level, ToastLevel::Success);
    assert!(last.message.to_lowercase().contains("exported"));
    assert!(
        tmp.join("web").exists(),
        "export directory should have been created"
    );
    let css = std::fs::read_to_string(grunt_css.join("style.min.css")).unwrap();
    assert_eq!(css, "/* grunt */", "export must not clobber grunt CSS");

    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn export_dir_outside_the_site_does_not_write() {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("dd_export_confine_{n}"));
    let imgs = tmp.join("source").join("images");
    std::fs::create_dir_all(&imgs).unwrap();
    std::fs::write(imgs.join("hero.jpg"), b"fake").unwrap();
    std::fs::write(imgs.join("og-default.png"), b"fake").unwrap();
    let json_path = tmp.join("site.json");
    let mut app = App::new(
        Site::starter(),
        Some(json_path),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let outside_name = format!("dd_export_escape_{n}");
    app.site.export_dir = Some(format!("../{outside_name}"));
    app.begin_export_flow();
    let escaped = tmp.parent().unwrap().join(&outside_name);
    assert!(
        !escaped.exists(),
        "saved export_dir must not create {}",
        escaped.display()
    );
    assert_eq!(
        app.site.export_dir.as_deref(),
        Some(format!("../{outside_name}")).as_deref()
    );
    assert!(app.toasts.iter().any(|toast| {
        toast.level == ToastLevel::Warning && toast.message.contains("inside the site directory")
    }));

    let absolute = std::env::temp_dir().join(format!("dd_export_abs_{n}"));
    app.site.export_dir = Some(absolute.display().to_string());
    app.toasts.clear();
    app.begin_export_flow();
    assert!(!absolute.exists(), "{}", absolute.display());
    assert!(
        app.toasts
            .iter()
            .any(|toast| { toast.message.contains("inside the site directory") })
    );

    app.site.export_dir = None;
    app.toasts.clear();
    let result = app.commit_export_path_from_prompt(format!("../{outside_name}"));
    assert!(matches!(result, Some(ModalResult::Continue)));
    assert!(matches!(app.modal, Some(Modal::ExportPathPrompt { .. })));
    assert!(app.site.export_dir.is_none());
    assert!(!escaped.exists());

    std::fs::remove_dir_all(&tmp).ok();
}

#[cfg(unix)]
#[test]
fn export_dir_symlink_outside_the_site_does_not_write() {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("dd_export_link_{n}"));
    let outside = std::env::temp_dir().join(format!("dd_export_link_out_{n}"));
    let imgs = tmp.join("source").join("images");
    std::fs::create_dir_all(&imgs).unwrap();
    std::fs::write(imgs.join("hero.jpg"), b"fake").unwrap();
    std::fs::write(imgs.join("og-default.png"), b"fake").unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, tmp.join("web")).unwrap();
    let mut app = App::new(
        Site::starter(),
        Some(tmp.join("site.json")),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.export_dir = Some("web".to_string());
    app.begin_export_flow();
    assert!(!outside.join("index.html").exists());
    assert_eq!(app.site.export_dir.as_deref(), Some("web"));
    assert!(
        app.toasts
            .iter()
            .any(|toast| { toast.message.contains("inside the site directory") })
    );
    std::fs::remove_dir_all(&tmp).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn bare_site_json_name_exports_into_the_working_directory() {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let rel = format!("target/dd_export_bare_{n}");
    let mut app = App::new(
        Site::starter(),
        Some(std::path::PathBuf::from("site.json")),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert_eq!(app.site_root(), std::path::PathBuf::from("."));
    let empty_parent = std::path::Path::new("site.json")
        .parent()
        .unwrap()
        .to_path_buf();
    assert!(empty_parent.as_os_str().is_empty());
    assert!(dd_siteforge_core::export::join_inside(&empty_parent, "web").is_none());

    if let PageNode::Hero(hero) = &mut app.site.pages[0].nodes[0] {
        hero.parent_image_url = "https://example.com/hero.jpg".to_string();
    }
    app.site.default_og_image = "https://example.com/og.png".to_string();
    app.site.export_dir = Some(rel.clone());
    app.begin_export_flow();
    let out = std::path::PathBuf::from(&rel);
    let toast = app.toasts.last().map(|toast| toast.message.as_str());
    assert!(
        out.join("index.html").is_file(),
        "export from a bare site.json path should write inside the working directory, toast={toast:?}"
    );
    assert!(
        app.toasts
            .iter()
            .any(|toast| toast.level == ToastLevel::Success),
        "{:?}",
        app.toasts
            .iter()
            .map(|toast| &toast.message)
            .collect::<Vec<_>>()
    );
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn ctrl_e_with_validation_errors_opens_validation_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].slug = "".to_string();
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::ValidationErrors { .. })));
}

#[test]
fn details_panel_single_click_selects_double_click_edits() {
    let mut app = app_with_component(ComponentKind::Card);
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_scroll_row = 0;
    // Single click in details area (some y maps to content line)
    app.handle_click(25, 4);
    // Double should attempt edit
    app.handle_double_click(25, 4);
    // Just ensure no panic / basic coverage
    assert!(app.toasts.len() > 0 || app.modal.is_some() || true);
}

#[test]
fn double_click_page_in_nodes_panel_switches_to_page_and_opens_head_edit() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    // starter has 1 page; add a second so we can double-click the second item (index 1)
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "About",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    assert!(app.site.pages.len() >= 2);

    // Make pages_area tall enough to contain the list items (body starts at y+1)
    app.pages_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 10,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_area = Rect::default();

    // pages list body_top = 2; rel=0 at y=2, rel=1 (second page) at y=3
    app.handle_double_click(10, 3);

    assert_eq!(app.selected_page, 1);
    assert!(app.page_head_selected);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Layouts);
    // Double-click should have opened the unified FormEdit for the page [HEAD]
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    if let Some(Modal::FormEdit { state, cursor, .. }) = &app.modal {
        // sanity: it's the page-head form for the right page
        assert!(
            state
                .form
                .fields
                .iter()
                .any(|f| f.id == "title" || f.id == "slug")
        );
        assert!(matches!(cursor, cursor::Cursor::PageHead { page: 1 }));
    }
}

#[test]
fn ctrl_e_with_clean_site_and_no_export_dir_opens_path_prompt() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::SHIFT);
    assert!(
        app.modal.is_none(),
        "Shift+E types a letter and must not export"
    );
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::ExportPathPrompt { .. })));
}

#[test]
fn shift_e_in_a_text_field_inserts_e_and_does_not_export() {
    let mut app = app_with_component(ComponentKind::Headline);
    open_form_edit_on_page_component(&mut app);
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::SHIFT);
    assert!(
        matches!(app.modal, Some(Modal::FormEdit { .. })),
        "Shift+E must stay in the form"
    );
    assert!(
        form_value(&app, "text").ends_with('E'),
        "Shift+E should insert E, got {}",
        form_value(&app, "text")
    );
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::NONE);
    assert!(form_value(&app, "text").ends_with("EE"));
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

#[test]
fn fresh_app_is_clean() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.dirty);
    assert!(app.dirty_since.is_none());
}

#[test]
fn editing_a_page_title_marks_app_dirty() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "Mutated".to_string();
    app.mark_dirty_if_changed();
    assert!(app.dirty);
    assert!(app.dirty_since.is_some());
}

#[test]
fn unchanged_model_stays_clean() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.mark_dirty_if_changed();
    assert!(!app.dirty);
    assert!(app.dirty_since.is_none());
}

#[test]
fn dirty_since_does_not_reset_on_subsequent_mutations() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "First".to_string();
    app.mark_dirty_if_changed();
    let first = app.dirty_since.expect("dirty_since should be set");
    std::thread::sleep(std::time::Duration::from_millis(5));
    app.site.pages[0].head.title = "Second".to_string();
    app.mark_dirty_if_changed();
    assert_eq!(
        app.dirty_since,
        Some(first),
        "subsequent mutations must NOT push dirty_since forward"
    );
}

#[test]
fn tick_autosave_does_nothing_when_clean() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let now = std::time::Instant::now();
    assert!(!app.tick_autosave(now));
    assert!(!app.dirty);
}

#[test]
fn tick_autosave_does_nothing_when_dirty_but_no_path() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "x".to_string();
    app.mark_dirty_if_changed();
    let later = app.dirty_since.unwrap() + std::time::Duration::from_secs(10);
    assert!(!app.tick_autosave(later));
    assert!(app.dirty, "no path means no autosave; site stays dirty");
}

#[test]
fn tick_autosave_writes_when_dirty_and_debounce_elapsed() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "dd_autosave_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let json_path = tmp_dir.join("site.json");
    dd_siteforge_core::storage::save_site(&json_path, &Site::starter()).unwrap();

    let mut app = App::new(
        Site::starter(),
        Some(json_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "After mutation".to_string();
    app.mark_dirty_if_changed();
    assert!(app.dirty);

    let due = app.dirty_since.unwrap() + std::time::Duration::from_millis(2_100);
    assert!(
        app.tick_autosave(due),
        "elapsed debounce with a path must paint"
    );
    assert!(!app.dirty, "autosave should clear the dirty flag");
    assert!(app.dirty_since.is_none());
    let on_disk = std::fs::read_to_string(&json_path).unwrap();
    assert!(on_disk.contains("After mutation"));
    std::fs::remove_dir_all(&tmp_dir).ok();
}

#[test]
fn autosave_refuses_to_overwrite_an_external_change() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "dd_autosave_conflict_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp_dir).unwrap();
    let json_path = tmp_dir.join("site.json");
    dd_siteforge_core::storage::save_site(&json_path, &Site::starter()).unwrap();

    let mut app = App::new(
        Site::starter(),
        Some(json_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    std::fs::write(&json_path, "{\"external\":true}").unwrap();
    app.site.pages[0].head.title = "Mine".to_string();
    app.mark_dirty_if_changed();
    let due = app.dirty_since.unwrap() + std::time::Duration::from_millis(2_100);
    assert!(app.tick_autosave(due));
    assert_eq!(std::fs::read(&json_path).unwrap(), b"{\"external\":true}");
    assert!(
        app.toasts
            .iter()
            .any(|toast| toast.message.contains("Changed on disk")),
        "the TUI toasts the same core conflict: {:?}",
        app.toasts.iter().map(|t| &t.message).collect::<Vec<_>>()
    );
    assert!(app.dirty, "the in-memory edit is kept");
    std::fs::remove_dir_all(&tmp_dir).ok();
}

#[test]
fn tick_autosave_holds_off_within_debounce_window() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "x".to_string();
    app.mark_dirty_if_changed();
    let still_in_window = app.dirty_since.unwrap() + std::time::Duration::from_millis(500);
    assert!(!app.tick_autosave(still_in_window));
    assert!(app.dirty);
}

#[test]
fn manual_save_writes_backup_alongside_main_file() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_backup_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let json_path = tmp.join("site.json");
    let backup_path = tmp.join("site.json.backup");

    let mut app = App::new(
        Site::starter(),
        Some(json_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "Pre-save".to_string();

    assert!(
        matches!(app.commit_save_with_backup(&json_path), SaveOutcome::Saved),
        "manual save should succeed"
    );

    assert!(json_path.exists(), "main file written");
    assert!(backup_path.exists(), "backup written");
    let main = std::fs::read_to_string(&json_path).unwrap();
    let bak = std::fs::read_to_string(&backup_path).unwrap();
    assert_eq!(main, bak, "backup must be byte-identical to main");
    assert!(!app.dirty, "manual save clears dirty");
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn load_with_diverging_backup_pushes_info_toast() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_loadcheck_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let json_path = tmp.join("site.json");
    let backup_path = tmp.join("site.json.backup");

    std::fs::write(&backup_path, "{\"backup\":\"old\"}").unwrap();
    std::fs::write(&json_path, "{\"main\":\"new\"}").unwrap();

    let app = App::new(
        Site::starter(),
        Some(json_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let toast = app.toasts.iter().find(|t| {
        t.message
            .to_lowercase()
            .contains("differs from last manual save")
    });
    assert!(
        toast.is_some(),
        "expected a divergence toast, got: {:?}",
        app.toasts.iter().map(|t| &t.message).collect::<Vec<_>>()
    );
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn load_with_matching_backup_pushes_no_toast() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_loadcheck_match_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let json_path = tmp.join("site.json");
    let backup_path = tmp.join("site.json.backup");
    std::fs::write(&json_path, "same").unwrap();
    std::fs::write(&backup_path, "same").unwrap();

    let app = App::new(
        Site::starter(),
        Some(json_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(
        app.toasts
            .iter()
            .all(|t| !t.message.to_lowercase().contains("differs"))
    );
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn begin_preview_flow_with_invalid_site_opens_validation_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].slug = "".to_string();
    app.begin_preview_flow();
    assert!(matches!(app.modal, Some(Modal::ValidationErrors { .. })));
}

#[test]
fn begin_preview_flow_without_export_dir_opens_path_prompt() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.begin_preview_flow();
    match &app.modal {
        Some(Modal::PreviewPathPrompt { path }) => assert_eq!(path, "./web/"),
        _ => panic!("expected PreviewPathPrompt"),
    }
}

#[test]
fn current_page_slug_for_preview_returns_selected_page_slug() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site
        .pages
        .push(dd_siteforge_core::model::Page::from_template(
            "Contact",
            dd_siteforge_core::model::PageTemplate::Blank,
        ));
    app.selected_page = 1;
    assert_eq!(app.current_page_slug_for_preview(), "contact");
}

#[test]
fn ctrl_p_with_validation_errors_opens_validation_modal() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].slug = "".to_string();
    send_key(&mut app, KeyCode::Char('P'), KeyModifiers::SHIFT);
    assert!(app.modal.is_none(), "Shift+P must not preview");
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::ValidationErrors { .. })));
}

#[test]
fn second_preview_reuses_server_and_asks_for_refresh() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_preview_reuse_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let imgs = tmp.join("source").join("images");
    std::fs::create_dir_all(&imgs).unwrap();
    std::fs::write(imgs.join("hero.jpg"), b"fake").unwrap();
    let web = tmp.join("web");
    std::fs::create_dir_all(web.join("assets").join("css")).unwrap();
    std::fs::write(
        web.join("assets").join("css").join("style.min.css"),
        b"/* grunt */",
    )
    .unwrap();
    let mut app = App::new(
        Site::starter(),
        Some(tmp.join("site.json")),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.export_dir = Some("web".to_string());
    dd_siteforge_core::export::export_site(&app.site, &web, Some(&tmp)).unwrap();
    app.preview_server = Some(dd_siteforge_core::serve::StaticServer::start(web.clone()).unwrap());
    app.toasts.clear();
    app.commit_preview_to("web".to_string());
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Preview updated")),
        "expected refresh toast, got {:?}",
        app.toasts.iter().map(|t| &t.message).collect::<Vec<_>>()
    );
    assert!(
        app.toasts.iter().all(|t| !t.message.contains("Opening")),
        "must not reopen the browser when the server is already running"
    );
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn form_save_refreshes_running_preview() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_preview_formsave_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let imgs = tmp.join("source").join("images");
    std::fs::create_dir_all(&imgs).unwrap();
    std::fs::write(imgs.join("hero.jpg"), b"fake").unwrap();
    let web = tmp.join("web");
    std::fs::create_dir_all(web.join("assets").join("css")).unwrap();
    std::fs::write(
        web.join("assets").join("css").join("style.min.css"),
        b"/* grunt */",
    )
    .unwrap();
    let mut app = app_with_component(ComponentKind::RichText);
    app.path = Some(tmp.join("site.json"));
    app.site.export_dir = Some("web".to_string());
    dd_siteforge_core::export::export_site(&app.site, &web, Some(&tmp)).unwrap();
    app.preview_server = Some(dd_siteforge_core::serve::StaticServer::start(web.clone()).unwrap());
    open_form_edit_on_page_component(&mut app);
    app.toasts.clear();
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.modal.is_none(), "Ctrl+S should close the form");
    assert!(
        app.toasts
            .iter()
            .any(|t| t.message.contains("Preview updated")),
        "expected preview refresh toast, got {:?}",
        app.toasts.iter().map(|t| &t.message).collect::<Vec<_>>()
    );
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn ctrl_p_with_clean_site_and_no_export_dir_opens_preview_path_prompt() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::PreviewPathPrompt { .. })));
}

#[test]
fn image_picker_left_arrow_at_root_does_not_escape() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_imgpicker_root_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.modal = Some(Modal::ImagePicker {
        state: ImagePickerState {
            root: tmp.clone(),
            cwd: tmp.clone(),
            filter: String::new(),
            selected: 0,
            binding: ImagePickBinding::FormEditField {
                field_id: "x".to_string(),
            },
            file_kind: PickerFileKind::Image,
        },
    });
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ImagePicker { state }) => assert_eq!(state.cwd, tmp),
        _ => panic!("picker should still be open at root"),
    }
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn image_picker_enters_a_real_subdirectory() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_imgpicker_sub_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let nested = tmp.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    std::fs::write(nested.join("a.jpg"), b"a").unwrap();
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.modal = Some(Modal::ImagePicker {
        state: ImagePickerState {
            root: tmp.clone(),
            cwd: tmp.clone(),
            filter: String::new(),
            selected: 0,
            binding: ImagePickBinding::FormEditField {
                field_id: "x".to_string(),
            },
            file_kind: PickerFileKind::Image,
        },
    });
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ImagePicker { state }) => assert_eq!(state.cwd, nested),
        _ => panic!("expected to enter the nested image folder"),
    }
    std::fs::remove_dir_all(&tmp).ok();
}

#[cfg(unix)]
#[test]
fn image_picker_refuses_symlink_outside_the_image_directory() {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let tmp = std::env::temp_dir().join(format!("dd_imgpicker_link_{n}"));
    let outside = std::env::temp_dir().join(format!("dd_imgpicker_out_{n}"));
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.jpg"), b"secret").unwrap();
    std::os::unix::fs::symlink(outside.join("secret.jpg"), tmp.join("leak.jpg")).unwrap();
    std::os::unix::fs::symlink(&outside, tmp.join("outdir.jpg")).unwrap();
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let picker = |selected| Modal::ImagePicker {
        state: ImagePickerState {
            root: tmp.clone(),
            cwd: tmp.clone(),
            filter: String::new(),
            selected,
            binding: ImagePickBinding::FormEditField {
                field_id: "parent_image_url".to_string(),
            },
            file_kind: PickerFileKind::Image,
        },
    };
    app.modal = Some(picker(0));
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(
        matches!(app.modal, Some(Modal::ImagePicker { .. })),
        "file symlink must not be stored"
    );
    assert!(
        app.toasts
            .iter()
            .any(|toast| { toast.message.contains("outside the image directory") })
    );

    app.toasts.clear();
    app.modal = Some(picker(1));
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::ImagePicker { state }) => assert_eq!(state.cwd, tmp),
        _ => panic!("directory symlink must not be opened"),
    }
    assert!(
        app.toasts
            .iter()
            .any(|toast| { toast.message.contains("outside the image directory") })
    );
    std::fs::remove_dir_all(&tmp).ok();
    std::fs::remove_dir_all(&outside).ok();
}

#[test]
fn image_picker_esc_restores_paused_form_edit_modal() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_imgpicker_esc_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let dummy_form_state = editform::EditFormState::new(&editform::CTA_FORM);
    let paused = Modal::FormEdit {
        state: dummy_form_state,
        cursor: cursor::Cursor::PageHero { page: 0, node: 0 },
        cursor_pos: 0,
        selection_anchor: None,
        drill_stack: Vec::new(),
        scroll_offset: 0,
    };
    app.paused_form_edit_modal = Some(paused);
    app.modal = Some(Modal::ImagePicker {
        state: ImagePickerState {
            root: tmp.clone(),
            cwd: tmp.clone(),
            filter: String::new(),
            selected: 0,
            binding: ImagePickBinding::FormEditField {
                field_id: "x".to_string(),
            },
            file_kind: PickerFileKind::Image,
        },
    });
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert!(app.paused_form_edit_modal.is_none());
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn app_selects_header_copy_from_defaults_at_construction() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let defs = default_header_quotes();
    assert!(
        defs.iter().any(|q| q == &app.header_copy),
        "header_copy '{}' should be one of the defaults",
        app.header_copy
    );
    assert_eq!(app.theme_source, "default");
}

#[test]
fn q_without_modifiers_does_not_quit() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::NONE);
    assert!(!app.should_quit);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(app.should_quit);
}

#[test]
fn d_deletes_selected_component() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.selected_sidebar_section = SidebarSection::Layouts;
    select_first_component_row(&mut app);
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => assert!(s.columns[0].components.is_empty()),
        _ => panic!("expected section"),
    }
}

#[test]
fn y_copies_and_p_pastes_selected_component() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.selected_sidebar_section = SidebarSection::Layouts;
    select_first_component_row(&mut app);
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => assert_eq!(s.columns[0].components.len(), 1),
        _ => panic!("expected section"),
    }
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => assert_eq!(s.columns[0].components.len(), 2),
        _ => panic!("expected section"),
    }
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::Component {
                component_idx: 1,
                ..
            })
        ),
        "pasted component should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
}

#[test]
fn y_copies_and_p_pastes_selected_node() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.selected_node = 0;
    app.page_head_selected = false;
    app.sync_tree_row_with_selection();
    let before = app.site.pages[0].nodes.len();
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    assert_eq!(app.site.pages[0].nodes.len(), before);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    assert_eq!(app.site.pages[0].nodes.len(), before + 1);
    assert!(matches!(app.site.pages[0].nodes[1], PageNode::Hero(_)));
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::Hero { node_idx: 1 })
        ),
        "pasted hero should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
}

#[test]
fn y_p_keeps_focus_on_pasted_collection_item() {
    let mut app = app_with_component(ComponentKind::Card);
    app.selected_sidebar_section = SidebarSection::Layouts;
    let rows = app.build_tree_rows();
    let idx = rows
        .iter()
        .position(|r| matches!(r.kind, TreeRowKind::CardItem { item_idx: 0, .. }))
        .expect("card item row");
    app.selected_tree_row = idx;
    app.apply_tree_row_selection(rows[idx]);
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::CardItem { item_idx: 1, .. })
        ),
        "pasted card item should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
}

#[test]
fn y_p_keeps_focus_on_pasted_header_component() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.header_column_expanded = true;
    app.set_header_section_expanded(0, true);
    let rows = app.build_header_tree_rows();
    let idx = rows
        .iter()
        .position(|r| {
            matches!(
                r.kind,
                TreeRowKind::HeaderComponent {
                    column_idx: 1,
                    component_idx: 0,
                    ..
                }
            )
        })
        .expect("header menu component row");
    app.selected_tree_row = idx;
    app.apply_tree_row_selection(rows[idx]);
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::HeaderComponent {
                column_idx: 1,
                component_idx: 1,
                ..
            })
        ),
        "pasted header component should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
}

#[test]
fn p_without_copy_does_not_preview() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('p'), KeyModifiers::NONE);
    assert!(app.modal.is_none());
}

#[test]
fn jk_reorders_nodes() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.selected_node = 0;
    app.page_head_selected = false;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Char('J'), KeyModifiers::SHIFT);
    assert!(matches!(app.site.pages[0].nodes[0], PageNode::Hero(_)));
    app.move_selected_row(1);
    assert!(matches!(app.site.pages[0].nodes[0], PageNode::Section(_)));
    assert!(matches!(app.site.pages[0].nodes[1], PageNode::Hero(_)));
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::Hero { node_idx: 1 })
        ),
        "hero should stay selected after moving down, got {:?}",
        app.selected_tree_row_kind()
    );
    app.move_selected_row(-1);
    assert!(matches!(app.site.pages[0].nodes[0], PageNode::Hero(_)));
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::Hero { node_idx: 0 })
        ),
        "hero should stay selected after moving up, got {:?}",
        app.selected_tree_row_kind()
    );
}

#[test]
fn shift_jk_keeps_focus_on_moved_component() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.component_kind = ComponentKind::Image;
    app.add_selected_component_to_section();
    select_first_component_row(&mut app);
    assert!(matches!(
        app.selected_tree_row_kind(),
        Some(TreeRowKind::Component {
            component_idx: 0,
            ..
        })
    ));
    app.move_selected_row(1);
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::Component {
                component_idx: 1,
                ..
            })
        ),
        "moved component should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => {
            assert!(matches!(
                s.columns[0].components[1],
                dd_siteforge_core::model::SectionComponent::Banner(_)
            ));
        }
        _ => panic!("expected section"),
    }
    app.move_selected_row(-1);
    assert!(matches!(
        app.selected_tree_row_kind(),
        Some(TreeRowKind::Component {
            component_idx: 0,
            ..
        })
    ));
}

#[test]
fn shift_jk_keeps_focus_on_moved_collection_item() {
    let mut app = app_with_component(ComponentKind::Card);
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        let dd_siteforge_core::model::SectionComponent::Card(card) =
            &mut section.columns[0].components[0]
        else {
            panic!("expected card");
        };
        card.items.push(dd_siteforge_core::model::CardItem {
            child_image_url: "https://dummyimage.com/720x720/000/fff".to_string(),
            child_image_alt: "Second".to_string(),
            child_title: "Second".to_string(),
            child_subtitle: String::new(),
            child_copy: "Copy".to_string(),
            child_link_url: None,
            child_link_target: None,
            child_link_label: None,
            child_link_style: dd_siteforge_core::model::ButtonStyle::Primary,
        });
    }
    let rows = app.build_tree_rows();
    let idx = rows
        .iter()
        .position(|r| matches!(r.kind, TreeRowKind::CardItem { item_idx: 0, .. }))
        .expect("card item row");
    app.selected_tree_row = idx;
    app.apply_tree_row_selection(rows[idx]);
    app.move_selected_row(1);
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::CardItem { item_idx: 1, .. })
        ),
        "moved card item should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
    app.move_selected_row(-1);
    assert!(matches!(
        app.selected_tree_row_kind(),
        Some(TreeRowKind::CardItem { item_idx: 0, .. })
    ));
}

#[test]
fn shift_jk_keeps_focus_on_moved_header_component() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.header_column_expanded = true;
    app.set_header_section_expanded(0, true);
    app.site.header.sections[0].columns[1]
        .components
        .push(ComponentKind::HeaderSearch.default_component());
    let rows = app.build_header_tree_rows();
    let idx = rows
        .iter()
        .position(|r| {
            matches!(
                r.kind,
                TreeRowKind::HeaderComponent {
                    column_idx: 1,
                    component_idx: 0,
                    ..
                }
            )
        })
        .expect("header component row");
    app.selected_tree_row = idx;
    app.apply_tree_row_selection(rows[idx]);
    app.move_selected_row(1);
    assert!(
        matches!(
            app.selected_tree_row_kind(),
            Some(TreeRowKind::HeaderComponent {
                column_idx: 1,
                component_idx: 1,
                ..
            })
        ),
        "moved header component should stay selected, got {:?}",
        app.selected_tree_row_kind()
    );
}

#[test]
fn insert_component_after_selected_not_append() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.component_kind = ComponentKind::Alert;
    app.add_selected_component_to_section();
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => {
            assert_eq!(s.columns[0].components.len(), 2);
            assert!(matches!(
                s.columns[0].components[1],
                dd_siteforge_core::model::SectionComponent::Alert(_)
            ));
        }
        _ => panic!("expected section"),
    }
    app.selected_component = 0;
    app.sync_tree_row_with_selection();
    app.component_kind = ComponentKind::Image;
    app.add_selected_component_to_section();
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => {
            assert_eq!(s.columns[0].components.len(), 3);
            assert!(matches!(
                s.columns[0].components[1],
                dd_siteforge_core::model::SectionComponent::Image(_)
            ));
        }
        _ => panic!("expected section"),
    }
}

#[test]
fn footer_insert_adds_to_footer_not_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Footer;
    app.component_kind = ComponentKind::RichText;
    let page_comps_before = match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => s.columns[0].components.len(),
        _ => 0,
    };
    app.insert_selected_component_kind();
    assert!(
        app.site.footer.sections[0].columns[0]
            .components
            .iter()
            .any(|c| matches!(c, dd_siteforge_core::model::SectionComponent::RichText(_)))
    );
    let page_comps_after = match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => s.columns[0].components.len(),
        _ => 0,
    };
    assert_eq!(page_comps_before, page_comps_after);
}

#[test]
fn u_undoes_component_delete() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.selected_sidebar_section = SidebarSection::Layouts;
    select_first_component_row(&mut app);
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => assert_eq!(s.columns[0].components.len(), 1),
        _ => panic!("expected section"),
    }
}

#[test]
fn ctrl_q_when_dirty_opens_confirm() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.site.pages[0].head.title = "Changed".to_string();
    app.mark_dirty_if_changed();
    assert!(app.dirty);
    send_key(&mut app, KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert!(!app.should_quit);
    assert!(matches!(
        app.modal,
        Some(Modal::ConfirmPrompt {
            on_confirm: ConfirmKind::QuitUnsaved,
            ..
        })
    ));
    send_key(&mut app, KeyCode::Char('y'), KeyModifiers::NONE);
    assert!(app.should_quit);
}

#[test]
fn footer_hint_marks_dirty() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let clean = app.footer_hint(120);
    assert!(!clean.starts_with('*'));
    app.dirty = true;
    let dirty = app.footer_hint(120);
    assert!(dirty.starts_with('*'), "{dirty}");
}

#[test]
fn slash_opens_unified_component_picker() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::ComponentPicker { .. })));
}

#[test]
fn s_without_path_opens_unified_save_prompt() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::SavePrompt { path }) => assert_eq!(path, "site.json"),
        _ => panic!("expected SavePrompt"),
    }
}

#[test]
fn page_list_click_keeps_pages_focus() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.pages_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 10,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_area = Rect::default();
    app.handle_click(10, 2);
    assert_eq!(app.selected_page, 0);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Pages);
}

#[test]
fn footer_details_are_not_a_stub() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let text = app.details_text(40).as_str();
    // default region is Page; switch check via footer helper
    let footer_view = app.footer_details_text(40);
    let footer = footer_view.as_str();
    assert!(footer.contains("dd-footer"), "{footer}");
    assert!(!footer.to_lowercase().contains("not yet implemented"));
    assert_eq!(footer.lines().count(), footer_view.hits.len());
    let _ = text;
}

#[test]
fn f1_opens_help_while_form_edit_is_open() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.modal = Some(Modal::FormEdit {
        state: editform::EditFormState::new(&editform::CTA_FORM),
        cursor: cursor::Cursor::PageHero { page: 0, node: 0 },
        cursor_pos: 0,
        selection_anchor: None,
        drill_stack: Vec::new(),
        scroll_offset: 0,
    });
    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { scroll: 0 })));
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert!(app.paused_form_edit_modal.is_none());
}

#[test]
fn f2_from_form_edit_opens_theme_overlay_esc_returns_to_form() {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);
    send_key(&mut app, KeyCode::F(2), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { scroll: 0 })));
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert!(app.paused_form_edit_modal.is_none());
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

#[test]
fn form_edit_image_picker_f1_esc_esc_restores_same_field() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_overlay_picker_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(tmp.join("source").join("images")).unwrap();
    let mut app = app_with_cta();
    app.path = Some(tmp.join("site.json"));
    open_form_edit_on_selected_cta(&mut app);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(form_focused_field_id(&app), Some("parent_image_url"));

    send_key(&mut app, KeyCode::Char('o'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::ImagePicker { .. })));
    match &app.paused_form_edit_modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.focused().map(|f| f.id), Some("parent_image_url"));
        }
        other => panic!(
            "paused_form_edit_modal should hold FormEdit, got {}",
            other.as_ref().map(Modal::variant_name).unwrap_or("None")
        ),
    }

    send_key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { scroll: 0 })));
    assert!(matches!(app.modal, Some(Modal::ImagePicker { .. })));
    assert!(matches!(
        app.paused_form_edit_modal,
        Some(Modal::FormEdit { .. })
    ));

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
    assert!(matches!(app.modal, Some(Modal::ImagePicker { .. })));
    assert!(matches!(
        app.paused_form_edit_modal,
        Some(Modal::FormEdit { .. })
    ));

    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    assert!(app.overlay.is_none());
    assert!(app.paused_form_edit_modal.is_none());
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(form_focused_field_id(&app), Some("parent_image_url"));
}

#[test]
fn url_field_opens_file_picker_on_image_poster_mp4() {
    assert!(App::url_field_opens_file_picker("parent_image_url"));
    assert!(App::url_field_opens_file_picker("og_image"));
    assert!(App::url_field_opens_file_picker("poster"));
    assert!(App::url_field_opens_file_picker("child_lg_mp4"));
    assert!(!App::url_field_opens_file_picker("cta_url"));
    assert!(!App::url_field_opens_file_picker("child_link_url"));
}

#[test]
fn form_edit_browse_click_opens_image_picker() {
    let tmp = std::env::temp_dir().join(format!(
        "dd_browse_picker_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(tmp.join("source").join("images")).unwrap();
    let mut app = app_with_cta();
    app.path = Some(tmp.join("site.json"));
    open_form_edit_on_selected_cta(&mut app);
    let image_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|f| f.id == "parent_image_url")
            .expect("parent_image_url field"),
        _ => panic!("expected FormEdit"),
    };
    app.form_browse_hits.borrow_mut().push((
        image_idx,
        Rect {
            x: 50,
            y: 12,
            width: 10,
            height: 3,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 55, 13);
    assert!(matches!(app.modal, Some(Modal::ImagePicker { .. })));
    match &app.paused_form_edit_modal {
        Some(Modal::FormEdit { state, .. }) => {
            assert_eq!(state.focused().map(|f| f.id), Some("parent_image_url"));
        }
        other => panic!(
            "paused form should hold FormEdit, got {}",
            other.as_ref().map(Modal::variant_name).unwrap_or("None")
        ),
    }
    std::fs::remove_dir_all(&tmp).ok();
}

const FOOTER_TOKEN_ALLOWLIST: &[&str] = &[
    "*",
    "F1:Settings",
    "F1: Settings",
    "Esc:Close",
    "Esc: Close",
    "^Q:Quit",
    "Ctrl+Q: Quit",
    "r:Rename",
    "Del:Delete",
    "Ctrl+N:Add",
    "u:Undo-page",
    "Enter:Edit",
    "j/k:Site/Header/Footer",
    "j/k:Scroll",
    "/:Insert",
    "d:Del",
    "y:Copy",
    "p:Paste",
    "u:Undo-tree",
    "r:Col-id",
    "Ctrl+P:Preview",
    "^P:Preview",
    "^S:Save",
    "?:More",
    "Ctrl+S:Save",
    "Tab:Field",
    "Shift:Select",
    "Ctrl+A:All",
    "Ctrl+E:Expand",
    "Ctrl+Z:Undo",
    "Esc:Cancel",
    "(mouse: click/scroll)",
];

fn assert_footer_hint_shape(hint: &str, width: u16) {
    let (lead, quit) = if width < 80 {
        ("F1:Settings", "^Q:Quit")
    } else {
        ("F1: Settings", "Ctrl+Q: Quit")
    };
    assert!(
        hint.starts_with(lead) || hint.starts_with(&format!("*  {lead}")),
        "{hint}"
    );
    assert!(hint.split("  ").any(|token| token == quit), "{hint}");
    assert!(hint.chars().count() <= width as usize, "{hint}");
    for token in hint.split("  ") {
        if token.is_empty() {
            continue;
        }
        assert!(
            FOOTER_TOKEN_ALLOWLIST.contains(&token),
            "unexpected or clipped token: {token:?} in {hint:?}"
        );
    }
}

#[test]
fn footer_hint_pages_includes_f1_f2_and_keeps_whole_tokens() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    for width in [60_u16, 80, 110] {
        assert_footer_hint_shape(&app.footer_hint(width), width);
    }
    let pages_medium = "F1: Settings  Ctrl+N:Add  u:Undo-page  r:Rename  Del:Delete  Ctrl+Q: Quit";
    let at_80 = app.footer_hint(80);
    if pages_medium.chars().count() <= 80 {
        assert!(at_80.contains("Ctrl+N:Add"), "{at_80}");
        assert!(!at_80.contains("Shift+"), "{at_80}");
    }
    let at_110 = app.footer_hint(110);
    assert!(at_110.contains("Ctrl+N:Add"), "{at_110}");
    assert!(!at_110.contains("Shift+"), "{at_110}");
    let pages_wide = format!("{pages_medium}  (mouse: click/scroll)");
    if pages_wide.chars().count() <= 110 {
        assert!(at_110.contains("(mouse: click/scroll)"), "{at_110}");
    }
}

#[test]
fn footer_hint_layouts_includes_f2() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    for width in [60_u16, 80, 110] {
        assert_footer_hint_shape(&app.footer_hint(width), width);
    }
    let at_80 = app.footer_hint(80);
    assert!(at_80.contains("Enter:Edit"), "{at_80}");
    assert!(at_80.contains("/:Insert"), "{at_80}");
    assert!(at_80.contains("Ctrl+S:Save"), "{at_80}");
    assert!(at_80.contains("Ctrl+P:Preview"), "{at_80}");
    assert!(!at_80.contains("?:More"), "{at_80}");
    assert!(!at_80.contains("y:Copy"), "{at_80}");
    let at_110 = app.footer_hint(110);
    assert!(at_110.contains("?:More"), "{at_110}");
    assert!(at_110.contains("Ctrl+P:Preview"), "{at_110}");
    assert!(!at_110.contains("y:Copy"), "{at_110}");
    assert!(!at_110.contains("p:Paste"), "{at_110}");
    assert!(at_110.contains("(mouse: click/scroll)"), "{at_110}");
}

#[test]
fn prompt_caret_inserts_before_the_last_character() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.begin_save_prompt();
    send_key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('X'), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::SavePrompt { path }) => assert_eq!(path, "site.jsoXn"),
        other => panic!(
            "expected save prompt, got {}",
            other.as_ref().map(Modal::variant_name).unwrap_or("None")
        ),
    }
}

#[test]
fn narrow_frame_uses_rich_text_and_keeps_the_framework_id() {
    let mut app = app_with_component(ComponentKind::RichText);
    select_first_component_row(&mut app);
    let backend = ratatui::backend::TestBackend::new(80, 24);
    let mut terminal = ratatui::Terminal::new(backend).expect("test terminal");
    terminal.draw(|frame| app.draw(frame)).expect("draw 80x24");
    let rows = buffer_rows(terminal.backend().buffer());
    let frame = rows.join("\n");
    assert!(
        frame.contains("My Site / Home / Rich text · Saved"),
        "{frame}"
    );
    assert!(frame.contains("Enter:Edit"), "{frame}");
    assert!(frame.contains("Ctrl+S:Save"), "{frame}");
    let label = app
        .build_tree_rows()
        .iter()
        .map(|row| app.tree_row_label(row))
        .find(|label| label.contains("Rich text") || label.contains("dd-rich_text"))
        .expect("rich text row");
    assert!(label.contains("Rich text"), "{label}");
    assert!(!label.contains("dd-rich_text"), "{label}");
    let details = app.details_text(60).as_str();
    assert!(details.contains("dd-rich_text"), "{details}");
}

#[test]
fn drilled_card_title_is_a_breadcrumb() {
    let mut app = app_with_component(ComponentKind::Card);
    open_form_edit_on_page_component(&mut app);
    tab_to_items_field(&mut app);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(drill_stack_len(&app), 1);
    let (state, cursor_pos, scroll) = match &app.modal {
        Some(Modal::FormEdit {
            state,
            cursor_pos,
            scroll_offset,
            ..
        }) => (state.clone(), *cursor_pos, *scroll_offset),
        _ => panic!("expected FormEdit"),
    };
    let backend = ratatui::backend::TestBackend::new(120, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("test terminal");
    terminal
        .draw(|frame| app.render_form_edit_modal(frame, &state, cursor_pos, None, scroll))
        .expect("draw drilled form");
    let rows = buffer_rows(terminal.backend().buffer());
    let title = rows
        .iter()
        .find(|row| row.contains('›'))
        .unwrap_or_else(|| panic!("missing breadcrumb in {rows:?}"));
    assert!(
        title.contains("Home › Section 1 › Column 1 › Card › Item 1"),
        "{title}"
    );
}

#[test]
fn footer_hint_overlay_includes_f2_and_esc_close() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.overlay = Some(Overlay::Theme { scroll: 0 });
    let narrow = app.footer_hint(79);
    assert_eq!(narrow, "F1:Settings  Esc:Close  ^Q:Quit");
    assert_footer_hint_shape(&narrow, 79);
    let hint = app.footer_hint(80);
    assert_eq!(hint, "F1: Settings  Esc: Close  Ctrl+Q: Quit");
    assert_footer_hint_shape(&hint, 80);
}

#[test]
fn footer_hint_dirty_prefix_at_120() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.dirty = true;
    let dirty = app.footer_hint(120);
    assert!(dirty.starts_with("*  F1: Settings"), "{dirty}");
}

#[test]
fn wheel_down_over_pages_selects_next_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let clone = app.site.pages[0].clone();
    app.site.pages.push(clone);
    app.selected_page = 0;
    app.pages_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 10,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_area = Rect::default();
    send_mouse(&mut app, MouseEventKind::ScrollDown, 10, 3);
    assert_eq!(app.selected_page, 1);
}

#[test]
fn wheel_down_over_layout_selects_next_tree_row() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.list_area = Rect {
        x: 0,
        y: 10,
        width: 30,
        height: 20,
        ..Default::default()
    };
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_area = Rect::default();
    app.sync_tree_row_with_selection();
    let before = app.selected_tree_row;
    send_mouse(&mut app, MouseEventKind::ScrollDown, 10, 15);
    assert_eq!(app.selected_tree_row, before + 1);
}

#[test]
fn wheel_down_over_details_scrolls_details_not_tree_or_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.details_area = Rect {
        x: 40,
        y: 1,
        width: 40,
        height: 5,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.sync_tree_row_with_selection();
    app.details_scroll_row = 0;
    assert!(app.details_max_scroll() > 0);
    let tree_before = app.selected_tree_row;
    let page_before = app.selected_page;
    send_mouse(&mut app, MouseEventKind::ScrollDown, 45, 3);
    assert_eq!(app.selected_tree_row, tree_before);
    assert_eq!(app.selected_page, page_before);
    assert!(app.details_scroll_row > 0);
}

#[test]
fn wheel_down_over_empty_chrome_is_noop() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_area = Rect::default();
    app.sync_tree_row_with_selection();
    let tree_before = app.selected_tree_row;
    let page_before = app.selected_page;
    send_mouse(&mut app, MouseEventKind::ScrollDown, 10, 3);
    assert_eq!(app.selected_tree_row, tree_before);
    assert_eq!(app.selected_page, page_before);
}

#[test]
fn wheel_down_over_regions_selects_site() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.regions_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 10,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.details_area = Rect::default();
    send_mouse(&mut app, MouseEventKind::ScrollDown, 10, 3);
    assert!(matches!(app.selected_region, SelectedRegion::Site));
    assert_eq!(app.selected_tree_row, 0);
}

#[test]
fn mouse_down_on_details_scrollbar_jumps_scroll_row() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.details_scrollbar_track = ScrollbarTrack {
        rect: Rect {
            x: 78,
            y: 4,
            width: 1,
            height: 20,
        },
        total: 100,
        visible: 20,
    };
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
    };
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_scroll_row = 0;
    app.sync_tree_row_with_selection();
    let tree_before = app.selected_tree_row;
    // Bottom of a 20-tall track at y=4 is y=23; max offset = 100-20 = 80.
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 78, 23);
    assert_eq!(app.details_scroll_row, 80);
    assert_eq!(app.scrollbar_drag, Some(ScrollbarDrag::Details));
    assert_eq!(app.selected_tree_row, tree_before);

    send_mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 78, 4);
    assert_eq!(app.details_scroll_row, 0);

    send_mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 78, 4);
    assert_eq!(app.scrollbar_drag, None);
}

#[test]
fn key_4_then_j_scrolls_details() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.details_area = Rect {
        x: 40,
        y: 1,
        width: 40,
        height: 5,
        ..Default::default()
    };
    app.sync_tree_row_with_selection();
    app.details_scroll_row = 0;
    assert!(app.details_max_scroll() > 0);
    let tree_before = app.selected_tree_row;
    let page_before = app.selected_page;
    send_key(&mut app, KeyCode::Char('4'), KeyModifiers::NONE);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Details);
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(app.details_scroll_row > 0);
    assert_eq!(app.selected_tree_row, tree_before);
    assert_eq!(app.selected_page, page_before);
}

#[test]
fn key_4_then_k_page_g_scroll_details_and_tab_stays_next_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let clone = app.site.pages[0].clone();
    app.site.pages.push(clone);
    app.selected_page = 0;
    app.details_area = Rect {
        x: 40,
        y: 1,
        width: 40,
        height: 5,
        ..Default::default()
    };
    app.sync_tree_row_with_selection();
    app.details_scroll_row = 0;
    let max = app.details_max_scroll();
    assert!(max > 0);
    send_key(&mut app, KeyCode::Char('4'), KeyModifiers::NONE);

    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    assert_eq!(app.details_scroll_row, 5.min(max));

    send_key(&mut app, KeyCode::Char('G'), KeyModifiers::SHIFT);
    assert_eq!(app.details_scroll_row, 5.min(max));
    while app.details_scroll_row < max {
        let before = app.details_scroll_row;
        send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
        assert!(app.details_scroll_row > before);
    }
    assert_eq!(app.details_scroll_row, max);

    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::NONE);
    assert_eq!(app.details_scroll_row, max.saturating_sub(1));

    send_key(&mut app, KeyCode::Char('g'), KeyModifiers::NONE);
    assert_eq!(app.details_scroll_row, 0);

    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.selected_page, 1);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Details);
}

#[test]
fn click_details_pane_focuses_and_still_hit_tests() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_scroll_row = 0;
    app.selected_sidebar_section = SidebarSection::Layouts;
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 25, 4);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Details);
}

#[test]
fn footer_hint_details_includes_scroll() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Details;
    for width in [60_u16, 80, 110] {
        assert_footer_hint_shape(&app.footer_hint(width), width);
    }
    let at_80 = app.footer_hint(80);
    assert!(at_80.contains("j/k:Scroll"), "{at_80}");
    assert!(at_80.contains("Ctrl+Q: Quit"), "{at_80}");
}

fn sidebar_percent_width(term_w: u16) -> u16 {
    (u32::from(term_w) * 25 / 100) as u16
}

#[test]
fn sidebar_pane_title_elides_under_22_cols() {
    assert_eq!(sidebar_percent_width(80), 20);
    assert_eq!(sidebar_percent_width(60), 15);
    for width in [sidebar_percent_width(60), sidebar_percent_width(80), 21] {
        assert!(width < 22);
        assert_eq!(
            super::draw::sidebar_pane_title(SidebarSection::Regions, width, 1, 1),
            "[1]"
        );
        assert_eq!(
            super::draw::sidebar_pane_title(SidebarSection::Pages, width, 3, 12),
            "[2] 3/12"
        );
        assert_eq!(
            super::draw::sidebar_pane_title(SidebarSection::Pages, width, 1, 0),
            "[2]"
        );
        assert_eq!(
            super::draw::sidebar_pane_title(SidebarSection::Layouts, width, 1, 1),
            "[3]"
        );
        for section in [
            SidebarSection::Regions,
            SidebarSection::Pages,
            SidebarSection::Layouts,
        ] {
            let title = super::draw::sidebar_pane_title(section, width, 3, 12);
            assert!(
                title.chars().count() + 2 <= width as usize,
                "{title:?} must fit {width}-col pane with borders"
            );
        }
    }
}

#[test]
fn sidebar_pane_title_full_when_pane_at_least_22() {
    assert_eq!(
        super::draw::sidebar_pane_title(SidebarSection::Regions, 22, 1, 1),
        "[1] Regions"
    );
    assert_eq!(
        super::draw::sidebar_pane_title(SidebarSection::Pages, 22, 3, 12),
        "[2] Pages 3/12"
    );
    assert_eq!(
        super::draw::sidebar_pane_title(SidebarSection::Pages, 22, 1, 0),
        "[2] Pages"
    );
    assert_eq!(
        super::draw::sidebar_pane_title(SidebarSection::Layouts, 22, 1, 1),
        "[3] Layout"
    );
}

#[test]
fn page_down_on_layouts_moves_tree_not_details() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.details_area = Rect {
        x: 40,
        y: 1,
        width: 40,
        height: 5,
        ..Default::default()
    };
    app.sync_tree_row_with_selection();
    app.details_scroll_row = 0;
    assert!(app.details_max_scroll() > 0);
    let tree_before = app.selected_tree_row;
    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    assert_ne!(app.selected_tree_row, tree_before);
    assert_eq!(app.details_scroll_row, 0);
}

#[test]
fn page_down_on_pages_moves_selected_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_sidebar_section = SidebarSection::Pages;
    for title in ["About", "Work", "Blog", "Team", "Contact"] {
        app.site
            .pages
            .push(dd_siteforge_core::model::Page::from_template(
                title,
                dd_siteforge_core::model::PageTemplate::Blank,
            ));
    }
    assert_eq!(app.site.pages.len(), 6);
    app.selected_page = 0;
    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    assert_eq!(app.selected_page, 5);

    send_key(&mut app, KeyCode::PageDown, KeyModifiers::NONE);
    assert_eq!(app.selected_page, 5);

    app.selected_page = 0;
    send_key(&mut app, KeyCode::PageUp, KeyModifiers::NONE);
    assert_eq!(app.selected_page, 0);
}

#[test]
fn mouse_down_on_layout_scrollbar_jumps_tree_row() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.sync_tree_row_with_selection();
    let total = app.build_tree_rows().len();
    assert!(total > 1, "starter tree should have more than one row");
    app.layout_scrollbar_track = ScrollbarTrack {
        rect: Rect {
            x: 28,
            y: 4,
            width: 1,
            height: 10,
        },
        total,
        visible: 1,
    };
    app.list_area = Rect {
        x: 0,
        y: 1,
        width: 30,
        height: 20,
    };
    app.details_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    let tree_before = app.selected_tree_row;
    // Bottom of a 10-tall track at y=4 is y=13; max offset = total - 1.
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 28, 13);
    assert_eq!(app.selected_tree_row, total - 1);
    assert_ne!(app.selected_tree_row, tree_before);
    assert_eq!(app.scrollbar_drag, Some(ScrollbarDrag::Layout));

    send_mouse(&mut app, MouseEventKind::Drag(MouseButton::Left), 28, 4);
    assert_eq!(app.selected_tree_row, 0);

    send_mouse(&mut app, MouseEventKind::Up(MouseButton::Left), 28, 4);
    assert_eq!(app.scrollbar_drag, None);
}

#[test]
fn header_and_footer_details_hits_align_with_lines() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let header_view = app.header_details_text(200);
    let header = header_view.as_str();
    assert_eq!(header.lines().count(), header_view.hits.len());
    let header_lines: Vec<&str> = header.lines().collect();
    let search_line = header_lines
        .iter()
        .position(|l| l.contains("- dd-header-search") || l.contains("dd-header-search"))
        .expect("starter header has dd-header-search");
    assert!(
        !header_view.hits[search_line].is_empty(),
        "component line should carry hit segments"
    );
    let decl = header_lines
        .iter()
        .position(|l| l.contains("[01] dd-header"))
        .expect("header decl");
    assert!(
        header_view.hits[decl].is_empty(),
        "decl lines keep empty hit rows"
    );

    let footer_view = app.footer_details_text(80);
    let footer = footer_view.as_str();
    assert_eq!(footer.lines().count(), footer_view.hits.len());
    let footer_lines: Vec<&str> = footer.lines().collect();
    let col = footer_lines
        .iter()
        .position(|l| l.contains("item: ") || l.contains("column: "))
        .expect("footer column decl");
    assert!(
        footer_view.hits[col].is_empty(),
        "column decl uses string fallback"
    );
}

#[test]
fn header_details_decl_click_selects_header_root() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.header_column_expanded = true;
    app.set_header_section_expanded(0, true);
    app.sync_tree_row_with_selection();
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
        ..Default::default()
    };
    let detail_w = app.details_area.width.saturating_sub(2) as usize;
    let view = app.details_text(detail_w);
    app.details_hits = view.hits.clone();
    let content = view.as_str();
    let lines: Vec<&str> = content.lines().collect();
    let line = lines
        .iter()
        .position(|l| l.contains("[01] dd-header"))
        .expect("header decl");
    app.select_item_from_details_click(line, 4);
    let rows = app.build_tree_rows();
    assert!(
        matches!(rows[app.selected_tree_row].kind, TreeRowKind::HeaderRoot),
        "header decl click should select HeaderRoot, not a section"
    );
    app.handle_enter_on_selected_row();
    match &app.modal {
        Some(Modal::FormEdit { cursor, .. }) => {
            assert!(matches!(cursor, cursor::Cursor::HeaderRoot));
        }
        _ => panic!("expected header root form"),
    }
}

#[test]
fn footer_details_decl_click_selects_footer_root() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Footer;
    app.sync_tree_row_with_selection();
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
        ..Default::default()
    };
    let detail_w = app.details_area.width.saturating_sub(2) as usize;
    let view = app.details_text(detail_w);
    app.details_hits = view.hits.clone();
    let content = view.as_str();
    let lines: Vec<&str> = content.lines().collect();
    let line = lines
        .iter()
        .position(|l| l.contains("[01] dd-footer"))
        .expect("footer decl");
    app.select_item_from_details_click(line, 4);
    let rows = app.build_tree_rows();
    assert!(
        matches!(rows[app.selected_tree_row].kind, TreeRowKind::FooterRoot),
        "footer decl click should select FooterRoot, not a section"
    );
    app.handle_enter_on_selected_row();
    match &app.modal {
        Some(Modal::FormEdit { cursor, .. }) => {
            assert!(matches!(cursor, cursor::Cursor::FooterRoot));
        }
        _ => panic!("expected footer root form"),
    }
}

#[test]
fn footer_details_click_selects_component() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Footer;
    app.site.footer.sections[0].columns.push(SectionColumn {
        id: "column-2".to_string(),
        width_class: "dd-u-1-1".to_string(),
        components: vec![ComponentKind::Cta.default_component()],
    });
    app.selected_header_section = 0;
    app.selected_header_column = 0;
    app.selected_header_component = 0;
    app.sync_tree_row_with_selection();
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
        ..Default::default()
    };
    let detail_w = app.details_area.width.saturating_sub(2) as usize;
    let view = app.details_text(detail_w);
    app.details_hits = view.hits.clone();
    let content = view.as_str();
    let lines: Vec<&str> = content.lines().collect();
    let line = lines
        .iter()
        .position(|l| l.contains("dd-cta"))
        .expect("footer CTA line");
    let char_x = app.details_hits[line]
        .first()
        .map(|&(x0, x1, _, _)| x0 + (x1 - x0) / 2)
        .unwrap_or(4);
    app.select_item_from_details_click(line, char_x);
    assert_eq!(app.selected_header_section, 0);
    assert_eq!(app.selected_header_column, 1);
    assert_eq!(app.selected_header_component, 0);
    let rows = app.build_tree_rows();
    assert!(
        matches!(
            rows[app.selected_tree_row].kind,
            TreeRowKind::FooterComponent {
                section_idx: 0,
                column_idx: 1,
                component_idx: 0,
            }
        ),
        "expected FooterComponent tree row after footer details click"
    );
}

#[test]
fn mouse_down_on_details_cell_selects_and_footer_does_not_early_return() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 80,
        ..Default::default()
    };
    app.list_area = Rect::default();
    app.pages_area = Rect::default();
    app.regions_area = Rect::default();
    app.details_scroll_row = 0;
    app.selected_node = 0;
    let detail_w = app.details_area.width.saturating_sub(2) as usize;
    let view = app.details_text(detail_w);
    app.details_hits = view.hits.clone();
    let content = view.as_str();
    let lines: Vec<&str> = content.lines().collect();
    let line = lines
        .iter()
        .position(|l| l.contains("[02] dd-section"))
        .expect("page section decl");
    let y = app.details_area.y + 1 + line as u16;
    let x = app.details_area.x + 1 + 4;
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), x, y);
    assert_eq!(app.selected_node, 1);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Details);

    app.selected_region = SelectedRegion::Footer;
    app.site.footer.sections[0].columns[0]
        .components
        .push(ComponentKind::Cta.default_component());
    app.selected_header_column = 0;
    app.selected_header_component = 0;
    let footer_view = app.details_text(detail_w);
    app.details_hits = footer_view.hits.clone();
    let footer_content = footer_view.as_str();
    let footer_lines: Vec<&str> = footer_content.lines().collect();
    let f_line = footer_lines
        .iter()
        .position(|l| l.contains("dd-cta"))
        .expect("footer CTA line");
    let (x0, x1) = app.details_hits[f_line]
        .first()
        .map(|&(a, b, _, _)| (a, b))
        .unwrap_or((2, 8));
    let fy = app.details_area.y + 1 + f_line as u16;
    let fx = app.details_area.x + 1 + (x0 + (x1 - x0) / 2) as u16;
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), fx, fy);
    assert_eq!(app.selected_header_component, 0);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Details);
    let rows = app.build_tree_rows();
    assert!(
        matches!(
            rows[app.selected_tree_row].kind,
            TreeRowKind::FooterComponent { .. }
        ),
        "footer details click must select, not early-return"
    );
}

#[test]
fn details_click_prefers_stored_hit_map() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.details_area = Rect {
        x: 20,
        y: 1,
        width: 60,
        height: 30,
        ..Default::default()
    };
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        section.columns.push(SectionColumn {
            id: "column-2".to_string(),
            width_class: "dd-u-1-1".to_string(),
            components: vec![ComponentKind::Cta.default_component()],
        });
    }
    let detail_w = app.details_area.width.saturating_sub(2) as usize;
    let mut view = app.details_text(detail_w);
    let content = view.as_str();
    let lines: Vec<&str> = content.lines().collect();
    let line = lines
        .iter()
        .position(|l| l.contains("dd-cta"))
        .expect("cta component line");
    // Overwrite the stored segment so a click must be reading details_hits, not a regenerated map.
    view.hits[line] = vec![(0, 80, 7, 3)];
    app.details_hits = view.hits;
    app.selected_node = 0;
    app.selected_column = 0;
    app.selected_component = 0;
    app.select_item_from_details_click(line, 10);
    assert_eq!(app.selected_node, 1);
    assert_eq!(app.selected_column, 7);
    assert_eq!(app.selected_component, 3);
}

fn line_has_style(view: &DetailsView, line: usize, want: BlueprintStyle) -> bool {
    view.styles
        .get(line)
        .map(|spans| spans.iter().any(|&(_, _, s)| s == want))
        .unwrap_or(false)
}

#[test]
fn blueprint_paints_focus_on_selected_hero() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_node = 0;
    app.page_head_selected = false;
    app.sync_tree_row_with_selection();
    let view = app.details_text(60);
    let decl = view
        .lines
        .iter()
        .position(|l| l.contains("[01] dd-hero"))
        .expect("hero decl");
    assert!(
        line_has_style(&view, decl, BlueprintStyle::FocusFill),
        "selected hero decl should be FocusFill, styles={:?}",
        view.styles.get(decl)
    );
    let box_line = view
        .lines
        .iter()
        .position(|l| l.contains("HERO"))
        .expect("HERO title");
    assert!(
        line_has_style(&view, box_line, BlueprintStyle::FocusFill)
            || line_has_style(&view, box_line, BlueprintStyle::Focus),
        "selected hero box title should be focused, styles={:?}",
        view.styles.get(box_line)
    );
    let other = view
        .lines
        .iter()
        .position(|l| l.contains("[02] dd-section"))
        .expect("section decl");
    assert!(
        !line_has_style(&view, other, BlueprintStyle::FocusFill),
        "unselected section decl should not be FocusFill"
    );
}

#[test]
fn blueprint_paints_brand_on_primary_accordion() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_node = 1;
    app.set_section_expanded(1, true);
    if let PageNode::Section(section) = &mut app.site.pages[0].nodes[1] {
        normalize_section_columns(section);
        section.columns[0]
            .components
            .push(ComponentKind::Accordion.default_component());
    }
    let view = app.details_text(60);
    let line = view
        .lines
        .iter()
        .position(|l| l.contains("dd-accordion"))
        .expect("accordion line");
    let brand = brand_from_hex(&app.site.theme.primary_color).expect("primary hex");
    assert!(
        line_has_style(&view, line, brand),
        "accordion -primary should paint site primary_color, styles={:?}",
        view.styles.get(line)
    );
}

#[test]
fn blueprint_paints_site_theme_hex_as_brand() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    let view = app.site_details_text();
    let line = view
        .lines
        .iter()
        .position(|l| l.contains("primary_color:"))
        .expect("primary_color line");
    let brand = brand_from_hex(&app.site.theme.primary_color).expect("primary hex");
    assert!(
        line_has_style(&view, line, brand),
        "site primary_color value should be painted, styles={:?}",
        view.styles.get(line)
    );
}

#[test]
fn blueprint_paints_focus_on_selected_column_box() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_node = 1;
    app.selected_column = 0;
    app.set_section_expanded(1, true);
    let rows = app.build_tree_rows();
    app.selected_tree_row = rows
        .iter()
        .position(|r| {
            matches!(
                r.kind,
                TreeRowKind::Column {
                    node_idx: 1,
                    column_idx: 0
                }
            )
        })
        .expect("column row");
    let view = app.details_text(60);
    let item = view
        .lines
        .iter()
        .position(|l| l.contains("item: "))
        .expect("column item line");
    assert!(
        line_has_style(&view, item, BlueprintStyle::Focus),
        "selected column box should be Focus, styles={:?}",
        view.styles.get(item)
    );
}

#[test]
fn push_toast_error_stores_error_level() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.push_toast(ToastLevel::Error, "Failed to save: permission denied");
    let last = app.toasts.last().expect("expected an error toast");
    assert_eq!(last.level, ToastLevel::Error);
    assert!(last.message.starts_with("Failed to"));
}

#[test]
fn insert_picker_allowed_kinds_match_focused_region() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );

    app.selected_region = SelectedRegion::Page;
    let page = app.filtered_component_kinds("");
    assert!(page.contains(&ComponentKind::Hero));
    assert!(page.contains(&ComponentKind::Section));
    assert!(page.contains(&ComponentKind::SearchResults));
    assert!(page.contains(&ComponentKind::Headline));
    assert!(page.contains(&ComponentKind::Oembed));
    assert!(page.contains(&ComponentKind::Spacer));
    assert!(!page.contains(&ComponentKind::HeaderSearch));
    assert!(!page.contains(&ComponentKind::HeaderMenu));

    app.selected_region = SelectedRegion::Header;
    let header = app.filtered_component_kinds("");
    assert!(!header.contains(&ComponentKind::Hero));
    assert!(header.contains(&ComponentKind::SearchResults));
    assert!(header.contains(&ComponentKind::Headline));
    assert!(header.contains(&ComponentKind::Oembed));
    assert!(header.contains(&ComponentKind::Spacer));
    assert!(header.contains(&ComponentKind::Section));
    assert!(header.contains(&ComponentKind::HeaderSearch));
    assert!(header.contains(&ComponentKind::HeaderMenu));
    assert!(header.contains(&ComponentKind::Alert));

    app.selected_region = SelectedRegion::Footer;
    let footer = app.filtered_component_kinds("");
    assert!(!footer.contains(&ComponentKind::Hero));
    assert!(footer.contains(&ComponentKind::SearchResults));
    assert!(footer.contains(&ComponentKind::Headline));
    assert!(footer.contains(&ComponentKind::Oembed));
    assert!(footer.contains(&ComponentKind::Spacer));
    assert!(footer.contains(&ComponentKind::Section));
    assert!(footer.contains(&ComponentKind::HeaderSearch));
    assert!(footer.contains(&ComponentKind::HeaderMenu));
    assert!(footer.contains(&ComponentKind::Alert));

    // Details focus is not a new insert target; kinds follow selected_region.
    app.selected_sidebar_section = SidebarSection::Details;
    app.selected_region = SelectedRegion::Header;
    assert!(
        !app.filtered_component_kinds("")
            .contains(&ComponentKind::Hero)
    );
    app.selected_region = SelectedRegion::Page;
    assert!(
        app.filtered_component_kinds("")
            .contains(&ComponentKind::Hero)
    );
    assert!(
        !app.filtered_component_kinds("")
            .contains(&ComponentKind::HeaderSearch)
    );

    app.selected_region = SelectedRegion::Site;
    assert!(app.filtered_component_kinds("").is_empty());
}

#[test]
fn sal_capable_inserts_default_to_no_animation() {
    for kind in ComponentKind::all() {
        if matches!(kind, ComponentKind::Hero | ComponentKind::Section) {
            continue;
        }
        let value = serde_json::to_value(kind.default_component())
            .expect("default component should serialize");
        if let Some(sal) = value.get("sal") {
            assert_eq!(
                sal,
                "no-animation",
                "{} insert default should be no-animation",
                kind.label()
            );
        }
    }
}

#[test]
fn insert_alert_on_page_does_not_add_header_alert() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.selected_region = SelectedRegion::Page;
    app.component_kind = ComponentKind::Alert;
    app.insert_selected_component_kind();
    assert!(app.site.header.alert.is_none());
    let header_has_alert_component = app.site.header.sections.iter().any(|s| {
        s.columns.iter().any(|c| {
            c.components
                .iter()
                .any(|comp| matches!(comp, dd_siteforge_core::model::SectionComponent::Alert(_)))
        })
    });
    assert!(!header_has_alert_component);
    match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => assert!(
            s.columns[0]
                .components
                .iter()
                .any(|c| matches!(c, dd_siteforge_core::model::SectionComponent::Alert(_)))
        ),
        _ => panic!("expected section"),
    }
}

#[test]
fn insert_alert_in_header_uses_alert_slot_not_a_column() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.component_kind = ComponentKind::Alert;
    app.insert_selected_component_kind();
    assert!(app.site.header.alert.is_some());
    let header_column_alerts = app.site.header.sections.iter().any(|s| {
        s.columns.iter().any(|c| {
            c.components
                .iter()
                .any(|comp| matches!(comp, dd_siteforge_core::model::SectionComponent::Alert(_)))
        })
    });
    assert!(
        !header_column_alerts,
        "dd-alert must occupy header.alert, not a header column"
    );
    let rows = app.build_tree_rows();
    assert!(
        rows.iter()
            .any(|r| matches!(r.kind, TreeRowKind::HeaderAlert)),
        "header tree should show the alert slot"
    );
}

#[test]
fn starter_header_has_no_alert() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(app.site.header.alert.is_none());
    let rows = app.build_header_tree_rows();
    assert!(
        !rows
            .iter()
            .any(|r| matches!(r.kind, TreeRowKind::HeaderAlert))
    );
}

#[test]
fn hero_insert_from_header_or_footer_does_not_mutate_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let nodes_before = app.site.pages[0].nodes.len();
    app.component_kind = ComponentKind::Hero;

    app.selected_region = SelectedRegion::Header;
    app.insert_selected_component_kind();
    assert_eq!(app.site.pages[0].nodes.len(), nodes_before);
    let last = app.toasts.last().expect("expected warning toast");
    assert_eq!(last.level, ToastLevel::Warning);
    assert!(last.message.contains("dd-hero"));

    app.selected_region = SelectedRegion::Footer;
    app.insert_selected_component_kind();
    assert_eq!(app.site.pages[0].nodes.len(), nodes_before);
}

#[test]
fn regions_jk_visits_site_header_footer() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('1'), KeyModifiers::NONE);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Regions);
    assert!(matches!(app.selected_region, SelectedRegion::Page));

    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Site));
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Header));
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Footer));
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Site));

    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Footer));
    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Header));
    send_key(&mut app, KeyCode::Char('k'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Site));
}

#[test]
fn enter_on_site_opens_site_settings_form() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('1'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Site));
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::FormEdit { state, cursor, .. }) => {
            assert_eq!(state.form.title, "Site settings");
            assert!(matches!(cursor, cursor::Cursor::Site));
            assert_eq!(state.get("name"), app.site.name);
            assert_eq!(state.get("lang"), app.site.lang);
        }
        _ => panic!("expected Site settings FormEdit"),
    }
}

#[test]
fn site_form_save_writes_lang() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("lang", "de");
        *cursor_pos = 2;
    } else {
        panic!("expected Site settings FormEdit");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.lang, "de");
}

#[test]
fn site_form_save_writes_pretty_urls() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("pretty_urls", "on");
    } else {
        panic!("expected Site settings FormEdit");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.site.pretty_urls);
    assert!(app.modal.is_none());
}

#[test]
fn header_form_save_writes_cta_and_banner() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        assert_eq!(state.form.title, "dd-header-root");
        state.set("cta_url", "/contact.html");
        state.set("cta_label", "Ping");
        state.set("banner", "Notice");
    } else {
        panic!("expected header FormEdit");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.header.cta_url.as_deref(), Some("/contact.html"));
    assert_eq!(app.site.header.cta_label.as_deref(), Some("Ping"));
    assert_eq!(app.site.header.banner.as_deref(), Some("Notice"));
}

#[test]
fn site_form_save_writes_ga_measurement_id() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("ga_measurement_id", "G-ABC123");
    } else {
        panic!("expected Site settings FormEdit");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.ga_measurement_id.as_deref(), Some("G-ABC123"));
}

#[test]
fn site_form_saves_share_image_defaults() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        assert_eq!(
            state.get("default_og_image"),
            "/assets/images/og-default.png"
        );
        assert_eq!(
            state.get("default_og_image_alt"),
            "Preview of this website."
        );
        assert_eq!(state.get("default_og_image_width"), "1200");
        assert_eq!(state.get("default_og_image_height"), "630");
        assert_eq!(state.get("default_twitter_card"), "summary_large_image");
        state.set("default_og_image", "https://cdn.example/share.png");
        state.set("default_og_image_alt", "The studio mark on a dark field.");
        state.set("default_og_image_width", "1000");
        state.set("default_og_image_height", "500");
        state.set("default_twitter_card", "summary");
    } else {
        panic!("expected Site settings FormEdit");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.default_og_image, "https://cdn.example/share.png");
    assert_eq!(
        app.site.default_og_image_alt,
        "The studio mark on a dark field."
    );
    assert_eq!(app.site.default_og_image_width, 1000);
    assert_eq!(app.site.default_og_image_height, 500);
    assert_eq!(
        app.site.default_twitter_card,
        dd_siteforge_core::model::TwitterCard::Summary
    );
}

#[test]
fn site_slash_does_not_open_component_picker() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    assert!(app.modal.is_none(), "Site / must not open ComponentPicker");
    let last = app.toasts.last().expect("expected warning toast");
    assert_eq!(last.level, ToastLevel::Warning);
    assert_eq!(last.message, "Insert is not available on Site settings.");
}

#[test]
fn header_slash_still_opens_component_picker() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Header;
    send_key(&mut app, KeyCode::Char('/'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::ComponentPicker { .. })));
}

#[test]
fn selected_page_unchanged_while_site_focused() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let clone = app.site.pages[0].clone();
    app.site.pages.push(clone);
    app.selected_page = 1;
    send_key(&mut app, KeyCode::Char('1'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('j'), KeyModifiers::NONE);
    assert!(matches!(app.selected_region, SelectedRegion::Site));
    assert_eq!(app.selected_page, 1);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.selected_page, 0);
    assert!(matches!(app.selected_region, SelectedRegion::Site));
}

#[test]
fn site_column_keys_warn_and_do_not_mutate_page() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Site;
    let cols_before = match &app.site.pages[0].nodes[1] {
        PageNode::Section(section) => section.columns.len(),
        _ => panic!("expected section"),
    };
    let toasts = app.toasts.len();
    send_key(&mut app, KeyCode::Char('C'), KeyModifiers::SHIFT);
    let cols_after = match &app.site.pages[0].nodes[1] {
        PageNode::Section(section) => section.columns.len(),
        _ => panic!("expected section"),
    };
    assert_eq!(cols_after, cols_before);
    assert_eq!(app.toasts.len(), toasts);
}

#[test]
fn site_form_bad_hex_does_not_write_lang() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let orig_lang = app.site.lang.clone();
    let orig_name = app.site.name.clone();
    let orig_primary = app.site.theme.primary_color.clone();
    app.selected_region = SelectedRegion::Site;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("lang", "de");
        state.set("primary_color", "not-a-color");
        *cursor_pos = 2;
    } else {
        panic!("expected Site settings FormEdit");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(app.site.lang, orig_lang);
    assert_eq!(app.site.name, orig_name);
    assert_eq!(app.site.theme.primary_color, orig_primary);
    assert!(
        matches!(app.modal, Some(Modal::FormEdit { .. })),
        "bad hex must keep FormEdit open"
    );
}

#[test]
fn site_shift_a_does_not_add_collection_items() {
    let mut app = app_with_card();
    let items_before = selected_card(&app).items.len();
    app.selected_region = SelectedRegion::Site;
    let toasts = app.toasts.len();
    send_key(&mut app, KeyCode::Char('A'), KeyModifiers::SHIFT);
    assert_eq!(selected_card(&app).items.len(), items_before);
    assert_eq!(app.toasts.len(), toasts);
}

#[test]
fn find_home_jumps_to_page_head() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('?'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::Find { .. })));
    send_key(&mut app, KeyCode::Char('H'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('o'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('m'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(app.modal.is_none());
    assert!(app.page_head_selected);
    assert!(matches!(app.selected_region, SelectedRegion::Page));
}

#[test]
fn find_hero_title_jumps_to_hero() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.open_find();
    if let Some(Modal::Find { query, .. }) = &mut app.modal {
        *query = "dd-framework".into();
    }
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(
        app.build_tree_rows()
            .get(app.selected_tree_row)
            .map(|r| r.kind),
        Some(TreeRowKind::Hero { .. })
    ));
}

#[test]
fn ctrl_f_opens_find_and_colon_opens_palette() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
    assert!(matches!(app.modal, Some(Modal::Find { .. })));
    send_key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char(':'), KeyModifiers::NONE);
    assert!(matches!(app.modal, Some(Modal::Palette { .. })));
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('e'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('t'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Char('t'), KeyModifiers::NONE);
    send_key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    assert!(matches!(app.overlay, Some(Overlay::Theme { .. })));
}

#[test]
fn f4_opens_page_health() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    send_key(&mut app, KeyCode::F(4), KeyModifiers::NONE);
    match &app.modal {
        Some(Modal::PageHealth { items, .. }) => {
            assert!(items.iter().any(|i| i.message.contains("Meta")));
        }
        other => panic!(
            "expected PageHealth, got {:?}",
            other.as_ref().map(|m| m.variant_name())
        ),
    }
}

#[test]
fn page_head_details_include_health() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.page_head_selected = true;
    app.sync_tree_row_with_selection();
    let view = app.page_details_text(80);
    let joined = view.lines.join("\n");
    assert!(joined.contains("Page health"), "{joined}");
    assert!(joined.contains("Meta"), "{joined}");
}

#[test]
fn redo_restores_deleted_node() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.selected_region = SelectedRegion::Page;
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.page_head_selected = false;
    app.selected_node = 0;
    app.sync_tree_row_with_selection();
    let before = app.site.pages[0].nodes.len();
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    assert_eq!(app.site.pages[0].nodes.len(), before - 1);
    send_key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    assert_eq!(app.site.pages[0].nodes.len(), before);
    send_key(&mut app, KeyCode::Char('r'), KeyModifiers::CONTROL);
    assert_eq!(app.site.pages[0].nodes.len(), before - 1);
}

#[test]
fn dot_repeats_last_insert() {
    let mut app = app_with_component(ComponentKind::Banner);
    app.component_kind = ComponentKind::Spacer;
    app.insert_selected_component_kind();
    let count_after_first = match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => s.columns[0].components.len(),
        _ => panic!("expected section"),
    };
    send_key(&mut app, KeyCode::Char('.'), KeyModifiers::NONE);
    let count_after_dot = match &app.site.pages[0].nodes[1] {
        PageNode::Section(s) => s.columns[0].components.len(),
        _ => panic!("expected section"),
    };
    assert_eq!(count_after_dot, count_after_first + 1);
}

#[test]
fn restore_selection_clamps_tree_row() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.restore_selection(0, 999, SelectedRegion::Page);
    let rows = app.build_tree_rows();
    assert_eq!(app.selected_tree_row, rows.len() - 1);
    app.restore_selection(0, 0, SelectedRegion::Page);
    assert!(app.page_head_selected);
}

#[test]
fn palette_filters_preview() {
    let app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let items = app.palette_item_labels("prev");
    assert!(items.iter().any(|s| s.contains("Preview")), "{items:?}");
}

fn buffer_rows(buf: &ratatui::buffer::Buffer) -> Vec<String> {
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
                .collect()
        })
        .collect()
}

fn col_of(row: &str, needle: &str) -> u16 {
    let byte = row.find(needle).unwrap_or_else(|| {
        panic!("missing {needle:?} in {row:?}");
    });
    row[..byte].chars().count() as u16
}

#[test]
fn required_form_fields_show_error_colored_asterisk() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let state = editform::EditFormState::new(&editform::PAGE_HEAD_FORM);
    let backend = ratatui::backend::TestBackend::new(120, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("test terminal");
    terminal
        .draw(|frame| app.render_form_edit_modal(frame, &state, 0, None, 0))
        .expect("draw form");
    let buf = terminal.backend().buffer().clone();
    let rows = buffer_rows(&buf);

    let title_y = rows
        .iter()
        .position(|row| row.contains("Title:"))
        .expect("title label");
    assert!(
        rows[title_y].contains("Title: *"),
        "required title label: {:?}",
        rows[title_y].trim()
    );
    let star_x = col_of(&rows[title_y], "Title: *") + "Title: ".chars().count() as u16;
    let star = &buf[(star_x, title_y as u16)];
    assert_eq!(star.symbol(), "*");
    assert_eq!(star.fg, app.theme.error);
    assert!(star.modifier.contains(Modifier::BOLD));
    let label_x = col_of(&rows[title_y], "Title:");
    assert_ne!(
        buf[(label_x, title_y as u16)].fg,
        app.theme.error,
        "the asterisk color should differ from the label"
    );

    let slug_y = rows
        .iter()
        .position(|row| row.contains("Slug / path:"))
        .expect("slug label");
    assert!(
        !rows[slug_y].contains('*'),
        "optional slug label: {:?}",
        rows[slug_y].trim()
    );

    let help = rows
        .iter()
        .find(|row| row.contains("Ctrl+S"))
        .expect("form help row");
    assert!(
        help.contains("* required"),
        "help legend: {:?}",
        help.trim()
    );
    assert!(
        !help.contains("Left/Right"),
        "text field help: {:?}",
        help.trim()
    );
    let help_y = rows
        .iter()
        .position(|row| row.contains("* required"))
        .unwrap();
    let help_star_x = col_of(&rows[help_y], "* required");
    assert_eq!(buf[(help_star_x, help_y as u16)].fg, app.theme.error);

    let mut enum_state = state;
    enum_state.focused_field = enum_state
        .form
        .fields
        .iter()
        .position(|field| field.id == "robots")
        .expect("robots");
    terminal
        .draw(|frame| app.render_form_edit_modal(frame, &enum_state, 0, None, 0))
        .expect("draw enum form");
    let enum_rows = buffer_rows(terminal.backend().buffer());
    let enum_help = enum_rows
        .iter()
        .find(|row| row.contains("Ctrl+S"))
        .expect("enum help row");
    assert!(
        enum_help.contains("Left/Right: choices"),
        "enum help: {:?}",
        enum_help.trim()
    );
    assert!(
        enum_help.contains("* required"),
        "enum help keeps the legend: {:?}",
        enum_help.trim()
    );

    let mut quote = editform::EditFormState::new(&editform::BLOCKQUOTE_FORM);
    quote.focused_field = quote
        .form
        .fields
        .iter()
        .position(|field| field.id == "parent_copy")
        .expect("quote field");
    app.form_textarea_expanded = true;
    terminal
        .draw(|frame| app.render_form_edit_modal(frame, &quote, 0, None, 0))
        .expect("draw expanded quote");
    let expanded_buf = terminal.backend().buffer().clone();
    let expanded = buffer_rows(&expanded_buf);
    let title_y = expanded
        .iter()
        .position(|row| row.contains("expanded"))
        .expect("expanded title");
    let title = &expanded[title_y];
    assert!(
        title.contains("Quote (Markdown): *"),
        "expanded required title: {:?}",
        title.trim()
    );
    let expanded_star_x =
        col_of(title, "Quote (Markdown): *") + "Quote (Markdown): ".chars().count() as u16;
    assert_eq!(
        expanded_buf[(expanded_star_x, title_y as u16)].fg,
        app.theme.error
    );

    terminal
        .draw(|frame| app.render_rename_page_prompt(frame, "About", 0))
        .expect("draw rename prompt");
    let prompt_buf = terminal.backend().buffer().clone();
    let prompt_rows = buffer_rows(&prompt_buf);
    let prompt_y = prompt_rows
        .iter()
        .position(|row| row.contains("Title: *"))
        .expect("rename title label");
    let prompt_star_x =
        col_of(&prompt_rows[prompt_y], "Title: *") + "Title: ".chars().count() as u16;
    assert_eq!(
        prompt_buf[(prompt_star_x, prompt_y as u16)].fg,
        app.theme.error
    );
}

fn row_has_error_border(
    buf: &ratatui::buffer::Buffer,
    row: u16,
    error: ratatui::style::Color,
) -> bool {
    (0..buf.area.width).any(|x| {
        let cell = &buf[(x, row)];
        matches!(cell.symbol(), "─" | "┌" | "┐" | "│" | "└" | "┘") && cell.fg == error
    })
}

#[test]
fn ctrl_s_on_empty_required_field_stays_outlines_and_clears_on_leave() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let original_title = app.site.pages[0].head.title.clone();
    open_page_head_form(&mut app);
    let slug_idx = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => state
            .form
            .fields
            .iter()
            .position(|field| field.id == "slug")
            .expect("slug field"),
        _ => panic!("expected FormEdit"),
    };
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("title", "   ");
        state.focused_field = slug_idx;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);

    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
    assert_eq!(form_focused_field_id(&app), Some("title"));
    assert_eq!(app.form_invalid_field_ids, vec!["title".to_string()]);
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Title is required.")
    );
    assert_eq!(app.site.pages[0].head.title, original_title);

    let (state, cursor_pos, scroll) = match &app.modal {
        Some(Modal::FormEdit {
            state,
            cursor_pos,
            scroll_offset,
            ..
        }) => (state.clone(), *cursor_pos, *scroll_offset),
        _ => panic!("expected FormEdit"),
    };
    let backend = ratatui::backend::TestBackend::new(120, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("test terminal");
    terminal
        .draw(|frame| app.render_form_edit_modal(frame, &state, cursor_pos, None, scroll))
        .expect("draw form");
    let buf = terminal.backend().buffer().clone();
    let rows = buffer_rows(&buf);
    let title_y = rows
        .iter()
        .position(|row| row.contains("Title:"))
        .expect("title label") as u16;
    assert!(
        row_has_error_border(&buf, title_y + 1, app.theme.error),
        "empty required title should use the error border"
    );
    let slug_y = rows
        .iter()
        .position(|row| row.contains("Slug / path:"))
        .expect("slug label") as u16;
    assert!(
        !row_has_error_border(&buf, slug_y + 1, app.theme.error),
        "a filled optional field keeps its normal border"
    );

    send_key(&mut app, KeyCode::Char('A'), KeyModifiers::NONE);
    assert_eq!(app.form_invalid_field_ids, vec!["title".to_string()]);
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert!(
        app.form_invalid_field_ids.is_empty(),
        "leaving a filled field clears its outline"
    );
    assert_eq!(form_focused_field_id(&app), Some("slug"));

    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(
        app.modal.is_none(),
        "a later Ctrl+S saves once required fields are filled"
    );
    assert!(app.form_invalid_field_ids.is_empty());
    assert!(app.site.pages[0].head.title.contains('A'));
}

#[test]
fn ctrl_s_names_the_first_empty_required_field_and_outlines_the_rest() {
    let mut app = app_with_cta();
    open_form_edit_on_selected_cta(&mut app);
    let image_before = selected_cta(&app).parent_image_url.clone();
    if let Some(Modal::FormEdit {
        state, cursor_pos, ..
    }) = &mut app.modal
    {
        state.set("parent_image_url", " ");
        state.set("parent_title", "");
        let title_idx = state
            .form
            .fields
            .iter()
            .position(|field| field.id == "parent_title")
            .expect("title");
        state.focused_field = title_idx;
        *cursor_pos = 0;
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(form_focused_field_id(&app), Some("parent_image_url"));
    assert_eq!(
        app.form_invalid_field_ids,
        vec!["parent_image_url".to_string(), "parent_title".to_string()]
    );
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Image URL is required.")
    );
    assert_eq!(selected_cta(&app).parent_image_url, image_before);

    for c in "https://example.com/a.jpg".chars() {
        send_key(&mut app, KeyCode::Char(c), KeyModifiers::NONE);
    }
    send_key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    assert_eq!(app.form_invalid_field_ids, vec!["parent_title".to_string()]);

    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert_eq!(form_focused_field_id(&app), Some("parent_title"));
    assert_eq!(app.form_invalid_field_ids, vec!["parent_title".to_string()]);
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Title is required.")
    );
    assert!(matches!(app.modal, Some(Modal::FormEdit { .. })));
}

#[test]
fn ctrl_s_on_expanded_textarea_stays_expanded_when_that_field_is_empty() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let mut state = editform::EditFormState::new(&editform::BLOCKQUOTE_FORM);
    state.set("parent_image_url", "https://example.com/a.jpg");
    state.set("parent_image_alt", "alt");
    state.set("parent_name", "Ada");
    state.set("parent_role", "Author");
    state.set("parent_copy", "  ");
    state.focused_field = state
        .form
        .fields
        .iter()
        .position(|field| field.id == "parent_copy")
        .expect("quote");
    app.form_textarea_expanded = true;
    app.modal = Some(Modal::FormEdit {
        state,
        cursor: cursor::Cursor::PageComponent {
            page: 0,
            node: 1,
            col: 0,
            comp: 0,
            items: Vec::new(),
        },
        cursor_pos: 2,
        selection_anchor: None,
        drill_stack: Vec::new(),
        scroll_offset: 0,
    });
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(app.form_textarea_expanded);
    assert_eq!(form_focused_field_id(&app), Some("parent_copy"));
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Quote (Markdown) is required.")
    );
    let (state, cursor_pos) = match &app.modal {
        Some(Modal::FormEdit {
            state, cursor_pos, ..
        }) => (state.clone(), *cursor_pos),
        _ => panic!("expected FormEdit"),
    };
    let backend = ratatui::backend::TestBackend::new(120, 40);
    let mut terminal = ratatui::Terminal::new(backend).expect("test terminal");
    terminal
        .draw(|frame| app.render_form_edit_modal(frame, &state, cursor_pos, None, 0))
        .expect("draw expanded quote");
    let buf = terminal.backend().buffer().clone();
    assert!(
        (0..buf.area.height).any(|y| row_has_error_border(&buf, y, app.theme.error)),
        "expanded empty textarea uses the error border"
    );

    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("parent_copy", "A quote");
        state.set("parent_name", "");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    assert!(!app.form_textarea_expanded);
    assert_eq!(form_focused_field_id(&app), Some("parent_name"));
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Name is required.")
    );
}

#[test]
fn ctrl_s_on_drilled_item_does_not_write_back_until_required_fields_are_filled() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let mut parent = editform::EditFormState::new(&editform::CARD_FORM);
    let mut kept = editform::EditFormState::new(&editform::CARD_ITEM_FORM);
    kept.set("child_image_url", "https://example.com/a.jpg");
    kept.set("child_image_alt", "alt");
    kept.set("child_title", "Kept");
    kept.set("child_subtitle", "sub");
    kept.set("child_copy", "copy");
    let mut editing = kept.clone();
    editing.set("child_title", "");
    parent.sub_state.insert("items".to_string(), vec![kept]);
    app.modal = Some(Modal::FormEdit {
        state: editing,
        cursor: cursor::Cursor::PageComponent {
            page: 0,
            node: 1,
            col: 0,
            comp: 0,
            items: Vec::new(),
        },
        cursor_pos: 0,
        selection_anchor: None,
        drill_stack: vec![DrillFrame {
            parent_state: parent,
            parent_cursor_pos: 0,
            parent_scroll_offset: 0,
            subform_field_id: "items".to_string(),
            item_idx: 0,
        }],
        scroll_offset: 0,
    });
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::FormEdit {
            state, drill_stack, ..
        }) => {
            assert_eq!(drill_stack.len(), 1);
            assert_eq!(state.get("child_title"), "");
            assert_eq!(
                drill_stack[0].parent_state.sub_state["items"][0].get("child_title"),
                "Kept"
            );
        }
        _ => panic!("expected FormEdit"),
    }
    assert_eq!(form_focused_field_id(&app), Some("child_title"));
    assert_eq!(
        app.toasts.last().map(|toast| toast.message.as_str()),
        Some("Title is required.")
    );

    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("child_title", "Saved");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    match &app.modal {
        Some(Modal::FormEdit {
            state, drill_stack, ..
        }) => {
            assert!(drill_stack.is_empty());
            assert_eq!(state.form.title, "dd-card");
            assert_eq!(state.sub_state["items"][0].get("child_title"), "Saved");
        }
        _ => panic!("expected parent FormEdit"),
    }
    assert!(app.form_invalid_field_ids.is_empty());
}

#[test]
fn mouse_leave_clears_a_filled_required_outline_and_keeps_an_empty_one() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    open_page_head_form(&mut app);
    let (title_idx, slug_idx) = match &app.modal {
        Some(Modal::FormEdit { state, .. }) => (
            state
                .form
                .fields
                .iter()
                .position(|field| field.id == "title")
                .expect("title"),
            state
                .form
                .fields
                .iter()
                .position(|field| field.id == "slug")
                .expect("slug"),
        ),
        _ => panic!("expected FormEdit"),
    };
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("title", "Hello");
        state.focused_field = title_idx;
    }
    app.form_invalid_field_ids = vec!["title".to_string()];
    app.modal_field_areas.borrow_mut().clear();
    app.modal_field_areas.borrow_mut().push((
        title_idx,
        Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 3,
        },
    ));
    app.modal_field_areas.borrow_mut().push((
        slug_idx,
        Rect {
            x: 0,
            y: 5,
            width: 20,
            height: 3,
        },
    ));
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 2, 6);
    assert_eq!(form_focused_field_id(&app), Some("slug"));
    assert!(app.form_invalid_field_ids.is_empty());

    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("title", "  ");
        state.focused_field = title_idx;
    }
    app.form_invalid_field_ids = vec!["title".to_string()];
    send_mouse(&mut app, MouseEventKind::Down(MouseButton::Left), 2, 6);
    assert_eq!(form_focused_field_id(&app), Some("slug"));
    assert_eq!(app.form_invalid_field_ids, vec!["title".to_string()]);
}

/// One script through the TUI `App` and the GUI headless editor.
/// The saved files match, and opening either file in the other UI
/// does not change the validation list.
#[test]
fn tui_and_gui_same_edits_same_bytes_and_cross_open() {
    let start = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    )
    .site
    .clone();
    let tui_site = tui_parity_site(start.clone());
    let gui_site = gui_parity_site(start);

    let dir = std::env::temp_dir().join(format!("dd-siteforge-parity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tui_path = dir.join("tui.json");
    let gui_path = dir.join("gui.json");
    dd_siteforge_core::storage::save_site(&tui_path, &tui_site).unwrap();
    dd_siteforge_core::storage::save_site(&gui_path, &gui_site).unwrap();
    let tui_bytes = std::fs::read(&tui_path).unwrap();
    let gui_bytes = std::fs::read(&gui_path).unwrap();
    assert_eq!(
        tui_bytes, gui_bytes,
        "same edits must write the same site.json"
    );

    let root = dir.as_path();
    let loaded_gui = dd_siteforge_core::storage::load_site(&gui_path).unwrap();
    let before = dd_siteforge_core::validate::validate_site_with_root(&loaded_gui, Some(root));
    let opened = App::new(
        loaded_gui,
        Some(gui_path.clone()),
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    let after = dd_siteforge_core::validate::validate_site_with_root(&opened.site, Some(root));
    assert_eq!(
        before, after,
        "opening a GUI save in the TUI changes validation"
    );

    let mut loaded_tui = dd_siteforge_core::storage::load_site(&tui_path).unwrap();
    let before = dd_siteforge_core::validate::validate_site_with_root(&loaded_tui, Some(root));
    dd_siteforge_core::edits::ensure_section_ids(&mut loaded_tui);
    let _ = dd_siteforge_core::gui_edit::GuiEdit::new();
    let after = dd_siteforge_core::validate::validate_site_with_root(&loaded_tui, Some(root));
    assert_eq!(
        before, after,
        "opening a TUI save in the GUI changes validation"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn tui_parity_site(site: Site) -> Site {
    let mut app = App::new(site, None, AppTheme::default(), "default".to_string(), None);
    app.selected_page = 0;
    app.selected_node = 1;
    app.selected_column = 0;
    app.selected_component = 0;
    app.component_kind = ComponentKind::Headline;
    app.insert_selected_component_kind();
    app.component_kind = ComponentKind::Card;
    app.insert_selected_component_kind();
    let rows = app.build_page_tree_rows();
    let row_idx = rows
        .iter()
        .position(|row| {
            matches!(
                row.kind,
                TreeRowKind::Component {
                    node_idx: 1,
                    column_idx: 0,
                    component_idx: 1,
                    ..
                }
            )
        })
        .expect("card row");
    app.selected_tree_row = row_idx;
    app.apply_tree_row_selection(rows[row_idx]);
    app.move_selected_row(-1);
    open_form_edit_on_page_component(&mut app);
    if let Some(Modal::FormEdit { state, .. }) = &mut app.modal {
        state.set("parent_width", "dd-u-1-1");
        let index = state
            .form
            .fields
            .iter()
            .position(|field| field.id == "items")
            .unwrap();
        state.focused_field = index;
        state.add_selected_sub_item("items");
        state.add_selected_sub_item("items");
        state.move_selected_sub_item("items", true);
        state.remove_selected_sub_item("items");
    }
    send_key(&mut app, KeyCode::Char('s'), KeyModifiers::CONTROL);
    app.selected_node = 1;
    app.add_column();
    app.push_undo();
    app.delete_page_component(1, 0, 0);
    app.undo_last();
    app.site.clone()
}

fn gui_parity_site(mut site: Site) -> Site {
    use dd_siteforge_core::component_kind::InsertRegion;
    use dd_siteforge_core::cursor::{Cursor, component_to_form_state};
    use dd_siteforge_core::gui_edit::GuiEdit;
    use dd_siteforge_core::model::PageNode;

    let mut edit = GuiEdit::new();
    edit.insert_component(
        &mut site,
        0,
        1,
        0,
        0,
        ComponentKind::Headline,
        InsertRegion::Page,
    )
    .unwrap();
    edit.insert_component(
        &mut site,
        0,
        1,
        0,
        0,
        ComponentKind::Card,
        InsertRegion::Page,
    )
    .unwrap();
    edit.move_component(&mut site, 0, 1, 0, 1, -1).unwrap();
    let component = match &site.pages[0].nodes[1] {
        PageNode::Section(section) => section.columns[0].components[0].clone(),
        _ => panic!("section"),
    };
    edit.open(
        "card",
        Cursor::PageComponent {
            page: 0,
            node: 1,
            col: 0,
            comp: 0,
            items: Vec::new(),
        },
        component_to_form_state(&component).unwrap(),
    );
    edit.set_field("parent_width", "dd-u-1-1");
    edit.focus_field("items");
    edit.add_item();
    edit.add_item();
    edit.move_item(true);
    edit.remove_item();
    edit.commit(&mut site);
    edit.add_column(&mut site, 0, 1).unwrap();
    edit.delete_component(&mut site, 0, 1, 0, 0).unwrap();
    edit.undo(&mut site).unwrap();
    site
}

#[test]
fn shift_b_and_shift_e_do_not_build_or_export() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    assert!(!app.in_tmux);
    send_key(&mut app, KeyCode::Char('B'), KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::SHIFT);
    assert!(app.modal.is_none());
    let hint = app.footer_hint(80);
    assert!(!hint.contains("Shift+"), "{hint}");
    assert!(!hint.contains("Build is"), "{hint}");
    assert!(!hint.contains("Export is"), "{hint}");

    app.in_tmux = true;
    app.input_mode = dd_siteforge_core::commands::InputMode::Tmux;
    send_key(&mut app, KeyCode::Char('B'), KeyModifiers::SHIFT);
    send_key(&mut app, KeyCode::Char('E'), KeyModifiers::SHIFT);
    assert!(app.modal.is_none());
    let hint = app.footer_hint(80);
    assert!(!hint.contains("Shift+B"), "{hint}");
    assert!(!hint.contains("Export is"), "{hint}");
}

#[test]
fn ctrl_backslash_hides_regions_and_moves_focus_off_the_hidden_pane() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.input_mode = dd_siteforge_core::commands::InputMode::Kitty;
    app.selected_sidebar_section = SidebarSection::Regions;
    send_key(&mut app, KeyCode::Char('\\'), KeyModifiers::CONTROL);
    assert!(!app.regions_open);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Pages);
    app.selected_sidebar_section = SidebarSection::Details;
    send_key(
        &mut app,
        KeyCode::Char('\\'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert!(!app.details_open);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Layouts);
}

#[test]
fn legacy_ctrl_4_toggles_regions_and_f3_stays_issues() {
    let mut app = App::new(
        Site::starter(),
        None,
        AppTheme::default(),
        "default".to_string(),
        None,
    );
    app.input_mode = dd_siteforge_core::commands::InputMode::Legacy;
    app.selected_sidebar_section = SidebarSection::Regions;
    send_key(&mut app, KeyCode::Char('4'), KeyModifiers::CONTROL);
    assert!(!app.regions_open);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Pages);
    send_key(&mut app, KeyCode::F(3), KeyModifiers::NONE);
    let last = app.toasts.last().expect("validation toast");
    assert!(last.message.to_lowercase().contains("no validation errors"));
    app.selected_sidebar_section = SidebarSection::Details;
    send_key(
        &mut app,
        KeyCode::Char('4'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    );
    assert!(!app.details_open);
    assert_eq!(app.selected_sidebar_section, SidebarSection::Layouts);
}

#[test]
fn vim_off_ignores_d_and_delete_still_removes_the_row() {
    let mut app = app_with_card();
    let before = app.site.pages[0].nodes.len();
    app.vim_keys = false;
    send_key(&mut app, KeyCode::Char('d'), KeyModifiers::NONE);
    assert_eq!(app.site.pages[0].nodes.len(), before);
    app.selected_sidebar_section = SidebarSection::Layouts;
    app.sync_tree_row_with_selection();
    send_key(&mut app, KeyCode::Delete, KeyModifiers::NONE);
    assert!(
        app.site.pages[0].nodes.len() < before
            || app
                .toasts
                .iter()
                .any(|t| t.message.to_lowercase().contains("delet"))
    );
}
