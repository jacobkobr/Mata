use mata_shared::View;
use rune::{AppSpec, Cx, El, col, text, tok};
use rune_kit_core::{Markdown, MarkdownStyle};

fn panel(s: &View, _: &mut Cx<View>) -> El {
    let theme = tok::theme(true);
    let heading = text(&s.title).font(tok::type_::TITLE).color(theme.text);
    col()
        .w_full()
        .h_full()
        .fill(theme.bg)
        .padding(28.0)
        .gap(18.0)
        .child(heading)
        .child(Markdown::new(&s.status).render(&MarkdownStyle::neutral(true)))
        .child(
            text("Switch mode")
                .key("mode")
                .role("button")
                .focusable(true)
                .color(theme.text)
                .on_press(|s: &mut View| {
                    s.mode = 1 - s.mode;
                    s.title = if s.mode == 1 {
                        "Mata    /    Code"
                    } else {
                        "Mata    /    Chat"
                    }
                    .into()
                }),
        )
}
fn state() -> View {
    View {
        title: "Mata    /    Chat".into(),
        status: std::fs::read_to_string("../../target/local-reply.txt")
            .expect("Run the local provider check first"),
        ..View::default()
    }
}
fn main() {
    rune::run(AppSpec::new(
        "Mata renderer test",
        (740.0, 410.0),
        state,
        panel,
    ))
}
#[test]
fn switch() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut rt = rune::Runtime::new(
            state(),
            panel,
            (740.0, 410.0),
            rune::Env {
                system_dark: true,
                scale,
            },
        );
        rt.frame(0.0);
        let (x, y) = rt.find("mode").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.mode, 1);
    }
}
