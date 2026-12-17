use gpui::{
    App, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div, px, rgb,
};
use railui_core::{Node, NodeBody, Rect};
use railui_ui::preview::render_preview_node;
use railui_ui::{
    ButtonKind, InputState, Theme, button, error_banner, init, input_element, new_input,
    notice_banner, open_window,
};

struct Probe {
    input: Entity<InputState>,
    clicks: usize,
}

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::DARK;
        let nodes = [
            Node::new(
                "heading-1",
                Rect::new(0, 0, 8, 1),
                NodeBody::Heading {
                    text: "Posts".into(),
                },
            ),
            Node::new(
                "search-1",
                Rect::new(0, 0, 8, 2),
                NodeBody::Search {
                    placeholder: Some("Search posts".into()),
                },
            ),
            Node::new(
                "field-1",
                Rect::new(0, 0, 8, 2),
                NodeBody::Field {
                    field: "title".into(),
                    label: None,
                },
            ),
            Node::new(
                "table-1",
                Rect::new(0, 0, 8, 4),
                NodeBody::Table {
                    columns: Some(vec!["title".into(), "published".into()]),
                },
            ),
            Node::new("divider-1", Rect::new(0, 0, 8, 1), NodeBody::Divider),
        ];

        let mut previews = div().flex().flex_col().gap_2().w_full();
        for node in &nodes {
            previews = previews.child(
                div()
                    .w_full()
                    .h(px(88.0))
                    .child(render_preview_node(node, theme)),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .bg(rgb(theme.bg))
            .text_color(rgb(theme.text))
            .child(div().text_xl().child("railui-ui probe"))
            .child(input_element(&self.input))
            .child(div().flex().gap_2().items_center().child(button(
                "probe-button",
                format!("Clicked {}", self.clicks),
                ButtonKind::Primary,
                theme,
                cx.listener(|this, _event, _window, cx| {
                    this.clicks += 1;
                    cx.notify();
                }),
            )))
            .child(error_banner("Example error banner", theme))
            .child(notice_banner("Example notice banner", theme))
            .child(previews)
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        init(cx);
        open_window(cx, "railui-ui probe", 900.0, 700.0, |window, cx| {
            let input = new_input(window, cx, "", "Search...");
            Probe { input, clicks: 0 }
        });
        eprintln!("railui-ui probe launched");
    });
}
